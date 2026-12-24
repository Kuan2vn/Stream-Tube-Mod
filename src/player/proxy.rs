//! Local streaming proxy for googlevideo URLs.
//!
//! YouTube refuses open-ended range requests on stream URLs (HTTP 403) and
//! throttles large single requests. mpv asks for whole files, so it talks to
//! this proxy instead, which serves mpv's (possibly open-ended) ranges by
//! fetching bounded chunks from YouTube, like yt-dlp's chunked downloader.
use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

const FIRST_CHUNK: u64 = 1 << 20; // small first chunk: fast start and seeks
const CHUNK: u64 = 8 << 20;
/// How long a freshly handed-out stream URL may answer 403 before it counts as refused.
const FRESH_URL_WAIT: std::time::Duration = std::time::Duration::from_secs(6);

// Key by the complete signed URL. Keep only immutable VOD playlists here.
type PlaylistCache = VecDeque<(String, Arc<str>)>;
static PLAYLISTS: Mutex<PlaylistCache> = Mutex::new(VecDeque::new());

fn cached_playlist(url: &str) -> Option<Arc<str>> {
    PLAYLISTS
        .lock()
        .iter()
        .find(|(key, _)| key == url)
        .map(|(_, text)| text.clone())
}

pub(crate) fn remember_media_playlist(url: &str, text: Arc<str>) {
    if text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
        remember_vod_playlist(url, text);
    }
}

pub(crate) fn remember_vod_playlist(url: &str, text: Arc<str>) {
    const MAX_BYTES: usize = 12 << 20;
    const MAX_ENTRY_BYTES: usize = 6 << 20;
    const MAX_ENTRIES: usize = 12;
    if text.len() > MAX_ENTRY_BYTES || !text.starts_with("#EXTM3U") {
        return;
    }
    let mut cache = PLAYLISTS.lock();
    if cache.iter().any(|(key, _)| key == url) {
        return;
    }
    let mut bytes = text.len() + cache.iter().map(|(_, p)| p.len()).sum::<usize>();
    while cache.len() >= MAX_ENTRIES || bytes > MAX_BYTES {
        let Some((_, old)) = cache.pop_front() else { break };
        bytes -= old.len();
    }
    cache.push_back((url.to_owned(), text));
}

const MAX_ENTRIES: usize = 60_000;
// Every segment of the video and audio playlists of the playing video must fit:
// 2 × 20 000 segments of 5.33 s is about 29 h. Fewer evicted a 14 h video's first
// playlist while its second was being rewritten, so mpv skipped those segments.
const KEEP_MEDIA_ENTRIES: usize = 40_000;
const MAX_HLS_ENTRIES: usize = 1_024;

struct Entry {
    url: String,
    len: Option<u64>,
    mime: String,
    added: std::time::Instant,
    last_used: u64,
}

#[derive(Default)]
struct StreamTable {
    streams: HashMap<u64, Entry>,
    /// Deduplication index: mime -> (url -> id), kept in sync with `streams`.
    by_key: HashMap<String, HashMap<String, u64>>,
    next: u64,
    use_seq: u64,
}

impl StreamTable {
    fn touch(&mut self) -> u64 {
        self.use_seq = self.use_seq.wrapping_add(1);
        self.use_seq
    }

    fn register(&mut self, url: &str, len: Option<u64>, mime: &str) -> u64 {
        let used = self.touch();
        if let Some(id) = self
            .by_key
            .get(mime)
            .and_then(|urls| urls.get(url).copied())
        {
            if let Some(entry) = self.streams.get_mut(&id) {
                entry.last_used = used;
                if entry.len.is_none() {
                    entry.len = len;
                }
                return id;
            }
        }
        self.next += 1;
        let id = self.next;
        if self.streams.len() >= MAX_ENTRIES {
            self.evict();
        }
        self.streams.insert(
            id,
            Entry {
                url: url.to_string(),
                len,
                mime: mime.to_string(),
                added: std::time::Instant::now(),
                last_used: used,
            },
        );
        self.by_key
            .entry(mime.to_string())
            .or_default()
            .insert(url.to_string(), id);
        id
    }

    fn get_url(&mut self, id: u64) -> Option<String> {
        let used = self.touch();
        let entry = self.streams.get_mut(&id)?;
        entry.last_used = used;
        Some(entry.url.clone())
    }

    fn get_stream(&mut self, id: u64) -> Option<(String, Option<u64>, String, std::time::Instant)> {
        let used = self.touch();
        let entry = self.streams.get_mut(&id)?;
        entry.last_used = used;
        Some((
            entry.url.clone(),
            entry.len,
            entry.mime.clone(),
            entry.added,
        ))
    }

    fn set_len(&mut self, id: u64, len: u64) {
        if let Some(entry) = self.streams.get_mut(&id) {
            entry.len = Some(len);
        }
    }

    fn register_batch(&mut self, items: Vec<(String, &'static str)>) -> Vec<u64> {
        let mut ids = Vec::with_capacity(items.len());
        self.streams.reserve(items.len());
        for (url, mime) in items {
            let id = self.register(&url, None, mime);
            ids.push(id);
        }
        ids
    }

    fn evict(&mut self) {
        // Evict least-recently-used non-HLS entries first so active/recent HLS
        // playlists are never displaced by live segment churn.
        let mut media: Vec<(u64, u64)> = self
            .streams
            .iter()
            .filter(|(_, e)| e.mime != HLS)
            .map(|(&id, e)| (e.last_used, id))
            .collect();
        if media.len() > KEEP_MEDIA_ENTRIES {
            let remove_count = media.len() - KEEP_MEDIA_ENTRIES;
            media.select_nth_unstable_by_key(remove_count, |&(used, _)| used);
            for &(_, id) in &media[..remove_count] {
                self.remove(id);
            }
        }
        let mut hls: Vec<(u64, u64)> = self
            .streams
            .iter()
            .filter(|(_, e)| e.mime == HLS)
            .map(|(&id, e)| (e.last_used, id))
            .collect();
        if hls.len() > MAX_HLS_ENTRIES {
            let remove_count = hls.len() - MAX_HLS_ENTRIES;
            hls.select_nth_unstable_by_key(remove_count, |&(used, _)| used);
            for &(_, id) in &hls[..remove_count] {
                self.remove(id);
            }
        }
    }

    fn remove(&mut self, id: u64) {
        if let Some(entry) = self.streams.remove(&id) {
            if let Some(urls) = self.by_key.get_mut(&entry.mime) {
                if urls.get(&entry.url).copied() == Some(id) {
                    urls.remove(&entry.url);
                }
                if urls.is_empty() {
                    self.by_key.remove(&entry.mime);
                }
            }
        }
    }
}

struct Proxy {
    port: u16,
    /// Any local process can reach a loopback port, so every URL carries this
    /// secret first and requests without it are refused.
    token: String,
    table: Mutex<StreamTable>,
}

fn proxy() -> Option<&'static Proxy> {
    static P: OnceLock<Option<Proxy>> = OnceLock::new();
    P.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        std::thread::Builder::new()
            .name("stream-proxy".into())
            .spawn(move || {
                for conn in listener.incoming().flatten() {
                    std::thread::spawn(move || {
                        let _ = serve(conn);
                    });
                }
            })
            .ok()?;
        let token = {
            use rand::Rng;
            let mut rng = rand::rng();
            (0..24).map(|_| format!("{:02x}", rng.random::<u8>())).collect()
        };
        Some(Proxy { port, token, table: Mutex::new(StreamTable::default()) })
    })
    .as_ref()
}

impl Proxy {
    /// Where every local URL starts: the port and the secret.
    fn base(&self) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, self.token)
    }
}

/// The request path after the secret, or None when the secret is missing or wrong.
fn strip_token<'a>(path: &'a str, token: &str) -> Option<&'a str> {
    let rest = path.strip_prefix('/')?;
    let given = rest.get(..token.len())?;
    let same = given.bytes().zip(token.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0;
    let rest = &rest[token.len()..];
    (same && rest.starts_with('/')).then_some(rest)
}

/// Marks entries served as HLS playlists / plain pass-through instead of ranged media.
const HLS: &str = "#hls";
const PASS: &str = "#pass";

fn register(p: &Proxy, url: &str, len: Option<u64>, mime: &str) -> u64 {
    p.table.lock().register(url, len, mime)
}

fn register_batch(p: &Proxy, items: Vec<(String, &'static str)>) -> Vec<u64> {
    if items.is_empty() {
        return Vec::new();
    }
    p.table.lock().register_batch(items)
}

/// Returns a local URL that serves `url` to mpv. Non-googlevideo URLs pass through.
pub fn local_url(url: &str, len: Option<u64>, mime: &str) -> String {
    if !url.contains("googlevideo.com") {
        return url.to_string();
    }
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, len, mime);
    format!("{}/s/{id}", p.base())
}

/// Serves an HLS master playlist to mpv through the proxy. Every playlist and
/// segment is fetched by the app (so it uses the app's network settings, e.g.
/// IPv4 only, which the stream URLs are bound to), and variants taller than
/// `max_height` (0 = no limit) are left out so mpv plays the chosen quality.
pub fn local_hls(url: &str, max_height: u32, audio: Option<&str>) -> String {
    playback_hls(url, max_height, audio, false)
}

pub(super) fn playback_hls(url: &str, max_height: u32, audio: Option<&str>, prefer_avc: bool) -> String {
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, None, HLS);
    let mut url = format!("{}/h/{id}.m3u8?max={max_height}", p.base());
    if let Some(audio) = audio {
        url.push_str("&audio=");
        url.push_str(&crate::api::http::urlencode(audio));
    }
    if prefer_avc {
        url.push_str("&avc=1");
    }
    url
}

/// Serves a single HTTP(S) resource (such as a caption track) through the
/// authenticated local proxy so mpv uses the app's configured SOCKS/HTTP proxy.
pub fn local_pass(url: &str) -> String {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return url.to_string();
    }
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, None, PASS);
    format!("{}/p/{id}", p.base())
}

const CAPTION: &str = "text/vtt";
// Auto-generated tracks also get the repeated-line fix for rolling captions.
const CAPTION_ASR: &str = "text/vtt; asr";

/// Serves normalized VOD captions, falling back to the original track. `subrandr` says whether
/// mpv can render YouTube's styled srv3 captions itself (`subrandr-version` is set).
pub(super) fn local_caption(track: &crate::api::types::CaptionTrack, subrandr: bool) -> String {
    let url = &track.url;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return url.to_string();
    }
    let Some(p) = proxy() else { return url.to_string() };
    let id = register(p, url, None, if track.auto { CAPTION_ASR } else { CAPTION });
    match track.srv3_url.as_deref().filter(|_| subrandr && !track.auto) {
        Some(srv3) => format!("{}/c/{id}.vtt?srv3={}", p.base(), register(p, srv3, None, PASS)),
        None => format!("{}/c/{id}.vtt", p.base()),
    }
}

/// Render a caption track for mpv. Styled tracks are served as their srv3 version when mpv
/// renders it through subrandr (it sniffs the content, so the `.vtt` URL does not matter).
/// Everything else is normalized WebVTT. The flag is false when a wanted srv3 version could not
/// be fetched, so the plain fallback is not cached in its place.
fn render_caption(raw: &str, auto: bool, srv3_url: Option<&str>) -> Option<(String, &'static str, bool)> {
    let Some(url) = srv3_url.filter(|_| super::captions::is_styled(raw)) else {
        return Some((super::captions::render_webvtt(raw, auto)?, "text/vtt", true));
    };
    match crate::api::http::get_text(url).ok().filter(|srv3| srv3.contains("<timedtext")) {
        Some(srv3) => Some((srv3, "application/xml", true)),
        None => Some((super::captions::render_webvtt(raw, auto)?, "text/vtt", false)),
    }
}

/// Set when YouTube refused to translate a caption track and the original was served instead.
static TRANSLATION_REFUSED: AtomicBool = AtomicBool::new(false);

/// Whether a caption translation was refused since the last call.
pub(super) fn take_translation_refused() -> bool {
    TRANSLATION_REFUSED.swap(false, Ordering::Relaxed)
}

/// The untranslated version of a caption URL, or None when it asks for no translation.
fn without_translation(url: &str) -> Option<String> {
    let (base, query) = url.split_once('?')?;
    let kept: Vec<&str> = query.split('&').filter(|p| !p.starts_with("tlang=")).collect();
    (kept.len() < query.split('&').count()).then(|| format!("{base}?{}", kept.join("&")))
}

type CaptionBody = (Arc<[u8]>, &'static str);

// mpv can probe and reopen the same caption track; keep its ranges consistent. `key` is the
// caption path, which names the track and its srv3 variant.
fn caption_body(key: &str, url: &str, auto: bool, srv3_url: Option<&str>) -> Option<CaptionBody> {
    static CACHE: Mutex<VecDeque<(String, CaptionBody)>> = Mutex::new(VecDeque::new());
    const MAX_CACHE: usize = 32 * 1024 * 1024;
    if let Some(body) = CACHE.lock().iter().find(|(k, _)| k == key).map(|(_, body)| body.clone()) {
        return Some(body);
    }
    let Ok(raw) = crate::api::http::get_bytes(url, &[]) else {
        // YouTube limits how often it translates (HTTP 429): show the original captions then.
        let original = without_translation(url)?;
        let body = caption_body(&format!("{key}#original"), &original, auto, srv3_url.and_then(without_translation).as_deref())?;
        // mpv opens a track more than once: report it once.
        static REPORTED: Mutex<Option<(String, std::time::Instant)>> = Mutex::new(None);
        let mut reported = REPORTED.lock();
        if !reported.as_ref().is_some_and(|(k, at)| k == key && at.elapsed().as_secs() < 10) {
            *reported = Some((key.to_string(), std::time::Instant::now()));
            TRANSLATION_REFUSED.store(true, Ordering::Relaxed);
        }
        return Some(body);
    };
    let (bytes, mime, cache) = std::str::from_utf8(&raw)
        .ok()
        .and_then(|text| render_caption(text, auto, srv3_url))
        .map_or((raw, "text/vtt", true), |(text, mime, cache)| (text.into_bytes(), mime, cache));
    let body: CaptionBody = (bytes.into(), mime);
    if cache && body.0.len() <= MAX_CACHE {
        let mut cache = CACHE.lock();
        // Another probe may have cached the track during the fetch.
        if let Some(old) = cache.iter().find(|(k, _)| k == key).map(|(_, body)| body.clone()) {
            return Some(old);
        }
        let mut size = cache.iter().map(|(_, (b, _))| b.len()).sum::<usize>() + body.0.len();
        while cache.len() >= 16 || size > MAX_CACHE {
            let Some((_, (old, _))) = cache.pop_front() else { break };
            size -= old.len();
        }
        cache.push_back((key.to_string(), body.clone()));
    }
    Some(body)
}

pub(crate) fn hls_attr(line: &str, key: &str) -> Option<String> {
    // match KEY= at an attribute boundary (so AUDIO= doesn't hit "VIDEO-RANGE=..."-like names)
    let mut search = line;
    loop {
        let i = search.find(&format!("{key}="))?;
        let before = search[..i].chars().last();
        let rest = &search[i + key.len() + 1..];
        if matches!(before, Some(':') | Some(',')) {
            return Some(match rest.strip_prefix('"') {
                Some(q) => q.split('"').next()?.to_string(),
                None => rest.split(',').next()?.to_string(),
            });
        }
        search = rest;
    }
}

/// Reduces a master playlist to the one variant mpv should play (best fit for
/// `max_height` and the codec preference) plus its default audio rendition.
/// ffmpeg opens every playlist a master lists before starting, so serving the
/// full master (often 30+ playlists) delays the start by many seconds.
pub(crate) fn select_master(text: &str, max_height: u32, audio_name: Option<&str>, prefer_avc: bool) -> Option<String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let mut header = Vec::new();
    let mut medias = Vec::new();
    let mut variants: Vec<(&str, &str)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.starts_with("#EXT-X-STREAM-INF") {
            if let Some(u) = lines.get(i + 1).filter(|u| !u.starts_with('#')) {
                variants.push((l, u));
                i += 2;
                continue;
            }
        } else if l.starts_with("#EXT-X-MEDIA") {
            medias.push(l);
        } else if l.starts_with("#EXT-X-I-FRAME-STREAM-INF") || !l.starts_with('#') {
            // i-frame playlists aren't needed for playback
        } else {
            header.push(l);
        }
        i += 1;
    }
    let class = |l: &str| -> u32 {
        hls_attr(l, "RESOLUTION")
            .and_then(|r| r.split_once('x').and_then(|(w, h)| Some(crate::api::streams::quality_class(w.parse().ok()?, h.parse().ok()?))))
            .unwrap_or(0)
    };
    let pref = crate::store::settings_snapshot().codec_pref.clone();
    let codec_rank = |l: &str| -> u32 {
        let c = hls_attr(l, "CODECS").unwrap_or_default().to_lowercase();
        let kind = if c.contains("av01") { "av1" } else if c.contains("vp09") || c.contains("vp9") { "vp9" } else { "h264" };
        if kind == pref { 3 } else if kind == "h264" { 2 } else { 1 }
    };
    let bw = |l: &str| hls_attr(l, "BANDWIDTH").and_then(|b| b.parse::<u64>().ok()).unwrap_or(0);
    let compatible = |l: &str| prefer_avc && crate::api::streams::is_avc(&hls_attr(l, "CODECS").unwrap_or_default());
    let fits: Vec<&(&str, &str)> = variants.iter().filter(|(l, _)| max_height == 0 || class(l) <= max_height).collect();
    let chosen = if fits.is_empty() {
        variants.iter().min_by_key(|(l, _)| (class(l), bw(l)))
    } else {
        fits.into_iter().max_by_key(|(l, _)| (compatible(l), class(l), !crate::api::streams::is_hdr_codecs(&hls_attr(l, "CODECS").unwrap_or_default()), codec_rank(l), bw(l)))
    };
    let (inf, uri) = chosen?;
    let mut out = String::new();
    for h in header {
        out.push_str(h);
        out.push('\n');
    }
    if let Some(group) = hls_attr(inf, "AUDIO") {
        let in_group: Vec<&&str> = medias
            .iter()
            .filter(|m| hls_attr(m, "TYPE").as_deref() == Some("AUDIO") && hls_attr(m, "GROUP-ID").as_deref() == Some(group.as_str()))
            .collect();
        // the requested track, else the original, else the default, else the first
        let name_of = |m: &str| crate::api::streams::hls_media_name(m).unwrap_or_default();
        let audio = audio_name
            .and_then(|want| in_group.iter().find(|m| name_of(m) == want))
            .or_else(|| in_group.iter().find(|m| m.contains("acont=original") || m.contains("acont%3Doriginal") || crate::api::streams::is_original_audio_label(&name_of(m))))
            .or_else(|| in_group.iter().find(|m| hls_attr(m, "DEFAULT").as_deref() == Some("YES")))
            .or_else(|| in_group.first())
            .copied();
        if let Some(m) = audio {
            out.push_str(m);
            out.push('\n');
        }
    }
    out.push_str(inf);
    out.push('\n');
    out.push_str(uri);
    out.push('\n');
    Some(out)
}

/// Rewrites one playlist so all its URLs point back at the proxy. Whether a
/// URI is another playlist or media is decided by the tag it belongs to.
fn rewrite_playlist(p: &Proxy, base: &str, text: &str, max_height: u32) -> String {
    let fragmented_mp4 = text.lines().any(|line| line.trim_start().starts_with("#EXT-X-MAP:"));
    let base_parsed = url::Url::parse(base).ok();
    let proxy_base = p.base();
    let lines: Vec<&str> = text.lines().collect();
    // which variants fit the quality limit (if none do, keep them all)
    let height_of = |l: &str| -> Option<u32> {
        let r = l.split("RESOLUTION=").nth(1)?.split(',').next()?;
        let (w, h) = r.split_once('x')?;
        Some(crate::api::streams::quality_class(w.parse().ok()?, h.parse().ok()?))
    };
    let any_fits = max_height == 0
        || lines.iter().any(|l| l.starts_with("#EXT-X-STREAM-INF") && height_of(l).map(|h| h <= max_height).unwrap_or(true));

    enum Token<'a> {
        Line(&'a str),
        UriLine { prefix: &'a str, entry_idx: Option<usize>, ext: &'a str, suffix: &'a str },
        Resolved { entry_idx: Option<usize>, playlist: bool, ext: &'a str },
    }

    let mut tokens: Vec<Token<'_>> = Vec::with_capacity(lines.len());
    let mut registrations: Vec<(String, &'static str)> = Vec::with_capacity(lines.len() / 2);
    let mut push_url = |u: &str, playlist: bool| -> Option<usize> {
        let url = playlist_url_with_base(base_parsed.as_ref(), u)?;
        let idx = registrations.len();
        registrations.push((url, if playlist { HLS } else { PASS }));
        Some(idx)
    };

    let mut skip_next_uri = false;
    let mut next_is_playlist = false;
    for line in lines {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("#EXT-X-STREAM-INF") {
            if any_fits && max_height > 0 && height_of(t).map(|h| h > max_height).unwrap_or(false) {
                skip_next_uri = true;
                continue;
            }
            next_is_playlist = true;
        }
        if !t.starts_with('#') {
            if skip_next_uri {
                skip_next_uri = false;
                continue;
            }
            let playlist = next_is_playlist;
            next_is_playlist = false;
            let entry_idx = push_url(t, playlist);
            let ext = if playlist {
                "m3u8"
            } else {
                let path = t.split(['?', '#']).next().unwrap_or(t);
                let extension = path.rsplit('/').next().and_then(|s| s.rsplit_once('.')).map(|(_, ext)| ext);
                match extension {
                    Some(ext) if !ext.is_empty() && ext.len() <= 8 && ext.bytes().all(|c| c.is_ascii_alphanumeric()) => ext,
                    _ if fragmented_mp4 => "m4s",
                    _ => "ts",
                }
            };
            tokens.push(Token::Resolved { entry_idx, playlist, ext });
            continue;
        }
        // tags carrying URIs: renditions / i-frame lists are playlists, EXT-X-MAP and keys are media
        if let Some(i) = t.find("URI=\"") {
            let rest = &t[i + 5..];
            if let Some(j) = rest.find('"') {
                let u = &rest[..j];
                let playlist = t.starts_with("#EXT-X-MEDIA") || t.starts_with("#EXT-X-I-FRAME-STREAM-INF");
                let entry_idx = push_url(u, playlist);
                let ext_path = u.split(['?', '#']).next().unwrap_or(u);
                let ext = if playlist {
                    "m3u8"
                } else {
                    match ext_path.rsplit('/').next().and_then(|s| s.rsplit_once('.')).map(|(_, ext)| ext) {
                        Some(ext) if !ext.is_empty() && ext.len() <= 8 && ext.bytes().all(|c| c.is_ascii_alphanumeric()) => ext,
                        _ if fragmented_mp4 => "m4s",
                        _ => "ts",
                    }
                };
                tokens.push(Token::UriLine {
                    prefix: &t[..i + 5],
                    entry_idx,
                    ext,
                    suffix: &rest[j..],
                });
                continue;
            }
        }
        tokens.push(Token::Line(t));
    }

    let ids = register_batch(p, registrations);
    let mut out = String::with_capacity(text.len());
    use std::fmt::Write as _;
    for tok in tokens {
        match tok {
            Token::Line(t) => {
                out.push_str(t);
                out.push('\n');
            }
            Token::UriLine { prefix, entry_idx, ext, suffix } => {
                out.push_str(prefix);
                match entry_idx.and_then(|idx| ids.get(idx).copied()) {
                    Some(id) => {
                        let is_playlist = prefix.starts_with("#EXT-X-MEDIA") || prefix.starts_with("#EXT-X-I-FRAME-STREAM-INF");
                        if is_playlist {
                            let _ = write!(out, "{proxy_base}/h/{id}.m3u8?max=0");
                        } else {
                            let _ = write!(out, "{proxy_base}/p/{id}.{ext}");
                        }
                    }
                    None => {
                        let _ = write!(out, "{proxy_base}/invalid");
                    }
                }
                out.push_str(suffix);
                out.push('\n');
            }
            Token::Resolved { entry_idx, playlist, ext } => {
                match entry_idx.and_then(|idx| ids.get(idx).copied()) {
                    Some(id) => {
                        if playlist {
                            let _ = writeln!(out, "{proxy_base}/h/{id}.m3u8?max=0");
                        } else {
                            let _ = writeln!(out, "{proxy_base}/p/{id}.{ext}");
                        }
                    }
                    None => {
                        let _ = writeln!(out, "{proxy_base}/invalid");
                    }
                }
            }
        }
    }
    out
}

fn playlist_url_with_base(base: Option<&url::Url>, uri: &str) -> Option<String> {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return Some(uri.to_owned());
    }
    let resolved = base?.join(uri).ok()?;
    matches!(resolved.scheme(), "https" | "http").then(|| resolved.into())
}

pub(crate) fn playlist_url(base: &str, uri: &str) -> Option<String> {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return Some(uri.to_owned());
    }
    let resolved = url::Url::parse(base).ok()?.join(uri).ok()?;
    matches!(resolved.scheme(), "https" | "http").then(|| resolved.into())
}

fn serve_playlist(conn: &mut TcpStream, p: &Proxy, url: &str, max_height: u32, audio: Option<&str>, prefer_avc: bool, keep_alive: bool) -> std::io::Result<bool> {
    let mut text = cached_playlist(url);
    if text.is_none() {
        text = take_opening(url).and_then(|(body, _)| std::str::from_utf8(&body).ok().map(Arc::from));
    }
    if text.is_none() {
        text = super::shorts_preload::cached(url)
            .and_then(|media| std::str::from_utf8(&media.bytes).ok().map(Arc::from));
    }
    for attempt in 0..3u64 {
        if text.is_some() {
            break;
        }
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        if let Ok(mut r) = agent(url).get(url).header("User-Agent", crate::api::http::BROWSER_UA).call() {
            if r.status().as_u16() < 400 {
                if let Ok(body) = r.body_mut().with_config().limit(16 << 20).read_to_string() {
                    let body: Arc<str> = body.into();
                    remember_media_playlist(url, body.clone());
                    text = Some(body);
                    break;
                }
            }
        }
    }
    let Some(text) = text else {
        // A DPI-shaped link can delay the TLS handshake past every retry. Let
        // mpv's libcurl try the same playlist directly: its TLS fingerprint
        // differs and it can succeed where our agent keeps timing out.
        write!(conn, "HTTP/1.1 302 Found\r\nLocation: {url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        conn.flush()?;
        return Ok(false);
    };
    let selected = text.contains("#EXT-X-STREAM-INF").then(|| select_master(&text, max_height, audio, prefer_avc)).flatten();
    let body = rewrite_playlist(p, url, selected.as_deref().unwrap_or(&text), max_height);
    let conn_hdr = if keep_alive { "keep-alive" } else { "close" };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\nConnection: {conn_hdr}\r\n\r\n",
        body.len()
    );
    conn.write_all(head.as_bytes())?;
    conn.write_all(body.as_bytes())?;
    conn.flush()?;
    Ok(keep_alive)
}

#[derive(Clone, Copy)]
struct PassSpan {
    start: u64,
    len: Option<u64>,
    total: Option<u64>,
}

fn invalid_pass(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message)
}

/// Describe the bytes carried by the HTTP response, not the requested range.
fn pass_span(
    r: &ureq::http::Response<ureq::Body>,
    requested: Option<(u64, Option<u64>)>,
) -> std::io::Result<PassSpan> {
    let hdr = |name: &str| r.headers().get(name).and_then(|v| v.to_str().ok());
    if r.headers().contains_key("content-encoding")
        && !hdr("content-encoding").is_some_and(|v| v.eq_ignore_ascii_case("identity"))
    {
        return Err(invalid_pass("encoded media response cannot be resumed by byte offset"));
    }
    let length = if r.headers().contains_key("content-length") {
        Some(hdr("content-length").and_then(|v| v.parse::<u64>().ok())
            .ok_or_else(|| invalid_pass("invalid media Content-Length"))?)
    } else {
        None
    };
    match r.status().as_u16() {
        200 if matches!(requested, None | Some((0, None))) => {
            Ok(PassSpan { start: 0, len: length, total: length })
        }
        206 => {
            let (wanted_start, wanted_end) = requested
                .ok_or_else(|| invalid_pass("unexpected partial media response"))?;
            let (positions, size) = hdr("content-range")
                .and_then(|v| v.strip_prefix("bytes "))
                .and_then(|v| v.split_once('/'))
                .ok_or_else(|| invalid_pass("missing or malformed media Content-Range"))?;
            let (first, last) = positions.split_once('-')
                .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)))
                .ok_or_else(|| invalid_pass("invalid media Content-Range positions"))?;
            let total = if size == "*" {
                None
            } else {
                Some(size.parse::<u64>().map_err(|_| invalid_pass("invalid media total size"))?)
            };
            let len = last.checked_sub(first).and_then(|n| n.checked_add(1))
                .ok_or_else(|| invalid_pass("invalid media Content-Range length"))?;
            if first != wanted_start
                || wanted_end.is_some_and(|end| last > end)
                || total.is_some_and(|n| last >= n)
                || length.is_some_and(|n| n != len)
            {
                return Err(invalid_pass("media Content-Range does not match request"));
            }
            Ok(PassSpan { start: first, len: Some(len), total })
        }
        _ => Err(invalid_pass("unexpected media response status or ignored initial range")),
    }
}

/// Validate a recovery response and determine the number of bytes to discard
/// from its body. A known original length is never enlarged by a retry.
fn resume_pass_span(
    r: &ureq::http::Response<ureq::Body>,
    original: &mut PassSpan,
    offset: u64,
    expected: &mut Option<u64>,
) -> std::io::Result<u64> {
    let end = expected.map(|len| original.start + (len - 1));
    let whole = r.status().as_u16() == 200;
    let resumed = pass_span(r, if whole { None } else { Some((offset, end)) })?;
    if let (Some(a), Some(b)) = (original.total, resumed.total) {
        if a != b {
            return Err(invalid_pass("media representation length changed during resume"));
        }
    }

    if whole {
        // Range ignored: the body starts at zero. Only the requested suffix
        // will be forwarded, even if the server sends the entire resource.
        if let Some(total) = resumed.total {
            if offset > total || end.is_some_and(|last| last >= total) {
                return Err(invalid_pass("full resume response cannot cover requested bytes"));
            }
            if expected.is_none() {
                *expected = Some(total - original.start);
            }
        }
        original.total = original.total.or(resumed.total);
        return Ok(offset);
    }

    let len = resumed.len.ok_or_else(|| invalid_pass("missing resumed range length"))?;
    if let Some(last) = end {
        if len != last - offset + 1 {
            return Err(invalid_pass("resumed range does not reach original end"));
        }
    } else {
        // An initially lengthless full response needs a known representation
        // end before a partial response can prove it completed that response.
        let total = resumed.total
            .ok_or_else(|| invalid_pass("cannot establish end of resumed media"))?;
        if len != total - offset {
            return Err(invalid_pass("resumed range does not reach representation end"));
        }
        *expected = Some(total - original.start);
    }
    original.total = original.total.or(resumed.total);
    Ok(0)
}

/// The body of a media response. It carries on where it stopped when the
/// connection to YouTube breaks off.
struct MediaReader<'a> {
    url: &'a str,
    body: ureq::BodyReader<'static>,
    span: PassSpan,
    expected: Option<u64>,
    etag: Option<String>,
    read: u64,
    resumes: u32,
}

impl<'a> MediaReader<'a> {
    fn new(url: &'a str, r: ureq::http::Response<ureq::Body>, span: PassSpan) -> Self {
        // A strong validator, when supplied, helps detect a changed representation.
        let etag = r.headers().get("etag").and_then(|v| v.to_str().ok())
            .filter(|tag| tag.starts_with('"') && tag.ends_with('"')).map(str::to_string);
        Self { url, body: r.into_body().into_reader(), span, expected: span.len, etag, read: 0, resumes: 0 }
    }

    /// The next bytes, or 0 once everything the response promised has been read.
    fn next(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            if self.expected == Some(self.read) {
                return Ok(0);
            }
            let limit = self.expected.map_or(buf.len() as u64, |n| (n - self.read).min(buf.len() as u64)) as usize;
            let error = match self.body.read(&mut buf[..limit]) {
                Ok(0) if self.expected.is_none() => return Ok(0),
                Ok(0) => std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "incomplete media response"),
                Ok(n) => {
                    self.read += n as u64;
                    return Ok(n);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => e,
            };
            if crate::perf::on() {
                eprintln!("[proxy] segment read error after {} bytes: {error}", self.read);
            }
            self.resumes += 1;
            if self.resumes > 5 {
                return Err(error);
            }
            let offset = self.span.start.checked_add(self.read)
                .ok_or_else(|| invalid_pass("media resume offset overflow"))?;
            let end = self.expected.map(|len| self.span.start + (len - 1));
            let Some(r) = open_pass(self.url, Some((offset, end))) else { return Err(error) };
            if let Some(tag) = self.etag.as_deref() {
                if r.headers().get("etag").is_some_and(|v| v.to_str().ok() != Some(tag)) {
                    return Err(invalid_pass("media ETag changed during resume"));
                }
            }
            let skip = resume_pass_span(&r, &mut self.span, offset, &mut self.expected)?;
            self.body = r.into_body().into_reader();
            if skip != 0 && std::io::copy(&mut (&mut self.body).take(skip), &mut std::io::sink())? != skip {
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "incomplete media prefix"));
            }
        }
    }
}

/// Plain pass-through (HLS segments): forwards the request and streams the reply.
fn serve_pass(conn: &mut TcpStream, url: &str, range: Option<(u64, Option<u64>)>, head_only: bool, keep_alive: bool) -> std::io::Result<bool> {
    let conn_hdr = if keep_alive { "keep-alive" } else { "close" };
    if matches!(range, None | Some((0, None))) && !head_only {
        match cached_init(url).map(Taken::Whole).or_else(|| take_media(url)) {
            Some(Taken::Whole((body, mime))) => {
                maybe_cache_init(url, &(body.clone(), mime.clone()));
                prefetch_next_segment(url);
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: {conn_hdr}\r\n\r\n",
                    body.len()
                )?;
                conn.write_all(&body)?;
                conn.flush()?;
                return Ok(keep_alive);
            }
            Some(Taken::Arriving(flow)) => {
                if let Some(served) = serve_flow(conn, url, &flow, keep_alive)? {
                    return Ok(served);
                }
            }
            None => {}
        }
    }
    if let Some(media) = super::shorts_preload::cached(url) {
        let total = media.total;
        let (start, end) = range.unwrap_or((0, None));
        let end = end.unwrap_or(total - 1).min(total - 1);
        if start <= end && end < media.bytes.len() as u64 {
            if range.is_some() {
                write!(conn, "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{total}\r\n")?;
            } else {
                conn.write_all(b"HTTP/1.1 200 OK\r\n")?;
            }
            write!(conn, "Content-Type: {}\r\nContent-Length: {}\r\nConnection: {conn_hdr}\r\n\r\n", media.mime, end - start + 1)?;
            if !head_only {
                conn.write_all(&media.bytes[start as usize..=end as usize])?;
                media.record_served(end - start + 1);
            }
            conn.flush()?;
            return Ok(keep_alive);
        }
    }
    let Some(r) = open_pass(url, range) else {
        // Same fallback as for playlists: redirect the segment to mpv's
        // libcurl instead of returning 502 when our agent cannot reach the CDN.
        write!(conn, "HTTP/1.1 302 Found\r\nLocation: {url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        conn.flush()?;
        return Ok(false);
    };
    let status = r.status().as_u16();
    let span = match pass_span(&r, range) {
        Ok(span) => span,
        Err(e) => {
            if crate::perf::on() {
                eprintln!("[proxy] invalid media response: {e}");
            }
            conn.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
            return Ok(false);
        }
    };
    if matches!(range, None | Some((0, None))) && !head_only {
        prefetch_next_segment(url);
    }
    let hdr = |k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let chunked = span.len.is_none();
    // Every early exit below closes the connection; reaching the end means the whole
    // validated span was sent, so mpv can ask for the next segment on the same one.
    let reuse = keep_alive && !head_only;
    let out_conn_hdr = if reuse { "keep-alive" } else { "close" };
    let mut head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {}\r\nConnection: {out_conn_hdr}\r\n",
        if status == 206 { "Partial Content" } else { "OK" },
        hdr("content-type").unwrap_or_else(|| "application/octet-stream".into())
    );
    if let Some(l) = span.len {
        head.push_str(&format!("Content-Length: {l}\r\n"));
    } else {
        head.push_str("Transfer-Encoding: chunked\r\n");
    }
    if let Some(cr) = hdr("content-range") {
        head.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    head.push_str("\r\n");
    conn.write_all(head.as_bytes())?;
    if head_only {
        conn.flush()?;
        return Ok(false);
    }
    let mut media = MediaReader::new(url, r, span);
    let mut buf = [0; 32 * 1024];
    let mut writer = std::io::BufWriter::with_capacity(buf.len() + 32, conn);
    loop {
        let n = media.next(&mut buf)?;
        if n == 0 {
            break;
        }
        if chunked {
            write!(writer, "{n:x}\r\n")?;
            writer.write_all(&buf[..n])?;
            writer.write_all(b"\r\n")?;
        } else {
            writer.write_all(&buf[..n])?;
        }
        writer.flush()?;
    }
    // Only finish a chunked response after the original span has completed.
    // Errors above close the connection without sending the terminating chunk.
    if chunked {
        writer.write_all(b"0\r\n\r\n")?;
    }
    writer.flush()?;
    Ok(reuse)
}

/// Requests `url` (optionally a byte range), retrying a few times on errors.
fn open_pass(url: &str, range: Option<(u64, Option<u64>)>) -> Option<ureq::http::Response<ureq::Body>> {
    for attempt in 0..3u64 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let mut req = agent(url).get(url)
            .header("User-Agent", crate::api::http::BROWSER_UA)
            .header("Accept-Encoding", "identity");
        let rg;
        if let Some((a, b)) = range {
            rg = match b {
                Some(b) => format!("bytes={a}-{b}"),
                None => format!("bytes={a}-"),
            };
            req = req.header("Range", &rg);
        }
        match req.call() {
            Ok(r) if r.status().as_u16() < 400 => return Some(r),
            _ => continue,
        }
    }
    None
}

/// The agent to fetch `url` with: over the address family a googlevideo URL was
/// handed out to (it only plays from that address), else the current one.
pub(crate) fn agent(url: &str) -> ureq::Agent {
    static AGENT: crate::api::http::NetworkAgent = crate::api::http::NetworkAgent::new();
    let settings = crate::store::settings_snapshot();
    let family = crate::api::http::family_of_url(url)
        .filter(|_| crate::store::proxy_setting().is_none())
        .unwrap_or_else(|| crate::api::http::family(&settings));
    AGENT.get_with(&settings, family, |builder| {
        builder
            .http_status_as_error(false)
            .max_idle_connections(32)
            .max_idle_connections_per_host(12)
            .max_idle_age(std::time::Duration::from_secs(90))
            .input_buffer_size(256 * 1024)
            .timeout_connect(Some(std::time::Duration::from_secs(3)))
            .timeout_recv_response(Some(std::time::Duration::from_secs(8)))
            // Idle/read timeout, not a total-body budget: a slow but healthy
            // segment can take minutes as long as bytes keep arriving.
            .timeout_per_read(Some(std::time::Duration::from_secs(10)))
    })
}

/// Learns the total size with a 1-byte request when the API didn't provide it.
fn probe_len(url: &str) -> Option<u64> {
    let r = agent(url).get(url).header("User-Agent", crate::api::http::BROWSER_UA).header("Range", "bytes=0-0").call().ok()?;
    let cr = r.headers().get("content-range")?.to_str().ok()?.to_string();
    cr.rsplit('/').next()?.trim().parse().ok()
}

fn fetch_range(url: &str, start: u64, end: u64) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    agent(url)
        .get(url)
        .header("User-Agent", crate::api::http::BROWSER_UA)
        .header("Range", &format!("bytes={start}-{end}"))
        .call()
}

fn serve(mut conn: TcpStream) -> std::io::Result<()> {
    conn.set_nodelay(true).ok();
    conn.set_read_timeout(Some(std::time::Duration::from_secs(30))).ok();
    let mut reader = BufReader::new(conn.try_clone()?);
    let mut request_line = String::new();
    let mut line = String::new();
    loop {
        request_line.clear();
        match reader.read_line(&mut request_line) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {
                return Ok(());
            }
            Err(e) => return Err(e),
        }
        let mut range: Option<(u64, Option<u64>)> = None;
        let mut client_close = false;
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            let lower = line.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("range:") {
                if let Some(spec) = v.trim().strip_prefix("bytes=") {
                    let (a, b) = spec.split_once('-').unwrap_or((spec, ""));
                    if let Ok(a) = a.trim().parse::<u64>() {
                        range = Some((a, b.trim().parse::<u64>().ok()));
                    }
                }
            } else if let Some(v) = lower.strip_prefix("connection:") {
                if v.split(',').any(|tok| tok.trim() == "close") {
                    client_close = true;
                }
            }
        }
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let path = parts.next().unwrap_or("");
        let version = parts.next().unwrap_or("HTTP/1.0");
        let keep_alive = version.eq_ignore_ascii_case("HTTP/1.1") && !client_close;
        let Some(p) = proxy() else { return Ok(()) };
        let Some(path) = strip_token(path, &p.token) else {
            return conn.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        };
        if crate::perf::on() {
            eprintln!("[proxy] {method} {path} range={range:?}");
        }
        let id_of = |rest: &str| -> Option<u64> { rest.split(['?', '.']).next()?.parse().ok() };
        let lookup = |rest: &str| -> Option<String> { p.table.lock().get_url(id_of(rest)?) };
        let query = path.split_once('?').map_or("", |q| q.1);
        let param = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
        if let Some(rest) = path.strip_prefix("/h/") {
            let max = param("max").and_then(|m| m.parse().ok()).unwrap_or(0);
            let audio = param("audio").map(crate::api::http::urldecode);
            match lookup(rest) {
                Some(url) => {
                    if serve_playlist(&mut conn, p, &url, max, audio.as_deref(), param("avc") == Some("1"), keep_alive)? {
                        continue;
                    }
                    return Ok(());
                }
                None => return conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            }
        }
        if let Some(rest) = path.strip_prefix("/c/") {
            let caption = id_of(rest).and_then(|id| p.table.lock().get_stream(id));
            // The srv3 version of a styled track, for an mpv that renders it (see local_caption).
            let srv3_url = param("srv3").and_then(lookup);
            return match caption {
                Some((url, _, mime, _)) => match caption_body(rest, &url, mime == CAPTION_ASR, srv3_url.as_deref()) {
                    Some((body, mime)) => super::captions::write_http_response(&mut conn, &body, mime, range, method == "HEAD"),
                    // A failed normalization fetch should not disable captions.
                    None => serve_pass(&mut conn, &url, range, method == "HEAD", false).map(|_| ()),
                },
                _ => conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            };
        }
        if let Some(rest) = path.strip_prefix("/p/") {
            match lookup(rest) {
                Some(url) => {
                    if serve_pass(&mut conn, &url, range, method == "HEAD", keep_alive)? {
                        continue;
                    }
                    return Ok(());
                }
                None => return conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
            }
        }
        return serve_ranged_stream(&mut conn, p, path, method, range);
    }
}

fn serve_ranged_stream(
    conn: &mut TcpStream,
    p: &Proxy,
    path: &str,
    method: &str,
    range: Option<(u64, Option<u64>)>,
) -> std::io::Result<()> {
    let id: Option<u64> = path.strip_prefix("/s/").and_then(|s| s.parse().ok());
    let entry = id.and_then(|id| p.table.lock().get_stream(id));
    let Some((url, mut len, mime, added)) = entry else {
        conn.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    let cached = super::shorts_preload::cached(&url);
    if len.is_none() {
        len = cached.as_ref().map(|m| m.total).or_else(|| probe_len(&url));
        if let (Some(id), Some(l)) = (id, len) {
            p.table.lock().set_len(id, l);
        }
    }
    let Some(total) = len else {
        conn.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
        return Ok(());
    };
    let (start, end) = match range {
        Some((a, b)) => (a.min(total), b.unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1))),
        None => (0, total.saturating_sub(1)),
    };
    if start >= total || end < start {
        let h = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        conn.write_all(h.as_bytes())?;
        return Ok(());
    }
    let body_len = end - start + 1;
    let head = if range.is_some() {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total}\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
        )
    } else {
        format!("HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n")
    };
    conn.write_all(head.as_bytes())?;
    if method == "HEAD" {
        return Ok(());
    }
    let mut pos = start;
    if let Some(media) = cached.filter(|media| media.total == total && start < media.bytes.len() as u64) {
        let stop = (end + 1).min(media.bytes.len() as u64);
        conn.write_all(&media.bytes[start as usize..stop as usize])?;
        media.record_served(stop - start);
        pos = stop;
    }
    let mut first = true;
    let mut stalls = 0;
    let mut buf = vec![0u8; 64 * 1024];
    let mut upcoming: Option<(u64, std::thread::JoinHandle<_>)> = None;
    while pos <= end {
        let size = if first { FIRST_CHUNK } else { CHUNK };
        first = false;
        let chunk_end = pos.saturating_add(size - 1).min(end);
        let mut attempt = 0;
        loop {
            let resp = upcoming.take()
                .filter(|(start, _)| *start == pos)
                .and_then(|(_, task)| task.join().ok())
                .unwrap_or_else(|| fetch_range(&url, pos, chunk_end));
            if crate::perf::on() {
                match &resp {
                    Ok(r) => eprintln!("[proxy] {pos}-{chunk_end} -> {}", r.status()),
                    Err(e) => eprintln!("[proxy] {pos}-{chunk_end} -> error {e}"),
                }
            }
            let status = resp.as_ref().ok().map(|r| r.status().as_u16());
            match resp {
                Ok(r) if r.status().as_u16() == 206 || r.status().as_u16() == 200 => {
                    // Overlap the next request's setup with forwarding this body.
                    if r.status().as_u16() == 206 && chunk_end < end {
                        let start = chunk_end + 1;
                        let stop = chunk_end.saturating_add(CHUNK).min(end);
                        let url = url.clone();
                        upcoming = std::thread::Builder::new().spawn(move || fetch_range(&url, start, stop))
                            .ok().map(|task| (start, task));
                    }
                    let mut body = r.into_body().into_reader();
                    loop {
                        let n = match body.read(&mut buf) {
                            Ok(n) => n,
                            Err(e) => {
                                if crate::perf::on() {
                                    eprintln!("[proxy] upstream read error at {pos}: {e}");
                                }
                                break;
                            }
                        };
                        if n == 0 {
                            break;
                        }
                        // a write error means mpv closed the connection (e.g. it seeked)
                        if let Err(e) = conn.write_all(&buf[..n]) {
                            if crate::perf::on() {
                                eprintln!("[proxy] client closed at {pos}: {e}");
                            }
                            return Err(e);
                        }
                        pos += n as u64;
                    }
                    break;
                }
                // YouTube refuses some clients' stream URLs (the signed-in TV
                // client's) for the first seconds after handing them out: keep
                // asking at a short interval rather than backing off
                _ if status == Some(403) && added.elapsed() < FRESH_URL_WAIT => {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                _ if attempt < 3 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(300 * attempt));
                }
                _ => return Ok(()),
            }
        }
        if pos <= chunk_end {
            // upstream ended early; retry from where we are (but don't spin forever)
            stalls += 1;
            if stalls > 5 {
                return Ok(());
            }
        }
    }
    conn.flush()
}

// ---- opening prefetch ----------------------------------------------------
// mpv opens an HLS video one request at a time: the rendition playlists, then
// the first segments of each rendition, each a fresh round trip to YouTube.
// For the video being opened, the proxy fetches those in parallel as soon as
// playback starts, and mpv reads the copies while they still arrive: waiting for
// whole segments kept a click in a long video from playing for seconds.
//
// Only what mpv needs first is fetched at once (each track's segment at the
// position, and the next one of the small audio track). The segment after it
// starts when the one before is complete, so it doesn't slow that one down, and a
// download nobody waits for any more (the place before a seek) stops.

/// A prefetched response body and its content type.
type Body = (Arc<[u8]>, Arc<str>);

enum Slot {
    Pending,
    /// A media segment on its way
    Arriving(Arc<Flow>),
    Ready(Body, std::time::Instant),
    Failed,
}

/// A media segment that is read while it is downloaded.
#[derive(Default)]
struct Flow {
    state: Mutex<FlowState>,
    more: parking_lot::Condvar,
}

#[derive(Default)]
struct FlowState {
    /// Content type and length, once YouTube has answered
    head: Option<(Arc<str>, Option<u64>)>,
    data: Vec<u8>,
    /// Whether everything arrived, once the download is over
    done: Option<bool>,
    /// mpv reads it
    taken: bool,
    /// Bytes to stop at until mpv asks for it
    hold: Option<usize>,
}

/// What mpv gets for a segment that was fetched ahead.
enum Taken {
    Whole(Body),
    Arriving(Arc<Flow>),
}

/// A place the pointer only rests on is fetched up to here: enough to start
/// playing from, without the cost of the whole segment.
const HOVER_BYTES: usize = 384 << 10;
/// With this much of each track a position plays at once.
const START_BYTES: usize = 512 << 10;
const MAX_MEDIA_BYTES: usize = 32 << 20;

impl Flow {
    fn holding(hold: Option<usize>) -> Arc<Self> {
        Arc::new(Self { state: Mutex::new(FlowState { hold, ..Default::default() }), ..Default::default() })
    }

    /// Hands the flow to the connection that serves it. True when it was complete
    /// already, so its download can't start the next one any more.
    fn take(&self) -> bool {
        let mut s = self.state.lock();
        s.taken = true;
        self.more.notify_all();
        s.done.is_some()
    }

    /// Lets a held download run on.
    fn release(&self) {
        self.state.lock().hold = None;
        self.more.notify_all();
    }

    fn started(&self) -> bool {
        let s = self.state.lock();
        s.done.is_some() || s.data.len() >= START_BYTES
    }
}

/// Nobody but the downloading thread knows the flow any more.
fn abandoned(flow: &Arc<Flow>) -> bool {
    Arc::strong_count(flow) == 1
}

/// Downloads `url` into `flow`, for as long as somebody wants it.
fn fill_flow(flow: &Arc<Flow>, url: &str) -> bool {
    let started = std::time::Instant::now();
    let Some(r) = open_pass(url, None) else { return false };
    let Ok(span) = pass_span(&r, None) else { return false };
    if span.len.is_some_and(|n| n > MAX_MEDIA_BYTES as u64) {
        return false;
    }
    let answered = started.elapsed();
    let mime: Arc<str> = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").into();
    let mut media = MediaReader::new(url, r, span);
    {
        let mut s = flow.state.lock();
        s.data.reserve_exact(span.len.unwrap_or(0) as usize);
        s.head = Some((mime, span.len));
    }
    flow.more.notify_all();
    let mut buf = vec![0; 64 * 1024];
    loop {
        {
            let mut s = flow.state.lock();
            let since = std::time::Instant::now();
            while !s.taken && s.hold.is_some_and(|n| s.data.len() >= n) && !abandoned(flow) {
                if since.elapsed() > OPENING_TTL {
                    return false;
                }
                flow.more.wait_for(&mut s, std::time::Duration::from_millis(500));
            }
        }
        if abandoned(flow) {
            return false;
        }
        match media.next(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let mut s = flow.state.lock();
                if s.data.len() + n > MAX_MEDIA_BYTES {
                    return false;
                }
                s.data.extend_from_slice(&buf[..n]);
                drop(s);
                flow.more.notify_all();
            }
            Err(_) => return false,
        }
    }
    if crate::perf::on() {
        eprintln!("[proxy] segment of {} bytes: first byte {} ms, all {} ms", media.read, answered.as_millis(), started.elapsed().as_millis());
    }
    true
}

/// Marks the download of `flow` as over. True when mpv reads it already, so the
/// next segment is due.
fn end_flow(flow: &Flow, whole: bool) -> bool {
    let mut s = flow.state.lock();
    s.done = Some(whole);
    flow.more.notify_all();
    s.taken
}

/// The finished download of a flow that nobody took yet.
fn flow_body(flow: &Flow) -> Option<Body> {
    let mut s = flow.state.lock();
    let mime = s.head.as_ref()?.0.clone();
    Some((std::mem::take(&mut s.data).into(), mime))
}

/// Sends a segment to mpv while it arrives. None when YouTube never answered:
/// the caller then asks once more itself.
fn serve_flow(conn: &mut TcpStream, url: &str, flow: &Arc<Flow>, keep_alive: bool) -> std::io::Result<Option<bool>> {
    if flow.take() {
        prefetch_next_segment(url);
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let (mime, len) = {
        let mut s = flow.state.lock();
        loop {
            if let Some(head) = s.head.clone() {
                break head;
            }
            if s.done.is_some() || flow.more.wait_until(&mut s, deadline).timed_out() {
                return Ok(None);
            }
        }
    };
    let length = len.map_or("Transfer-Encoding: chunked".to_string(), |n| format!("Content-Length: {n}"));
    let conn_hdr = if keep_alive { "keep-alive" } else { "close" };
    write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\n{length}\r\nConnection: {conn_hdr}\r\n\r\n")?;
    let mut sent = 0;
    let mut chunk = Vec::new();
    loop {
        chunk.clear();
        let done = {
            let mut s = flow.state.lock();
            while s.data.len() == sent && s.done.is_none() {
                // the download has its own time limits; this one is for a lost thread
                if flow.more.wait_for(&mut s, std::time::Duration::from_secs(60)).timed_out() {
                    return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "stalled media segment"));
                }
            }
            chunk.extend_from_slice(&s.data[sent..s.data.len().min(sent + 256 * 1024)]);
            s.done
        };
        if chunk.is_empty() {
            if done != Some(true) {
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "incomplete media segment"));
            }
            break;
        }
        sent += chunk.len();
        if len.is_none() {
            write!(conn, "{:x}\r\n", chunk.len())?;
            chunk.extend_from_slice(b"\r\n");
        }
        conn.write_all(&chunk)?;
    }
    if len.is_none() {
        conn.write_all(b"0\r\n\r\n")?;
    }
    conn.flush()?;
    if sent <= MAX_INIT_CACHE_ENTRY {
        let body = flow.state.lock().data.as_slice().into();
        maybe_cache_init(url, &(body, mime));
    }
    Ok(Some(keep_alive))
}

struct IndexedPlaylist {
    init_url: Option<Arc<str>>,
    audio: bool,
    /// Sorted ascending by cumulative end timestamp (seconds).
    segments: Vec<(f64, Arc<str>)>,
}

#[derive(Default)]
struct Opening {
    /// bumps with every new video so late downloads of the previous one are dropped
    generation: u64,
    master_url: String,
    slots: HashMap<String, Slot>,
    bytes: usize,
    playlists: Vec<IndexedPlaylist>,
    /// Maps segment URL (shared Arc<str>) -> (playlist_idx, seg_idx).
    segment_index: HashMap<Arc<str>, (usize, usize)>,
    /// Active video's tiny fMP4 #EXT-X-MAP init sections (<= 64 KiB each, max 8) so seeks never refetch init.mp4.
    init_cache: HashMap<Arc<str>, Body>,
    /// Segments fetched for a place the pointer rested on
    hovered: Vec<Arc<str>>,
    reaper_active: bool,
}

#[derive(Default)]
struct Prewarm {
    generation: u64,
    owner: String,
    slots: HashMap<String, Slot>,
    bytes: usize,
    reaper_active: bool,
}

static OPENING: Mutex<Option<Opening>> = Mutex::new(None);
static OPENING_READY: parking_lot::Condvar = parking_lot::Condvar::new();
static PREWARM: Mutex<Option<Prewarm>> = Mutex::new(None);
static PREWARM_READY: parking_lot::Condvar = parking_lot::Condvar::new();
/// Segments fetched at once at a position. Audio ones are small, and mpv often reads
/// past the first: it is cut elsewhere than the video's.
fn segments_ahead(audio: bool) -> usize {
    if audio { 2 } else { 1 }
}
const OPENING_LIMIT: usize = 24 << 20;
const OPENING_TTL: std::time::Duration = std::time::Duration::from_secs(30);
const PREWARM_LIMIT: usize = 4 << 20;
const PREWARM_TTL: std::time::Duration = std::time::Duration::from_secs(30);
const MAX_INDEXED_SEGS_PER_TRACK: usize = 5_000;
const MAX_INIT_CACHE_ENTRY: usize = 64 * 1024;
const MAX_INIT_CACHE_ENTRIES: usize = 8;

fn prune_slots_locked(slots: &mut HashMap<String, Slot>, bytes: &mut usize, ttl: std::time::Duration) {
    let mut freed = 0usize;
    slots.retain(|_, slot| match slot {
        Slot::Ready(b, at) if at.elapsed() >= ttl => {
            freed += b.0.len();
            false
        }
        Slot::Failed => false,
        _ => true,
    });
    *bytes = bytes.saturating_sub(freed);
}

fn prune_expired_locked(o: &mut Opening) {
    prune_slots_locked(&mut o.slots, &mut o.bytes, OPENING_TTL);
}

fn ensure_reaper_locked(o: &mut Opening) {
    if o.reaper_active {
        return;
    }
    o.reaper_active = true;
    let generation = o.generation;
    let _ = std::thread::Builder::new().name("opening-reaper".into()).spawn(move || {
        loop {
            std::thread::sleep(OPENING_TTL);
            let mut guard = OPENING.lock();
            let Some(o) = guard.as_mut() else { break };
            if o.generation != generation {
                break;
            }
            prune_expired_locked(o);
            let still_active = o.bytes > 0 || o.slots.values().any(|s| matches!(s, Slot::Pending | Slot::Arriving(_)));
            if !still_active {
                o.reaper_active = false;
                break;
            }
        }
    });
}

fn ensure_prewarm_reaper_locked(p: &mut Prewarm) {
    if p.reaper_active {
        return;
    }
    p.reaper_active = true;
    let generation = p.generation;
    let _ = std::thread::Builder::new().name("prewarm-reaper".into()).spawn(move || {
        loop {
            std::thread::sleep(PREWARM_TTL);
            let mut guard = PREWARM.lock();
            let Some(p) = guard.as_mut() else { break };
            if p.generation != generation {
                break;
            }
            prune_slots_locked(&mut p.slots, &mut p.bytes, PREWARM_TTL);
            let still_active = p.bytes > 0 || p.slots.values().any(|s| matches!(s, Slot::Pending | Slot::Arriving(_)));
            if !still_active {
                p.reaper_active = false;
                break;
            }
        }
    });
}

/// Releases all prefetched HLS buffers, indexed seek maps, init sections, and prewarm slots from RAM.
pub(crate) fn clear_opening() {
    {
        let mut guard = OPENING.lock();
        if let Some(o) = guard.as_mut() {
            o.generation += 1;
            o.master_url.clear();
            o.slots.clear();
            o.playlists.clear();
            o.segment_index.clear();
            o.init_cache.clear();
            o.hovered.clear();
            o.bytes = 0;
            o.reaper_active = false;
        }
    }
    {
        let mut guard = PREWARM.lock();
        if let Some(p) = guard.as_mut() {
            p.generation += 1;
            p.owner.clear();
            p.slots.clear();
            p.bytes = 0;
            p.reaper_active = false;
        }
    }
    OPENING_READY.notify_all();
    PREWARM_READY.notify_all();
}

/// Pre-warms only the init section + seg[0] of a VOD rendition playlist into the 4 MiB PREWARM cache.
pub(crate) fn prewarm_vod_media(owner_master: &str, playlist_base: &str, text: &str) {
    if text.contains("#EXT-X-BYTERANGE") || !text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
        return;
    }
    let base_parsed = url::Url::parse(playlist_base).ok();
    let media_urls: Vec<String> = first_opening_media(text)
        .into_iter()
        .filter_map(|u| playlist_url_with_base(base_parsed.as_ref(), &u))
        .collect();
    if media_urls.is_empty() {
        return;
    }
    let (generation, to_fetch) = {
        let mut guard = PREWARM.lock();
        let p = guard.get_or_insert_with(Prewarm::default);
        if p.owner != owner_master {
            p.generation += 1;
            p.owner = owner_master.to_owned();
            p.slots.clear();
            p.bytes = 0;
            p.reaper_active = false;
            PREWARM_READY.notify_all();
        } else {
            prune_slots_locked(&mut p.slots, &mut p.bytes, PREWARM_TTL);
        }
        let mut claimed = Vec::with_capacity(media_urls.len());
        for url in media_urls {
            if p.bytes < PREWARM_LIMIT && !p.slots.contains_key(&url) {
                let flow = Flow::holding(None);
                p.slots.insert(url.clone(), Slot::Arriving(flow.clone()));
                claimed.push((url, flow));
            }
        }
        if !claimed.is_empty() {
            ensure_prewarm_reaper_locked(p);
        }
        (p.generation, claimed)
    };
    for (url, flow) in to_fetch {
        std::thread::spawn(move || {
            let whole = fill_flow(&flow, &url);
            let mut guard = PREWARM.lock();
            if let Some(p) = guard.as_mut().filter(|p| p.generation == generation) {
                if matches!(p.slots.get(&url), Some(Slot::Arriving(f)) if Arc::ptr_eq(f, &flow)) {
                    prune_slots_locked(&mut p.slots, &mut p.bytes, PREWARM_TTL);
                    let slot = match whole.then(|| flow_body(&flow)).flatten() {
                        Some(b) if p.bytes + b.0.len() <= PREWARM_LIMIT => {
                            p.bytes += b.0.len();
                            Slot::Ready(b, std::time::Instant::now())
                        }
                        _ => Slot::Failed,
                    };
                    p.slots.insert(url.clone(), slot);
                }
            }
            drop(guard);
            if end_flow(&flow, whole) && whole {
                prefetch_next_segment(&url);
            }
            PREWARM_READY.notify_all();
        });
    }
}

fn has_prewarm(url: &str) -> bool {
    let mut guard = PREWARM.lock();
    let Some(p) = guard.as_mut() else { return false };
    prune_slots_locked(&mut p.slots, &mut p.bytes, PREWARM_TTL);
    matches!(p.slots.get(url), Some(Slot::Pending | Slot::Arriving(_) | Slot::Ready(..)))
}

fn take_prewarm(url: &str) -> Option<Taken> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    let mut guard = PREWARM.lock();
    loop {
        let p = guard.as_mut()?;
        match p.slots.get(url)? {
            Slot::Pending => {}
            Slot::Arriving(_) => {
                let Some(Slot::Arriving(flow)) = p.slots.remove(url) else { return None };
                return Some(Taken::Arriving(flow));
            }
            Slot::Failed => return None,
            Slot::Ready(_, at) if at.elapsed() >= PREWARM_TTL => {
                if let Some(Slot::Ready(expired, _)) = p.slots.remove(url) {
                    p.bytes = p.bytes.saturating_sub(expired.0.len());
                }
                return None;
            }
            Slot::Ready(..) => {
                let Some(Slot::Ready(body, _)) = p.slots.remove(url) else { return None };
                p.bytes = p.bytes.saturating_sub(body.0.len());
                if crate::perf::on() {
                    eprintln!("[proxy] prewarm served {} bytes", body.0.len());
                }
                return Some(Taken::Whole(body));
            }
        }
        if PREWARM_READY.wait_until(&mut guard, deadline).timed_out() {
            return None;
        }
    }
}

fn first_opening_media(text: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(2);
    for line in text.lines().map(str::trim) {
        if line.starts_with("#EXT-X-MAP:") {
            out.extend(hls_attr(line, "URI"));
        } else if !line.is_empty() && !line.starts_with('#') {
            out.push(line.to_owned());
            break;
        }
    }
    out
}

fn build_indexed_playlist(base: &str, text: &str, audio: bool) -> IndexedPlaylist {
    let base_parsed = url::Url::parse(base).ok();
    let mut init_url: Option<Arc<str>> = None;
    let mut segments = Vec::new();
    let mut at = 0.0;
    let mut duration = 0.0;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXT-X-MAP:") {
            if init_url.is_none() {
                if let Some(uri) = hls_attr(line, "URI") {
                    if let Some(resolved) = playlist_url_with_base(base_parsed.as_ref(), &uri) {
                        init_url = Some(Arc::from(resolved));
                    }
                }
            }
        } else if let Some(d) = line.strip_prefix("#EXTINF:") {
            duration = d.split(',').next().and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(0.0);
        } else if !line.starts_with('#') {
            let end = at + duration;
            at = end;
            if segments.len() < MAX_INDEXED_SEGS_PER_TRACK {
                if let Some(resolved) = playlist_url_with_base(base_parsed.as_ref(), line) {
                    segments.push((end, Arc::<str>::from(resolved)));
                }
            }
        }
    }
    IndexedPlaylist { init_url, audio, segments }
}

fn install_indexed_playlist(generation: u64, base: &str, text: &str, audio: bool) {
    let pl = build_indexed_playlist(base, text, audio);
    if pl.segments.is_empty() {
        return;
    }
    let mut guard = OPENING.lock();
    let Some(o) = guard.as_mut().filter(|o| o.generation == generation) else { return };
    if o.playlists.len() >= 4 {
        return;
    }
    if o.segment_index.contains_key(&pl.segments[0].1) {
        return;
    }
    let pl_idx = o.playlists.len();
    for (seg_idx, (_, url)) in pl.segments.iter().enumerate() {
        o.segment_index.insert(url.clone(), (pl_idx, seg_idx));
    }
    o.playlists.push(pl);
}

fn seek_segments_indexed(pl: &IndexedPlaylist, target: f64, count: usize) -> Vec<Arc<str>> {
    let mut out = Vec::with_capacity(count);
    if pl.segments.is_empty() || count == 0 {
        return out;
    }
    let idx = pl.segments.partition_point(|(end, _)| *end <= target);
    if idx < pl.segments.len() {
        for (_, url) in pl.segments[idx..].iter().take(count) {
            out.push(url.clone());
        }
    } else if let Some((_, last)) = pl.segments.last() {
        out.push(last.clone());
    }
    out
}

fn cached_init(url: &str) -> Option<Body> {
    OPENING.lock().as_ref()?.init_cache.get(url).cloned()
}

fn maybe_cache_init(url: &str, body: &Body) {
    if body.0.len() > MAX_INIT_CACHE_ENTRY {
        return;
    }
    let mut guard = OPENING.lock();
    let Some(o) = guard.as_mut() else { return };
    if o.init_cache.len() >= MAX_INIT_CACHE_ENTRIES || o.init_cache.contains_key(url) {
        return;
    }
    if let Some(init_key) = o.playlists.iter().find_map(|pl| pl.init_url.as_ref().filter(|u| u.as_ref() == url).cloned()) {
        o.init_cache.insert(init_key, body.clone());
    }
}

/// Downloads claimed segments, each on its own thread. `hold`: see `FlowState::hold`.
fn spawn_claimed_fetches(generation: u64, urls: Vec<String>, hold: Option<usize>) {
    for url in urls {
        let flow = Flow::holding(hold);
        {
            let mut guard = OPENING.lock();
            let Some(o) = guard.as_mut().filter(|o| o.generation == generation) else { return };
            match o.slots.get_mut(&url) {
                Some(slot @ Slot::Pending) => *slot = Slot::Arriving(flow.clone()),
                _ => continue,
            }
        }
        OPENING_READY.notify_all();
        std::thread::spawn(move || {
            let whole = fill_flow(&flow, &url);
            finish_flow(generation, &url, &flow, whole);
        });
    }
}

fn finish_flow(generation: u64, url: &str, flow: &Arc<Flow>, whole: bool) {
    {
        let mut guard = OPENING.lock();
        if let Some(o) = guard.as_mut().filter(|o| o.generation == generation) {
            // still waiting to be asked for: keep it like any fetched copy
            if matches!(o.slots.get(url), Some(Slot::Arriving(f)) if Arc::ptr_eq(f, flow)) {
                o.store(url, whole.then(|| flow_body(flow)).flatten());
            }
        }
    }
    let due = end_flow(flow, whole);
    OPENING_READY.notify_all();
    if due && whole {
        prefetch_next_segment(url);
    }
}

/// Starts fetching what mpv will ask for first when it opens `master_url`.
pub(super) fn prefetch_opening(master_url: &str, max_height: u32, audio: Option<&str>, prefer_avc: bool, start: f64) {
    let generation = {
        let mut o = OPENING.lock();
        let o = o.get_or_insert_with(Opening::default);
        o.generation += 1;
        o.master_url = master_url.to_owned();
        o.slots.clear();
        o.playlists.clear();
        o.segment_index.clear();
        o.init_cache.clear();
        o.hovered.clear();
        o.bytes = 0;
        o.reaper_active = false;
        o.generation
    };
    OPENING_READY.notify_all();
    // Fast synchronous path: when playlists are already cached (via hls_variants warmup),
    // claim and dispatch opening segments IMMEDIATELY before mpv.command("loadfile").
    if let Some(master) = cached_playlist(master_url) {
        if let Some(selected) = select_master(&master, max_height, audio, prefer_avc) {
            let mut immediate_media = Vec::new();
            let mut index_jobs: Vec<(String, Arc<str>, bool)> = Vec::new();
            let mut missing_playlists = Vec::new();
            for uri in rendition_uris(&selected) {
                let audio = is_audio(&selected, &uri);
                let Some(url) = playlist_url(master_url, &uri) else { continue };
                if let Some(text) = cached_playlist(&url) {
                    if !text.contains("#EXT-X-BYTERANGE") && text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
                        for media in opening_media(&text, start, segments_ahead(audio)).into_iter().filter_map(|u| playlist_url(&url, &u)) {
                            if !has_prewarm(&media) && claim(generation, &media) {
                                immediate_media.push(media);
                            }
                        }
                        index_jobs.push((url, text, audio));
                    }
                } else if claim(generation, &url) {
                    missing_playlists.push((url, audio));
                }
            }
            spawn_claimed_fetches(generation, immediate_media, None);
            if !index_jobs.is_empty() {
                std::thread::spawn(move || {
                    for (url, text, audio) in index_jobs {
                        install_indexed_playlist(generation, &url, &text, audio);
                    }
                });
            }
            for (url, audio) in missing_playlists {
                std::thread::spawn(move || {
                    let text = fetch_text(&url);
                    finish(generation, &url, text.as_ref().map(|t| (Arc::<[u8]>::from(t.as_bytes()), Arc::from("application/vnd.apple.mpegurl"))));
                    let Some(text) = text else { return };
                    if text.contains("#EXT-X-BYTERANGE") || !text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
                        return;
                    }
                    let mut media_urls = Vec::new();
                    for media in opening_media(&text, start, segments_ahead(audio)).into_iter().filter_map(|u| playlist_url(&url, &u)) {
                        if !has_prewarm(&media) && claim(generation, &media) {
                            media_urls.push(media);
                        }
                    }
                    spawn_claimed_fetches(generation, media_urls, None);
                    install_indexed_playlist(generation, &url, &text, audio);
                });
            }
            return;
        }
    }
    let master_url = master_url.to_owned();
    let audio = audio.map(str::to_owned);
    std::thread::spawn(move || {
        let master = fetch_text(&master_url);
        let Some(master) = master else { return };
        let Some(selected) = select_master(&master, max_height, audio.as_deref(), prefer_avc) else { return };
        for uri in rendition_uris(&selected) {
            let audio = is_audio(&selected, &uri);
            let Some(url) = playlist_url(&master_url, &uri) else { continue };
            if let Some(text) = cached_playlist(&url) {
                if text.contains("#EXT-X-BYTERANGE") || !text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
                    continue;
                }
                let mut media_urls = Vec::new();
                for media in opening_media(&text, start, segments_ahead(audio)).into_iter().filter_map(|u| playlist_url(&url, &u)) {
                    if !has_prewarm(&media) && claim(generation, &media) {
                        media_urls.push(media);
                    }
                }
                spawn_claimed_fetches(generation, media_urls, None);
                install_indexed_playlist(generation, &url, &text, audio);
                continue;
            }
            if !claim(generation, &url) {
                continue;
            }
            std::thread::spawn(move || {
                let text = fetch_text(&url);
                finish(generation, &url, text.as_ref().map(|t| (Arc::<[u8]>::from(t.as_bytes()), Arc::from("application/vnd.apple.mpegurl"))));
                let Some(text) = text else { return };
                // byte-range playlists share one file: leave those to mpv
                if text.contains("#EXT-X-BYTERANGE") || !text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
                    return;
                }
                let mut media_urls = Vec::new();
                for media in opening_media(&text, start, segments_ahead(audio)).into_iter().filter_map(|u| playlist_url(&url, &u)) {
                    if !has_prewarm(&media) && claim(generation, &media) {
                        media_urls.push(media);
                    }
                }
                spawn_claimed_fetches(generation, media_urls, None);
                install_indexed_playlist(generation, &url, &text, audio);
            });
        }
    });
}

/// Starts fetching what playing from `target` needs when the user presses down on
/// the seek bar, or (`hover`) only its first part while the pointer rests there,
/// without clearing existing buffered playback slots.
pub(super) fn prefetch_seek_preview(master_url: &str, target: f64, hover: bool) {
    let (generation, to_fetch) = {
        let mut guard = OPENING.lock();
        let Some(o) = guard.as_mut() else { return };
        if o.master_url != master_url || o.playlists.is_empty() {
            return;
        }
        prune_expired_locked(o);
        let mut targets = Vec::with_capacity(o.playlists.len());
        for pl in &o.playlists {
            targets.extend(seek_segments_indexed(pl, target, 1));
        }
        // the pointer went on: what the last place had is not needed any more
        for url in std::mem::take(&mut o.hovered) {
            if targets.contains(&url) {
                o.hovered.push(url);
            } else if let Some(Slot::Ready(body, _)) = o.slots.remove(url.as_ref()) {
                o.bytes = o.bytes.saturating_sub(body.0.len());
            }
        }
        let mut claimed = Vec::with_capacity(targets.len());
        for url in targets {
            let key = url.as_ref();
            if let (false, Some(Slot::Arriving(flow))) = (hover, o.slots.get(key)) {
                flow.release();
            }
            if o.bytes < OPENING_LIMIT && !o.slots.contains_key(key) {
                o.slots.insert(key.to_owned(), Slot::Pending);
                claimed.push(key.to_owned());
                if hover {
                    o.hovered.push(url);
                }
            }
        }
        if claimed.is_empty() {
            return;
        }
        ensure_reaper_locked(o);
        (o.generation, claimed)
    };
    spawn_claimed_fetches(generation, to_fetch, hover.then_some(HOVER_BYTES));
}

/// Starts fetching the target video+audio HLS segments synchronously BEFORE mpv seeks,
/// preserving any matching slots already started on mouse_down.
pub(super) fn prefetch_seek(master_url: &str, max_height: u32, audio: Option<&str>, prefer_avc: bool, target: f64) {
    let fast_result = {
        let mut guard = OPENING.lock();
        let o = guard.get_or_insert_with(Opening::default);
        if o.master_url == master_url && !o.playlists.is_empty() {
            prune_expired_locked(o);
            let mut targets: Vec<Arc<str>> = Vec::with_capacity(o.playlists.len() * 2);
            for pl in &o.playlists {
                targets.extend(seek_segments_indexed(pl, target, segments_ahead(pl.audio)));
            }
            o.hovered.clear();
            o.slots.retain(|k, slot| {
                !matches!(slot, Slot::Failed) && targets.iter().any(|u| u.as_ref() == k.as_str())
            });
            o.bytes = o
                .slots
                .values()
                .map(|slot| match slot {
                    Slot::Ready(b, _) => b.0.len(),
                    _ => 0,
                })
                .sum();
            let mut to_fetch = Vec::with_capacity(targets.len());
            for url in targets {
                let key = url.as_ref();
                if let Some(Slot::Arriving(flow)) = o.slots.get(key) {
                    flow.release();
                }
                if o.bytes < OPENING_LIMIT && !o.slots.contains_key(key) {
                    o.slots.insert(key.to_owned(), Slot::Pending);
                    to_fetch.push(key.to_owned());
                }
            }
            if !o.slots.is_empty() {
                ensure_reaper_locked(o);
            }
            Some((o.generation, to_fetch))
        } else {
            o.generation += 1;
            o.master_url = master_url.to_owned();
            o.slots.clear();
            o.playlists.clear();
            o.segment_index.clear();
            o.init_cache.clear();
            o.hovered.clear();
            o.bytes = 0;
            o.reaper_active = false;
            None
        }
    };
    OPENING_READY.notify_all();
    if let Some((generation, to_fetch)) = fast_result {
        spawn_claimed_fetches(generation, to_fetch, None);
        return;
    }
    let generation = OPENING.lock().as_ref().map(|o| o.generation).unwrap_or(0);
    let master_url = master_url.to_owned();
    let audio = audio.map(str::to_owned);
    std::thread::spawn(move || {
        let Some(master) = cached_playlist(&master_url) else { return };
        let Some(selected) = select_master(&master, max_height, audio.as_deref(), prefer_avc) else { return };
        for uri in rendition_uris(&selected) {
            let audio = is_audio(&selected, &uri);
            let Some(url) = playlist_url(&master_url, &uri) else { continue };
            let Some(text) = cached_playlist(&url) else { continue };
            if text.contains("#EXT-X-BYTERANGE") || !text.lines().any(|l| l.trim() == "#EXT-X-ENDLIST") {
                continue;
            }
            let mut media_urls = Vec::new();
            for media in seek_media(&text, target, segments_ahead(audio)).into_iter().filter_map(|u| playlist_url(&url, &u)) {
                if claim(generation, &media) {
                    media_urls.push(media);
                }
            }
            spawn_claimed_fetches(generation, media_urls, None);
            install_indexed_playlist(generation, &url, &text, audio);
        }
    });
}

/// Whether what `prefetch_seek` asked for this stream is there, or enough of it to play.
pub(super) fn seek_prefetched(master_url: &str) -> bool {
    OPENING.lock().as_ref().is_some_and(|o| {
        o.master_url == master_url && !o.slots.is_empty() && o.slots.values().all(|s| match s {
            Slot::Pending => false,
            Slot::Arriving(flow) => flow.started(),
            _ => true,
        })
    })
}

/// Starts fetching the segment after `current_url`, which mpv reads and which has
/// arrived: together they would share the connection's speed.
fn prefetch_next_segment(current_url: &str) {
    let (generation, next_url) = {
        let mut guard = OPENING.lock();
        let Some(o) = guard.as_mut() else { return };
        prune_expired_locked(o);
        let Some(&(pl_idx, seg_idx)) = o.segment_index.get(current_url) else { return };
        let Some(next) = o.playlists.get(pl_idx).and_then(|pl| pl.segments.get(seg_idx + 1)).map(|(_, u)| u.clone()) else {
            return;
        };
        let key = next.as_ref();
        if o.bytes >= OPENING_LIMIT || o.slots.contains_key(key) {
            return;
        }
        o.slots.insert(key.to_owned(), Slot::Pending);
        ensure_reaper_locked(o);
        (o.generation, key.to_owned())
    };
    spawn_claimed_fetches(generation, vec![next_url], None);
}

/// The init section and the segments mpv plays first from `start` seconds, in
/// order. Opening a stream reads its first segment to learn the format, also
/// when playback then starts further in, so that one is always included.
fn opening_media(text: &str, start: f64, count: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut segments = 0;
    let mut first = true;
    let mut at = 0.0;
    let mut duration = 0.0;
    for line in text.lines().map(str::trim) {
        if line.starts_with("#EXT-X-MAP:") {
            out.extend(hls_attr(line, "URI"));
        } else if let Some(d) = line.strip_prefix("#EXTINF:") {
            duration = d.split(',').next().and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(0.0);
        } else if !line.is_empty() && !line.starts_with('#') {
            let end = at + duration;
            at = end;
            if end <= start {
                if std::mem::take(&mut first) {
                    out.push(line.to_owned());
                }
                continue;
            }
            first = false;
            out.push(line.to_owned());
            segments += 1;
            if segments == count {
                break;
            }
        }
    }
    out
}

/// Returns up to `count` media segment URIs starting from the segment covering `target` seconds.
fn seek_media(text: &str, target: f64, count: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(count);
    let mut last_seg: Option<&str> = None;
    let mut at = 0.0;
    let mut duration = 0.0;
    for line in text.lines().map(str::trim) {
        if let Some(d) = line.strip_prefix("#EXTINF:") {
            duration = d.split(',').next().and_then(|d| d.trim().parse::<f64>().ok()).unwrap_or(0.0);
        } else if !line.is_empty() && !line.starts_with('#') {
            last_seg = Some(line);
            let end = at + duration;
            at = end;
            if out.is_empty() && end <= target {
                continue;
            }
            out.push(line.to_owned());
            if out.len() == count {
                break;
            }
        }
    }
    if out.is_empty() {
        if let Some(last) = last_seg {
            out.push(last.to_owned());
        }
    }
    out
}

/// Whether `uri` is an audio track of its own in this master playlist.
fn is_audio(selected: &str, uri: &str) -> bool {
    selected.lines().any(|line| line.starts_with("#EXT-X-MEDIA:") && hls_attr(line, "URI").as_deref() == Some(uri))
}

pub(crate) fn rendition_uris(selected: &str) -> Vec<String> {
    selected
        .lines()
        .filter_map(|line| {
            if line.starts_with("#EXT-X-MEDIA:") {
                hls_attr(line, "URI")
            } else if !line.is_empty() && !line.starts_with('#') {
                Some(line.trim().to_owned())
            } else {
                None
            }
        })
        .collect()
}

fn claim(generation: u64, url: &str) -> bool {
    let mut o = OPENING.lock();
    let Some(o) = o.as_mut().filter(|o| o.generation == generation) else { return false };
    prune_expired_locked(o);
    if o.bytes >= OPENING_LIMIT || o.slots.contains_key(url) {
        return false;
    }
    o.slots.insert(url.to_owned(), Slot::Pending);
    ensure_reaper_locked(o);
    true
}

fn finish(generation: u64, url: &str, body: Option<Body>) {
    let mut o = OPENING.lock();
    if let Some(o) = o.as_mut().filter(|o| o.generation == generation) {
        if !matches!(o.slots.get(url), Some(Slot::Pending)) {
            return;
        }
        o.store(url, body);
    }
    drop(o);
    OPENING_READY.notify_all();
}

impl Opening {
    fn store(&mut self, url: &str, body: Option<Body>) {
        prune_expired_locked(self);
        let slot = match body {
            Some(b) if self.bytes + b.0.len() <= OPENING_LIMIT => {
                self.bytes += b.0.len();
                Slot::Ready(b, std::time::Instant::now())
            }
            _ => Slot::Failed,
        };
        self.slots.insert(url.to_owned(), slot);
    }
}

/// What was fetched ahead of a segment mpv asks for, whole or still arriving.
fn take_media(url: &str) -> Option<Taken> {
    if let Some(o) = OPENING.lock().as_mut() {
        if matches!(o.slots.get(url), Some(Slot::Arriving(_))) {
            let Some(Slot::Arriving(flow)) = o.slots.remove(url) else { return None };
            return Some(Taken::Arriving(flow));
        }
    }
    take_opening(url).map(Taken::Whole).or_else(|| take_prewarm(url))
}

/// The prefetched body of `url`, waiting while its download is still running.
/// Each copy is handed out once: later requests (seeks back) go upstream.
fn take_opening(url: &str) -> Option<Body> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let mut o = OPENING.lock();
    loop {
        let state = o.as_mut()?;
        match state.slots.get(url)? {
            Slot::Pending | Slot::Arriving(_) => {}
            Slot::Failed => return None,
            Slot::Ready(_, at) if at.elapsed() >= OPENING_TTL => {
                if let Some(Slot::Ready(expired, _)) = state.slots.remove(url) {
                    state.bytes = state.bytes.saturating_sub(expired.0.len());
                }
                return None;
            }
            Slot::Ready(..) => {
                let Some(Slot::Ready(body, _)) = state.slots.remove(url) else { return None };
                state.bytes = state.bytes.saturating_sub(body.0.len());
                if crate::perf::on() {
                    eprintln!("[proxy] opening prefetch served {} bytes", body.0.len());
                }
                return Some(body);
            }
        }
        if OPENING_READY.wait_until(&mut o, deadline).timed_out() {
            return None;
        }
    }
}

fn fetch_text(url: &str) -> Option<Arc<str>> {
    if let Some(text) = cached_playlist(url) {
        return Some(text);
    }
    let (body, _) = fetch_bytes(url)?;
    let text: Arc<str> = std::str::from_utf8(&body).ok()?.into();
    remember_media_playlist(url, text.clone());
    Some(text)
}

fn fetch_bytes(url: &str) -> Option<Body> {
    for attempt in 0..3u64 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(300 * attempt));
        }
        let Ok(mut r) = agent(url).get(url).header("User-Agent", crate::api::http::BROWSER_UA).call() else { continue };
        if r.status().as_u16() >= 400 {
            continue;
        }
        let mime: Arc<str> = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").into();
        if let Ok(body) = r.body_mut().with_config().limit(32 << 20).read_to_vec() {
            return Some((body.into(), mime));
        }
    }
    None
}

#[cfg(test)]
mod opening_tests {
    use super::*;

    static TEST_GUARD: Mutex<()> = Mutex::new(());

    const PLAYLIST: &str = "#EXTM3U
#EXT-X-MAP:URI=\"init.mp4\"
#EXTINF:5.0,
s0.ts
#EXTINF:5.0,
s1.ts
#EXTINF:5.0,
s2.ts
#EXTINF:5.0,
s3.ts
#EXTINF:5.0,
s4.ts
#EXT-X-ENDLIST
";

    #[test]
    fn opening_reuses_only_complete_audio_playlists() {
        let url = "https://example.invalid/audio.m3u8?track=original";
        remember_media_playlist(url, PLAYLIST.trim_end_matches("#EXT-X-ENDLIST\n").into());
        assert!(cached_playlist(url).is_none());

        remember_media_playlist(url, PLAYLIST.into());
        assert_eq!(fetch_text(url).as_deref(), Some(PLAYLIST));
        assert!(cached_playlist("https://example.invalid/audio.m3u8?track=dub").is_none());
    }

    #[test]
    fn from_the_start_takes_the_init_and_first_segments() {
        assert_eq!(opening_media(PLAYLIST, 0.0, 2), ["init.mp4", "s0.ts", "s1.ts"]);
    }

    #[test]
    fn resuming_takes_the_first_segment_and_the_ones_at_the_position() {
        assert_eq!(opening_media(PLAYLIST, 12.0, 2), ["init.mp4", "s0.ts", "s2.ts", "s3.ts"]);
    }

    #[test]
    fn seek_media_returns_target_and_next_segments_without_init() {
        assert_eq!(seek_media(PLAYLIST, 12.0, 2), ["s2.ts", "s3.ts"]);
        assert_eq!(seek_media(PLAYLIST, 999.0, 2), ["s4.ts"]);
    }

    #[test]
    fn batch_rewrite_playlist_registers_all_entries_and_preserves_order() {
        let p = proxy().unwrap();
        let raw = "#EXTM3U\n#EXT-X-MAP:URI=\"https://cdn.example.com/init.mp4\"\n#EXTINF:5.0,\nhttps://cdn.example.com/seg0\n#EXTINF:5.0,\nhttps://cdn.example.com/seg1.m4s\n#EXT-X-ENDLIST\n";
        let rewritten = rewrite_playlist(p, "https://cdn.example.com/list.m3u8", raw, 0);
        let lines: Vec<&str> = rewritten.lines().collect();
        assert!(lines[1].contains(".mp4\"") && lines[1].contains("/p/"));
        assert!(lines[3].ends_with(".m4s") && lines[3].contains("/p/"));
        assert!(lines[5].ends_with(".m4s") && lines[5].contains("/p/"));
    }

    #[test]
    fn opening_clear_and_keep_alive_proxy_work_end_to_end() {
        let _lock = TEST_GUARD.lock();

        clear_opening();
        let generation = {
            let mut o = OPENING.lock();
            let o = o.get_or_insert_with(Opening::default);
            o.generation += 1;
            o.generation
        };
        let u1 = "https://keepalive.invalid/seg1";
        let u2 = "https://keepalive.invalid/seg2";
        assert!(claim(generation, u1));
        assert!(claim(generation, u2));
        finish(generation, u1, Some((Arc::<[u8]>::from(b"hello".as_slice()), Arc::from("video/mp2t"))));
        finish(generation, u2, Some((Arc::<[u8]>::from(b"world!".as_slice()), Arc::from("video/mp2t"))));

        let p = proxy().unwrap();
        let id1 = register(p, u1, None, PASS);
        let id2 = register(p, u2, None, PASS);

        let mut conn = TcpStream::connect(("127.0.0.1", p.port)).unwrap();
        conn.set_read_timeout(Some(std::time::Duration::from_secs(3))).unwrap();
        let req1 = format!("GET /{}/p/{id1}.ts HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n", p.token);
        let req2 = format!("GET /{}/p/{id2}.ts HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n", p.token);
        conn.write_all(req1.as_bytes()).unwrap();
        conn.write_all(req2.as_bytes()).unwrap();
        conn.flush().unwrap();

        let mut resp = String::new();
        conn.read_to_string(&mut resp).unwrap();
        assert!(resp.contains("Connection: keep-alive\r\n\r\nhello"), "{resp}");
        assert!(resp.contains("Connection: close\r\n\r\nworld!"), "{resp}");

        install_indexed_playlist(generation, "https://keepalive.invalid/pl.m3u8", "#EXTM3U\n#EXTINF:5,\nseg1\n#EXTINF:5,\nseg2\n#EXT-X-ENDLIST\n", false);
        clear_opening();
        let o = OPENING.lock();
        let o = o.as_ref().unwrap();
        assert_eq!(o.bytes, 0);
        assert!(o.slots.is_empty());
        assert!(o.playlists.is_empty());
        assert!(o.segment_index.is_empty());
        assert!(o.init_cache.is_empty());
    }

    #[test]
    fn indexed_playlist_seek_and_preview_reuse_without_refetch() {
        let _lock = TEST_GUARD.lock();

        clear_opening();
        let master_url = "https://seektest.invalid/master.m3u8";
        let generation = {
            let mut o = OPENING.lock();
            let o = o.get_or_insert_with(Opening::default);
            o.generation += 1;
            o.master_url = master_url.into();
            o.generation
        };
        install_indexed_playlist(generation, "https://seektest.invalid/audio.m3u8", PLAYLIST, true);

        // Build expected resolved URLs from PLAYLIST (5s per segment: seg0=0-5, seg1=5-10, seg2=10-15, seg3=15-20)
        let s2 = "https://seektest.invalid/s2.ts";
        let s3 = "https://seektest.invalid/s3.ts";
        {
            let o = OPENING.lock();
            let pl = &o.as_ref().unwrap().playlists[0];
            assert_eq!(pl.init_url.as_deref(), Some("https://seektest.invalid/init.mp4"));
            let segs = seek_segments_indexed(pl, 12.0, 2);
            let picked: Vec<&str> = segs.iter().map(|u| u.as_ref()).collect();
            assert_eq!(picked, [s2, s3]);
        }

        // Seed preview Ready slot (as if mouse_down completed s2 download) + unrelated stale slot
        {
            let mut guard = OPENING.lock();
            let o = guard.as_mut().unwrap();
            o.slots.insert(s2.into(), Slot::Ready((Arc::from(b"preview-s2".as_slice()), Arc::from("video/mp2t")), std::time::Instant::now()));
            o.slots.insert("https://seektest.invalid/stale.ts".into(), Slot::Ready((Arc::from(b"stale".as_slice()), Arc::from("video/mp2t")), std::time::Instant::now()));
            o.bytes = 15;
        }
        // Calling finish for an un-claimed/cancelled URL must be discarded cleanly.
        finish(generation, "https://seektest.invalid/cancelled.ts", Some((Arc::from(b"nope".as_slice()), Arc::from("video/mp2t"))));
        assert!(!OPENING.lock().as_ref().unwrap().slots.contains_key("https://seektest.invalid/cancelled.ts"));

        prefetch_seek(master_url, 1080, None, false, 12.0);
        {
            let guard = OPENING.lock();
            let o = guard.as_ref().unwrap();
            assert!(matches!(o.slots.get(s2), Some(Slot::Ready(..))), "preview slot preserved");
            assert!(o.slots.contains_key(s3), "second target claimed");
            assert!(!o.slots.contains_key("https://seektest.invalid/stale.ts"), "stale slot pruned");
            assert_eq!(o.bytes, b"preview-s2".len());
        }
        clear_opening();
    }

    /// mpv gets the start of a segment while the rest is still on its way.
    #[test]
    fn a_segment_is_served_while_it_arrives() {
        let _lock = TEST_GUARD.lock();
        let p = proxy().unwrap();
        let ask = |url: &str| {
            let id = register(p, url, None, PASS);
            let mut conn = TcpStream::connect(("127.0.0.1", p.port)).unwrap();
            conn.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            conn.write_all(format!("GET /{}/p/{id}.ts HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n", p.token).as_bytes()).unwrap();
            conn
        };
        let arriving = |url: &str| {
            clear_opening();
            let flow = Flow::holding(None);
            let mut o = OPENING.lock();
            o.get_or_insert_with(Opening::default).slots.insert(url.into(), Slot::Arriving(flow.clone()));
            flow
        };

        let url = "https://flow.invalid/a.ts";
        let flow = arriving(url);
        let mut conn = ask(url);
        flow.state.lock().head = Some((Arc::from("video/mp2t"), Some(10)));
        flow.state.lock().data.extend_from_slice(b"first");
        flow.more.notify_all();
        let mut got = String::new();
        let mut buf = [0; 512];
        while !got.ends_with("first") {
            let n = conn.read(&mut buf).unwrap();
            assert_ne!(n, 0, "closed early: {got}");
            got.push_str(std::str::from_utf8(&buf[..n]).unwrap());
        }
        assert!(got.contains("Content-Length: 10\r\n"), "{got}");
        assert!(!abandoned(&flow), "mpv reads it");
        flow.state.lock().data.extend_from_slice(b" last");
        assert!(end_flow(&flow, true), "the next segment is due");
        conn.read_to_string(&mut got).unwrap();
        assert!(got.ends_with("\r\n\r\nfirst last"), "{got}");

        // without a length, and broken off: mpv must see that it is incomplete
        let url = "https://flow.invalid/b.ts";
        let flow = arriving(url);
        let mut conn = ask(url);
        flow.state.lock().head = Some((Arc::from("video/mp2t"), None));
        flow.state.lock().data.extend_from_slice(b"part");
        end_flow(&flow, false);
        let mut got = String::new();
        let _ = conn.read_to_string(&mut got);
        assert!(got.contains("chunked") && got.ends_with("4\r\npart\r\n"), "{got}");
        clear_opening();
    }

    /// Hovering keeps one place, a seek keeps what it needs, and the rest stops.
    #[test]
    fn what_nobody_waits_for_is_dropped() {
        let _lock = TEST_GUARD.lock();
        clear_opening();
        let master = "https://drop.invalid/master.m3u8";
        let generation = {
            let mut o = OPENING.lock();
            let o = o.get_or_insert_with(Opening::default);
            o.master_url = master.into();
            o.generation
        };
        install_indexed_playlist(generation, "https://drop.invalid/video.m3u8", PLAYLIST, false);
        let flow = |url: &str| match OPENING.lock().as_ref().unwrap().slots.get(url) {
            Some(Slot::Arriving(flow)) => Some(flow.clone()),
            _ => None,
        };
        let (s1, s3) = ("https://drop.invalid/s1.ts", "https://drop.invalid/s3.ts");
        prefetch_seek_preview(master, 7.0, true);
        let first = flow(s1).expect("the place under the pointer");
        assert_eq!(first.state.lock().hold, Some(HOVER_BYTES));
        prefetch_seek_preview(master, 17.0, true);
        assert!(flow(s1).is_none(), "the pointer went on");
        // a click there: the whole segment, and no second copy of it
        let held = flow(s3).expect("the new place");
        prefetch_seek_preview(master, 17.0, false);
        assert!(Arc::ptr_eq(&held, &flow(s3).unwrap()));
        assert_eq!(held.state.lock().hold, None);
        prefetch_seek(master, 1080, None, false, 17.0);
        assert!(Arc::ptr_eq(&held, &flow(s3).unwrap()));
        assert!(flow("https://drop.invalid/s4.ts").is_none(), "the next one waits its turn");
        drop(held);
        prefetch_seek(master, 1080, None, false, 1.0);
        assert!(flow(s3).is_none(), "another seek");
        clear_opening();
    }

    #[test]
    fn prewarm_vod_media_populates_and_clear_opening_drops_it() {
        let _lock = TEST_GUARD.lock();

        clear_opening();
        assert_eq!(
            first_opening_media("#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:5.0,\ns0.ts\n#EXTINF:5.0,\ns1.ts\n#EXT-X-ENDLIST\n"),
            ["init.mp4", "s0.ts"]
        );

        let url = "https://prewarm.invalid/mock-seg0";
        {
            let mut guard = PREWARM.lock();
            let p = guard.get_or_insert_with(Prewarm::default);
            p.generation += 1;
            p.owner = "https://prewarm.invalid/master.m3u8".into();
            p.slots.insert(url.into(), Slot::Ready((Arc::from(b"seg0-data".as_slice()), Arc::from("video/mp2t")), std::time::Instant::now()));
            p.bytes = 9;
        }
        assert!(has_prewarm(url));
        let Some(Taken::Whole(taken)) = take_prewarm(url) else { panic!("prewarm missed") };
        assert_eq!(&*taken.0, b"seg0-data");
        assert!(!has_prewarm(url));

        {
            let mut guard = PREWARM.lock();
            let p = guard.get_or_insert_with(Prewarm::default);
            p.slots.insert(url.into(), Slot::Ready((Arc::from(b"seg0-data".as_slice()), Arc::from("video/mp2t")), std::time::Instant::now()));
            p.bytes = 9;
        }
        clear_opening();
        assert!(!has_prewarm(url));
        assert_eq!(PREWARM.lock().as_ref().unwrap().bytes, 0);
    }
}

#[cfg(test)]
mod caption_fallback_tests {
    use super::without_translation;

    #[test]
    fn only_translated_captions_have_an_original_to_fall_back_to() {
        assert_eq!(without_translation("https://x/api/timedtext?v=a&fmt=vtt&tlang=de").as_deref(), Some("https://x/api/timedtext?v=a&fmt=vtt"));
        assert_eq!(without_translation("https://x/api/timedtext?v=a&fmt=vtt"), None);
        assert_eq!(without_translation("https://x/api/timedtext"), None);
    }
}

#[cfg(test)]
mod token_tests {
    #[test]
    fn requests_need_the_secret() {
        let t = "0123abcd";
        assert_eq!(super::strip_token("/0123abcd/s/5", t), Some("/s/5"));
        assert_eq!(super::strip_token("/s/5", t), None);
        assert_eq!(super::strip_token("/0123abce/s/5", t), None);
        assert_eq!(super::strip_token("/0123abcds/5", t), None);
        assert_eq!(super::strip_token("/01", t), None);
    }

    #[test]
    fn local_url_proxies_googlevideo_streams() {
        let proxied = super::local_url(
            "https://r1.googlevideo.com/videoplayback?expire=1&id=x",
            Some(1234),
            "video/mp4",
        );
        assert!(proxied.starts_with("http://127.0.0.1:"), "{proxied}");
        assert!(proxied.contains("/s/"), "{proxied}");
        assert_eq!(
            super::local_url("/tmp/video.mp4", None, "video/mp4"),
            "/tmp/video.mp4"
        );
        assert_eq!(
            super::local_url("https://example.com/video.mp4", None, "video/mp4"),
            "https://example.com/video.mp4"
        );
    }

    #[test]
    fn local_pass_proxies_only_http_urls_with_secret() {
        assert_eq!(super::local_pass("/tmp/local.vtt"), "/tmp/local.vtt");
        let proxied = super::local_pass("https://www.youtube.com/api/timedtext?v=abc");
        let rest = proxied.strip_prefix("http://127.0.0.1:").expect("loopback url");
        let path = rest.split_once('/').expect("path").1;
        let (token, tail) = path.split_once('/').expect("token prefix");
        assert_eq!(token.len(), 48, "48-hex-char session secret");
        assert!(tail.starts_with("p/"), "pass route: {tail}");
    }
}

#[cfg(test)]
mod live_hls_table_tests {
    use super::*;

    fn test_proxy() -> Proxy {
        Proxy {
            port: 12345,
            token: "testtoken".into(),
            table: Mutex::new(StreamTable::default()),
        }
    }

    #[test]
    fn live_playlist_reloads_deduplicate_and_never_evict_playlists() {
        let p = test_proxy();
        let master = "https://manifest.googlevideo.com/api/manifest/hls_variant/master.m3u8";
        let media = "https://manifest.googlevideo.com/api/manifest/hls_playlist/live720.m3u8";
        let master_id = register(&p, master, None, HLS);
        let media_id = register(&p, media, None, HLS);

        // Simulate 50 reloads of a 720-segment sliding DVR window (advancing 1 segment per reload).
        let mut reload0_seg0 = None;
        let mut reload0_seg1 = None;
        for reload in 0..50usize {
            // Simulate mpv requesting the media playlist before rewriting it.
            assert_eq!(p.table.lock().get_url(media_id).as_deref(), Some(media));
            let mut playlist = String::from("#EXTM3U\n#EXT-X-TARGETDURATION:5\n");
            for seg in reload..(reload + 720) {
                playlist.push_str("#EXTINF:5.0,\n");
                playlist.push_str(&format!(
                    "https://rr1.googlevideo.com/videoplayback/sq/{seg}/file/seg.ts\n"
                ));
            }
            let rewritten = rewrite_playlist(&p, media, &playlist, 0);
            if reload == 0 {
                let mut lines = rewritten.lines().filter(|l| l.contains("/p/"));
                reload0_seg0 = lines.next().map(str::to_owned);
                reload0_seg1 = lines.next().map(str::to_owned);
            } else if reload == 1 {
                // Segments 1..719 were already registered, so seg 1 reuses its existing proxy URL.
                let lines: Vec<&str> = rewritten.lines().filter(|l| l.contains("/p/")).collect();
                assert_eq!(lines.len(), 720);
                assert_eq!(Some(lines[0].to_string()), reload0_seg1);
                assert_ne!(Some(lines[0].to_string()), reload0_seg0);
            }
        }

        let mut table = p.table.lock();
        // 2 HLS playlists + 720 initial segments + 49 newly arrived segments = 771 entries.
        assert_eq!(table.streams.len(), 771);
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(
            indexed,
            table.streams.len(),
            "dedup index must stay in sync with streams"
        );
        assert_eq!(table.get_url(master_id).as_deref(), Some(master));
        assert_eq!(table.get_url(media_id).as_deref(), Some(media));
    }

    #[test]
    fn long_vod_keeps_every_segment_of_its_video_and_audio_playlists() {
        let p = test_proxy();
        // a 14.5 h video: 11 068 segments of 5.33 s in each rendition
        let playlist = |itag: u32| {
            let mut text = String::from("#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:7\n");
            for sq in 0..11_068 {
                text.push_str(&format!("#EXTINF:5.333333,\nhttps://rr1.googlevideo.com/videoplayback/itag/{itag}/sq/{sq}/file/seg.ts\n"));
            }
            text.push_str("#EXT-X-ENDLIST\n");
            text
        };
        let base = "https://manifest.googlevideo.com/api/manifest/hls_playlist/";
        let video = rewrite_playlist(&p, base, &playlist(311), 0);
        let audio = rewrite_playlist(&p, base, &playlist(234), 0);
        let mut table = p.table.lock();
        for line in video.lines().chain(audio.lines()).filter(|l| l.contains("/p/")) {
            let id: u64 = line.rsplit('/').next().and_then(|f| f.split('.').next()).and_then(|n| n.parse().ok()).unwrap();
            assert!(table.get_url(id).is_some(), "segment {line} was evicted");
        }
    }

    #[test]
    fn unique_segment_churn_past_eviction_limit_keeps_hls_playlists_and_bounds_table() {
        let p = test_proxy();
        let master = "https://manifest.googlevideo.com/api/manifest/hls_variant/master.m3u8";
        let media = "https://manifest.googlevideo.com/api/manifest/hls_playlist/live1080.m3u8";
        let master_id = register(&p, master, None, HLS);
        let media_id = register(&p, media, None, HLS);

        // Even if every reload produces 720 brand-new unique segment URLs (past MAX_ENTRIES),
        // cleanup must stay bounded and NEVER evict the active HLS playlist entries.
        let mut last_seg_id = 0;
        for reload in 0..(MAX_ENTRIES / 720 + 20) {
            assert_eq!(p.table.lock().get_url(media_id).as_deref(), Some(media));
            for seg in 0..720usize {
                let url =
                    format!("https://rr1.googlevideo.com/videoplayback/r{reload}/sq/{seg}/seg.ts");
                last_seg_id = register(&p, &url, None, PASS);
            }
        }

        let mut table = p.table.lock();
        assert!(
            table.streams.len() <= MAX_ENTRIES,
            "table grew to {}",
            table.streams.len()
        );
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(
            indexed,
            table.streams.len(),
            "dedup index must stay in sync with streams"
        );
        assert_eq!(table.get_url(master_id).as_deref(), Some(master));
        assert_eq!(table.get_url(media_id).as_deref(), Some(media));
        assert!(
            table.get_url(last_seg_id).is_some(),
            "most recent segment must remain resolvable"
        );
    }

    #[test]
    fn hls_cap_evicts_least_recently_used_playlists_and_keeps_index_in_sync() {
        let p = test_proxy();
        let active = "https://manifest.googlevideo.com/api/manifest/hls_playlist/active.m3u8";
        let active_id = register(&p, active, None, HLS);

        let mut stale_ids = Vec::with_capacity(MAX_HLS_ENTRIES + 50);
        for i in 0..(MAX_HLS_ENTRIES + 50) {
            let url =
                format!("https://manifest.googlevideo.com/api/manifest/hls_playlist/old{i}.m3u8");
            stale_ids.push(register(&p, &url, None, HLS));
        }
        // Keep the active playlist fresher than the oldest stale playlists.
        assert_eq!(p.table.lock().get_url(active_id).as_deref(), Some(active));

        // Fill with non-HLS entries until eviction triggers.
        for seg in 0..MAX_ENTRIES {
            let url = format!("https://rr1.googlevideo.com/videoplayback/seg/{seg}.ts");
            register(&p, &url, None, PASS);
        }

        let mut table = p.table.lock();
        let hls_count = table.streams.values().filter(|e| e.mime == HLS).count();
        assert_eq!(hls_count, MAX_HLS_ENTRIES);
        assert!(table.streams.len() <= MAX_ENTRIES);
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(
            indexed,
            table.streams.len(),
            "dedup index must stay in sync with streams"
        );
        assert_eq!(table.get_url(active_id).as_deref(), Some(active));
        assert!(
            table.get_url(stale_ids[0]).is_none(),
            "oldest untouched HLS playlist should be evicted once cap is exceeded"
        );
    }

    #[test]
    fn register_deduplicates_by_url_and_mime_and_fills_missing_length() {
        let p = test_proxy();
        let url = "https://rr1.googlevideo.com/videoplayback?id=1";
        let id_pass = register(&p, url, None, PASS);
        let id_pass_again = register(&p, url, Some(4096), PASS);
        let id_pass_no_len = register(&p, url, None, PASS);
        let id_hls = register(&p, url, None, HLS);
        assert_eq!(id_pass, id_pass_again);
        assert_eq!(id_pass, id_pass_no_len);
        assert_ne!(id_pass, id_hls);
        let mut table = p.table.lock();
        assert_eq!(
            table.get_stream(id_pass).map(|(_, l, _, _)| l),
            Some(Some(4096))
        );
        let indexed: usize = table.by_key.values().map(HashMap::len).sum();
        assert_eq!(indexed, table.streams.len());
    }
}

#[cfg(test)]
mod range_prefetch_tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn request(socket: &TcpStream) -> String {
        socket.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut reader = BufReader::new(socket);
        let mut request = String::new();
        while !request.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut request).unwrap(), 0);
        }
        request.to_ascii_lowercase()
    }

    // A mock CDN whose first response is interrupted after a known prefix.
    // Keep the read timeout unchanged: the timeout variant leaves the first
    // socket open until the proxy's real per-read timeout causes a second GET.
    fn accept_pass(listener: &TcpListener, wait: Duration) -> TcpStream {
        let deadline = Instant::now() + wait;
        loop {
            match listener.accept() {
                Ok((socket, _)) => {
                    socket.set_nonblocking(false).unwrap();
                    return socket;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("mock CDN did not receive request: {e}"),
            }
        }
    }

    fn interrupted_pass(
        initial_range: &str,
        first: &'static [u8],
        resume_range: &'static str,
        second: &'static [u8],
        timeout: bool,
    ) -> Vec<u8> {
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        upstream.set_nonblocking(true).unwrap();
        let url = format!("http://{}/segment", upstream.local_addr().unwrap());
        let p = proxy().unwrap();
        let id = register(p, &url, None, PASS);
        let expected_initial = initial_range.to_ascii_lowercase();
        let server = std::thread::spawn(move || {
            let mut socket = accept_pass(&upstream, Duration::from_secs(5));
            let first_request = request(&socket);
            assert!(first_request.contains("accept-encoding: identity\r\n"), "{first_request}");
            if expected_initial.is_empty() {
                assert!(!first_request.contains("\r\nrange:"), "{first_request}");
            } else {
                assert!(first_request.contains(&expected_initial), "{first_request}");
            }
            socket.write_all(first).unwrap();
            let held = if timeout {
                Some(socket)
            } else {
                drop(socket);
                None
            };
            let mut resumed = accept_pass(&upstream, Duration::from_secs(if timeout { 20 } else { 5 }));
            let resumed_request = request(&resumed);
            assert!(resumed_request.contains(resume_range), "{resumed_request}");
            assert!(resumed_request.contains("accept-encoding: identity\r\n"), "{resumed_request}");
            resumed.write_all(second).unwrap();
            drop(held);
        });
        let mut client = TcpStream::connect(("127.0.0.1", p.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(client, "GET /{}/p/{id} HTTP/1.1\r\nHost: localhost\r\n{initial_range}Connection: close\r\n\r\n", p.token).unwrap();
        let mut result = Vec::new();
        let read = client.read_to_end(&mut result);
        server.join().unwrap();
        read.unwrap();
        result
    }

    fn pass_body(response: &[u8]) -> &[u8] {
        let end = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        &response[end + 4..]
    }

    #[test]
    fn hls_pass_resumes_after_real_read_timeout() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            true,
        );
        assert!(response.starts_with(b"HTTP/1.1 200 OK\r\n"));
        assert_eq!(pass_body(&response), b"abcdef");
    }

    #[test]
    fn hls_pass_resumes_after_premature_eof() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            false,
        );
        assert_eq!(pass_body(&response), b"abcdef");
    }

    #[test]
    fn hls_pass_ignored_resume_range_does_not_overrun_bounded_span() {
        let response = interrupted_pass(
            "Range: bytes=2-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-5/8\r\nContent-Length: 4\r\nConnection: close\r\n\r\ncd",
            "range: bytes=4-5\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\nabcdefgh",
            false,
        );
        assert!(response.starts_with(b"HTTP/1.1 206 Partial Content\r\n"));
        assert_eq!(pass_body(&response), b"cdef");
    }

    #[test]
    fn hls_pass_rejects_resume_with_wrong_offset() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-5/6\r\nContent-Length: 4\r\nConnection: close\r\n\r\ncdef",
            false,
        );
        // Headers were already sent; failure is represented by a short body,
        // never by appending bytes at the wrong offset or another status line.
        assert_eq!(pass_body(&response), b"abc");
    }

    #[test]
    fn hls_pass_rejects_resume_with_changed_total() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/7\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            false,
        );
        assert_eq!(pass_body(&response), b"abc");
    }

    #[test]
    fn hls_pass_rejects_chunked_resume_without_provable_end() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n3\r\nabc\r\n",
            "range: bytes=3-\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/*\r\nContent-Length: 3\r\nConnection: close\r\n\r\ndef",
            false,
        );
        let body = pass_body(&response);
        assert!(body.windows(3).any(|w| w == b"abc"), "{body:?}");
        assert!(!body.ends_with(b"0\r\n\r\n"), "{body:?}");
        assert!(!body.windows(3).any(|w| w == b"def"), "{body:?}");
    }

    #[test]
    fn hls_pass_rejects_invalid_content_range_length() {
        let response = interrupted_pass(
            "",
            b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nabc",
            "range: bytes=3-5\r\n",
            b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 2\r\nConnection: close\r\n\r\nde",
            false,
        );
        assert_eq!(pass_body(&response), b"abc");
    }

    #[test]
    fn requests_the_next_range_before_the_first_body_finishes() {
        let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
        let total = FIRST_CHUNK + 3;
        let proxy = proxy().unwrap();
        let url = format!("http://{}/data", upstream.local_addr().unwrap());
        let id = register(proxy, &url, Some(total), "application/octet-stream");
        let server = std::thread::spawn(move || {
            let (mut first, _) = upstream.accept().unwrap();
            assert!(request(&first).contains(&format!("range: bytes=0-{}", FIRST_CHUNK - 1)));
            write!(first, "HTTP/1.1 206 Partial Content\r\nContent-Length: {FIRST_CHUNK}\r\nConnection: close\r\n\r\n").unwrap();
            upstream.set_nonblocking(true).unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            let second = loop {
                match upstream.accept() {
                    Ok((socket, _)) => break Some(socket),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break None,
                }
            };
            let Some(mut second) = second else { return false };
            assert!(request(&second).contains(&format!("range: bytes={FIRST_CHUNK}-{}", total - 1)));
            second.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\nConnection: close\r\n\r\nend").unwrap();
            first.write_all(&vec![b'a'; FIRST_CHUNK as usize]).unwrap();
            true
        });
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(client, "GET /{}/s/{id} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n", proxy.token).unwrap();
        let mut result = Vec::new();
        let bytes = client.read_to_end(&mut result);
        assert!(server.join().unwrap(), "next request started after the first body");
        bytes.unwrap();
        let body = result.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        assert_eq!(result.len() - body, total as usize);
        assert!(result[body..body + FIRST_CHUNK as usize].iter().all(|&b| b == b'a'));
        assert!(result.ends_with(b"end"));
    }

    #[test]
    fn unknown_length_with_an_unreachable_upstream_is_502() {
        let proxy = proxy().unwrap();
        // Bind and release a port so connections to it are refused.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let id = register(proxy, &format!("http://127.0.0.1:{port}/gone"), None, "video/mp4");
        let mut client = TcpStream::connect(("127.0.0.1", proxy.port)).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(client, "GET /{}/s/{id} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n", proxy.token).unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 502"), "{response}");
    }
}

#[cfg(test)]
mod live_proxy_tests {
    use std::io::Read;

    fn get(url: &str) -> (u16, usize) {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let mut r = agent.get(url).header("Range", "bytes=0-65535").call().unwrap();
        let status = r.status().as_u16();
        let mut buf = Vec::new();
        let _ = r.body_mut().as_reader().take(65536).read_to_end(&mut buf);
        (status, buf.len())
    }

    /// A real video through the proxy: served with the secret, refused without it.
    #[test]
    #[ignore = "network"]
    fn serves_real_streams_only_with_the_secret() {
        for id in ["dQw4w9WgXcQ", "bvMPTXaLq5k"] {
            let info = crate::api::streams::get_streams(id).unwrap();
            let url = if let Some(hls) = &info.hls_url {
                super::local_hls(hls, 720, None)
            } else {
                let f = info.video.first().unwrap();
                super::local_url(&f.url, f.content_length, &f.mime)
            };
            assert!(url.starts_with("http://127.0.0.1:"), "{url}");
            let (status, n) = get(&url);
            eprintln!("{id}: {} via {} -> {status}, {n} bytes", info.source, &url[..url.len().min(90)]);
            assert!((200..300).contains(&status) && n > 0, "{id}: {status}");
            // the same path without the secret
            let p = super::proxy().unwrap();
            let bare = url.replacen(&format!("/{}", p.token), "", 1);
            assert_eq!(get(&bare).0, 403);
        }
    }

    fn text(url: &str) -> String {
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        agent.get(url).call().unwrap().body_mut().read_to_string().unwrap()
    }

    /// A 4K video (VID overrides it): its segments are bigger than the socket
    /// buffers, so a reader that stops part-way also stops the upstream read.
    fn hls_4k_master() -> (String, String) {
        let id = std::env::var("VID").unwrap_or_else(|_| "LXb3EKWsInQ".into());
        let info = crate::api::streams::get_streams(&id).unwrap();
        (id, super::local_hls(info.hls_url.as_deref().expect("an HLS stream"), 2160, None))
    }

    /// A reader that pauses part-way through a segment for longer than the
    /// upstream body timeout still gets the whole segment.
    #[test]
    #[ignore = "network, ~45 s"]
    fn hls_segment_survives_a_paused_reader() {
        let (id, master) = hls_4k_master();
        let variant = text(&master).lines().filter(|l| l.contains("/h/")).last().expect("variant").to_string();
        let seg = text(&variant).lines().filter(|l| l.contains("/p/")).nth(3).expect("segment").to_string();
        let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
        let full = agent.get(&seg).call().unwrap().body_mut().with_config().limit(256 << 20).read_to_vec().unwrap();
        assert!(full.len() > 8 << 20, "segment too small to block the proxy: {}", full.len());
        let mut r = agent.get(&seg).call().unwrap().into_body().into_reader();
        let mut slow = vec![0u8; 64 * 1024];
        r.read_exact(&mut slow).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(40));
        let rest = r.read_to_end(&mut slow);
        eprintln!("{id}: segment {} bytes, paused read got {} ({rest:?})", full.len(), slow.len());
        assert!(slow == full, "the paused read lost part of the segment");
    }

    /// End to end: mpv pauses for longer than the upstream body timeout while its
    /// cache is full (so mid-segment), then plays on. The picture must keep going.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "network, macOS libmpv, ~90 s"]
    fn mpv_plays_on_after_a_long_pause() {
        use std::time::{Duration, Instant};
        let (id, master) = hls_4k_master();
        let log = std::env::temp_dir().join(format!("streamtube-pause-test-{}.log", std::process::id()));
        let frames = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let counter = frames.clone();
        let mpv = crate::player::mpv::Mpv::new(
            &[
                ("vo", "libmpv"),
                ("ao", "null"),
                ("hwdec", "auto-copy"),
                ("config", "no"),
                ("keep-open", "yes"),
                ("cache", "yes"),
                ("demuxer-max-bytes", "48MiB"),
                ("demuxer-readahead-secs", "40"),
                ("network-timeout", "20"),
                ("log-file", log.to_str().unwrap()),
            ],
            move |ev| {
                if matches!(ev, crate::player::mpv::MpvEvent::Frame) {
                    counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            },
        )
        .expect("libmpv");
        mpv.set_render_size(64, 36);
        mpv.command_sync(&["loadfile", &master]).unwrap();
        let time = || mpv.get_string("time-pos").and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
        let until = |secs: f64, limit: u64| {
            let end = Instant::now() + Duration::from_secs(limit);
            while time() < secs && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(200));
            }
            time()
        };
        assert!(until(3.0, 60) >= 3.0, "playback did not start");
        mpv.set("pause", "yes");
        std::thread::sleep(Duration::from_secs(45));
        let paused_at = time();
        let before = frames.load(std::sync::atomic::Ordering::Relaxed);
        mpv.set("pause", "no");
        // play well past what the cache held when the pause began
        let reached = until(paused_at + 45.0, 120);
        let after = frames.load(std::sync::atomic::Ordering::Relaxed) - before;
        drop(mpv);
        let log_text = std::fs::read_to_string(&log).unwrap_or_default();
        let broken = log_text
            .lines()
            .filter(|l| l.contains("Error while decoding") || l.contains("Invalid frame marker") || l.contains("video EOF"))
            .count();
        eprintln!("{id}: paused at {paused_at:.1}s, reached {reached:.1}s, {after} frames after resuming, {broken} decode-error/EOF lines, log {}", log.display());
        assert!(reached >= paused_at + 45.0, "playback stopped at {reached:.1}s");
        assert_eq!(broken, 0, "the video broke after the pause, see {}", log.display());
        assert!(after > 45 * 20, "only {after} video frames in 45 s after resuming");
    }
}
