//! Progress bars to keep or pass on: a plain .zip with the pictures of the memes
//! folder, the user's own picture and how the bar is set. Only what such a file needs
//! of the zip format is here (written stored, read stored or deflated), on top of the
//! inflate and CRC code the app has anyway.
use crate::player::bar_style;
use crate::store;
use anyhow::{Context as _, Result, ensure};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// How the bar is set, next to the pictures.
const LOOK: &str = "progress-bar.json";
/// The user's own picture, before its extension.
const OWN: &str = "progress-picture";
const MAX_PACK: u64 = 256 << 20;
const MAX_LOOK: u64 = 64 << 10;

/// What an import did.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Imported {
    pub added: usize,
    /// pictures whose name is taken; those stay as they are
    pub had: usize,
    /// the bar's settings came along and are in use
    pub look: bool,
}

/// Writes every picture and the bar's settings to `path`; returns the number of pictures.
/// Slow: not on the UI thread.
pub(crate) fn export(path: &Path) -> Result<usize> {
    let mut files: Vec<(String, PathBuf)> = bar_style::memes().iter().map(|m| (m.file_name(), m.path().to_path_buf())).collect();
    let own = bar_style::custom_path();
    if let Some(kind) = std::fs::read(&own).ok().and_then(|b| kind(&b)) {
        files.push((format!("{OWN}.{kind}"), own));
    }
    let mut look = serde_json::to_value(&*store::settings_snapshot())?;
    if let Some(all) = look.as_object_mut() {
        all.retain(|key, _| key.starts_with("progress_"));
    }
    // a file that is already there is only replaced by a complete one
    let tmp = path.with_extension("zip.tmp");
    let write = || -> Result<usize> {
        let mut zip = Zip::new(std::io::BufWriter::new(std::fs::File::create(&tmp)?));
        let mut count = 0;
        for (name, file) in &files {
            // one that was deleted meanwhile is no reason to stop
            if let Ok(bytes) = std::fs::read(file) {
                zip.add(name, &bytes)?;
                count += 1;
            }
        }
        zip.add(LOOK, &serde_json::to_vec_pretty(&look)?)?;
        zip.finish()?;
        std::fs::rename(&tmp, path)?;
        Ok(count)
    };
    let written = write();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Adds the pictures in `paths` (packs, or pictures themselves) and takes over the bar's
/// settings of a pack that has them. Nothing that is there is replaced. Slow: not on the
/// UI thread.
pub(crate) fn import(paths: &[PathBuf]) -> Result<Imported> {
    let dir = bar_style::memes_dir();
    std::fs::create_dir_all(&dir)?;
    let mut names: Vec<String> = bar_style::read_memes(&dir).into_iter().map(|m| m.name).collect();
    let mut done = Imported::default();
    let mut look = None;
    let mut own = None;
    for path in paths {
        let size = std::fs::metadata(path)?.len();
        ensure!(size <= MAX_PACK, "the file is larger than {} MB", MAX_PACK >> 20);
        let bytes = std::fs::read(path)?;
        if !bytes.starts_with(b"PK") {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            add_picture(&dir, &name, &bytes, &mut names, &mut done)?;
            continue;
        }
        for entry in entries(&bytes)? {
            let Some(name) = file_name(&entry.name) else { continue };
            if name == LOOK {
                look = entry.read(&bytes, MAX_LOOK).and_then(|b| serde_json::from_slice(&b).ok());
            } else if picture_kind(&name).is_some() {
                let Some(picture) = entry.read(&bytes, bar_style::CUSTOM_LIMIT) else { continue };
                if name.rsplit_once('.').is_some_and(|(stem, _)| stem == OWN) {
                    own = Some(picture);
                } else {
                    add_picture(&dir, &name, &picture, &mut names, &mut done)?;
                }
            }
        }
    }
    let mut own_is_theirs = false;
    if let Some(picture) = own.filter(|b| kind(b).is_some()) {
        if bar_style::custom_path().is_file() {
            done.had += 1;
        } else {
            std::fs::write(bar_style::custom_path(), picture)?;
            own_is_theirs = true;
            done.added += 1;
        }
    }
    bar_style::find_new_memes();
    if let Some(serde_json::Value::Object(theirs)) = look {
        store::update_settings(|s| done.look = take_look(s, theirs, own_is_theirs));
    }
    ensure!(done != Imported::default(), "no pictures or progress bar settings in it");
    Ok(done)
}

/// Puts the bar's settings of a pack into `s`; false when they aren't usable.
fn take_look(s: &mut store::Settings, theirs: serde_json::Map<String, serde_json::Value>, own_is_theirs: bool) -> bool {
    let Ok(serde_json::Value::Object(mut all)) = serde_json::to_value(&*s) else { return false };
    let mut any = false;
    for (key, value) in theirs {
        // their "own picture" would be another one here
        let other_picture = key == "progress_style" && value == "custom" && !own_is_theirs;
        if key.starts_with("progress_") && all.contains_key(&key) && !other_picture {
            all.insert(key, value);
            any = true;
        }
    }
    match serde_json::from_value(serde_json::Value::Object(all)) {
        Ok(new) if any => {
            *s = new;
            true
        }
        _ => false,
    }
}

fn add_picture(dir: &Path, name: &str, bytes: &[u8], names: &mut Vec<String>, done: &mut Imported) -> Result<()> {
    let Some(file) = file_name(name).filter(|n| picture_kind(n).is_some()) else { return Ok(()) };
    if bytes.len() as u64 > bar_style::CUSTOM_LIMIT || kind(bytes).is_none() {
        return Ok(());
    }
    let meme = bar_style::meme_name_of(Path::new(&file));
    if names.contains(&meme) || dir.join(&file).exists() {
        done.had += 1;
        return Ok(());
    }
    if names.len() < bar_style::MEME_LIMIT {
        std::fs::write(dir.join(&file), bytes)?;
        names.push(meme);
        done.added += 1;
    }
    Ok(())
}

/// The extension that goes with a picture's first bytes.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    Some(match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => "gif",
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::WebP => "webp",
        _ => return None,
    })
}

fn picture_kind(name: &str) -> Option<&str> {
    let (_, kind) = name.rsplit_once('.')?;
    bar_style::PICTURE_KINDS.iter().any(|k| kind.eq_ignore_ascii_case(k)).then_some(kind)
}

/// The last part of a name in a pack, safe to use as a file name on every system: a
/// pack can hold any name, "..\\..\\x" too.
fn file_name(entry: &str) -> Option<String> {
    let last = entry.rsplit(['/', '\\']).next()?;
    // what macOS adds beside each file
    if entry.starts_with("__MACOSX") || last.starts_with('.') {
        return None;
    }
    let clean: String = last.chars().filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c)).collect();
    let clean = clean.trim_matches([' ', '.']);
    let (stem, kind) = clean.rsplit_once('.')?;
    let stem: String = stem.trim_end().chars().take(100).collect();
    let device = stem.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str())
        || device.len() == 4 && (device.starts_with("COM") || device.starts_with("LPT")) && device.ends_with(|c: char| c.is_ascii_digit());
    (!stem.is_empty()).then(|| format!("{}{stem}.{kind}", if reserved { "_" } else { "" }))
}

// ---- the zip format ---------------------------------------------------------

const LOCAL: u32 = 0x0403_4B50;
const CENTRAL: u32 = 0x0201_4B50;
const END: u32 = 0x0605_4B50;
/// 1 January 1980, the first day a zip can name
const DAY: u16 = 0x21;
/// names are UTF-8
const UTF8: u16 = 0x800;

struct Zip<W: Write> {
    out: W,
    at: u64,
    central: Vec<u8>,
    count: u16,
}

impl<W: Write> Zip<W> {
    fn new(out: W) -> Self {
        Self { out, at: 0, central: Vec::new(), count: 0 }
    }

    /// Adds a file as it is: pictures don't get smaller.
    fn add(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        let size = u32::try_from(bytes.len())?;
        let at = u32::try_from(self.at).context("too many pictures for one file")?;
        let mut crc = flate2::Crc::new();
        crc.update(bytes);
        // the part both headers share: version, flags, method, time, day, CRC, sizes, name length, extra
        let mut common = Vec::new();
        for v in [20, UTF8, 0, 0, DAY] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc.sum(), size, size] {
            common.extend(v.to_le_bytes());
        }
        common.extend(u16::try_from(name.len())?.to_le_bytes());
        common.extend([0; 2]);
        self.out.write_all(&LOCAL.to_le_bytes())?;
        self.out.write_all(&common)?;
        self.out.write_all(name.as_bytes())?;
        self.out.write_all(bytes)?;
        self.at += 4 + common.len() as u64 + name.len() as u64 + bytes.len() as u64;
        self.central.extend(CENTRAL.to_le_bytes());
        self.central.extend(20u16.to_le_bytes());
        self.central.extend(common);
        // comment length, disk, attributes
        self.central.extend([0; 10]);
        self.central.extend(at.to_le_bytes());
        self.central.extend(name.as_bytes());
        self.count += 1;
        Ok(())
    }

    fn finish(mut self) -> Result<()> {
        let at = u32::try_from(self.at).context("too many pictures for one file")?;
        self.out.write_all(&self.central)?;
        self.out.write_all(&END.to_le_bytes())?;
        self.out.write_all(&[0; 4])?;
        self.out.write_all(&self.count.to_le_bytes())?;
        self.out.write_all(&self.count.to_le_bytes())?;
        self.out.write_all(&u32::try_from(self.central.len())?.to_le_bytes())?;
        self.out.write_all(&at.to_le_bytes())?;
        self.out.write_all(&[0; 2])?;
        self.out.flush()?;
        Ok(())
    }
}

struct Entry {
    name: String,
    deflated: bool,
    crc: u32,
    /// packed
    size: usize,
    at: usize,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The files listed in a zip, without the ones that are encrypted or packed some rare way.
fn entries(zip: &[u8]) -> Result<Vec<Entry>> {
    // the end record is followed only by a comment
    let end = (zip.len().saturating_sub(22 + 0xFFFF)..=zip.len().saturating_sub(22)).rev().find(|&i| u32_at(zip, i) == Some(END));
    let end = end.context("not a complete .zip file")?;
    let count = u16_at(zip, end + 10).unwrap_or(0);
    let mut at = u32_at(zip, end + 16).unwrap_or(0) as usize;
    let mut list = Vec::new();
    for _ in 0..count {
        let entry = || -> Option<(Entry, bool, usize)> {
            if u32_at(zip, at)? != CENTRAL {
                return None;
            }
            let (flags, method) = (u16_at(zip, at + 8)?, u16_at(zip, at + 10)?);
            let name_len = u16_at(zip, at + 28)? as usize;
            let name = zip.get(at + 46..at + 46 + name_len)?;
            let entry = Entry {
                name: String::from_utf8_lossy(name).into_owned(),
                deflated: method == 8,
                crc: u32_at(zip, at + 16)?,
                size: u32_at(zip, at + 20)? as usize,
                at: u32_at(zip, at + 42)? as usize,
            };
            let next = at + 46 + name_len + u16_at(zip, at + 30)? as usize + u16_at(zip, at + 32)? as usize;
            Some((entry, flags & 1 == 0 && matches!(method, 0 | 8), next))
        }();
        let Some((entry, usable, next)) = entry else { break };
        if usable {
            list.push(entry);
        }
        at = next;
    }
    Ok(list)
}

impl Entry {
    /// The file, unless it is damaged or larger than `max`.
    fn read(&self, zip: &[u8], max: u64) -> Option<Vec<u8>> {
        if u32_at(zip, self.at)? != LOCAL {
            return None;
        }
        let from = self.at + 30 + u16_at(zip, self.at + 26)? as usize + u16_at(zip, self.at + 28)? as usize;
        let packed = zip.get(from..from.checked_add(self.size)?)?;
        let mut bytes = Vec::new();
        if self.deflated {
            // stops in time, whatever the file says about its size
            flate2::read::DeflateDecoder::new(packed).take(max + 1).read_to_end(&mut bytes).ok()?;
        } else if packed.len() as u64 <= max {
            bytes.extend_from_slice(packed);
        }
        let mut crc = flate2::Crc::new();
        crc.update(&bytes);
        (bytes.len() as u64 <= max && crc.sum() == self.crc).then_some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIF: &[u8] = b"GIF89a and the rest";

    #[test]
    fn a_pack_reads_back_what_was_written() {
        let mut out = Vec::new();
        let mut zip = Zip::new(&mut out);
        zip.add("01 Nyan Cat.gif", GIF).unwrap();
        zip.add("Mèo.png", &[7; 4000]).unwrap();
        zip.finish().unwrap();
        let list = entries(&out).unwrap();
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["01 Nyan Cat.gif", "Mèo.png"]);
        assert_eq!(list[0].read(&out, 1000).as_deref(), Some(GIF));
        assert_eq!(list[1].read(&out, 4000).unwrap(), [7; 4000]);
        assert!(list[1].read(&out, 3999).is_none(), "over the limit");
        // damaged and cut files are errors, not crashes
        let mut bad = out.clone();
        bad[50] ^= 1;
        assert!(entries(&bad).unwrap()[0].read(&bad, 1000).is_none());
        for cut in 0..out.len() {
            if let Ok(list) = entries(&out[..cut]) {
                assert!(list.iter().all(|e| e.read(&out[..cut], 1000).is_none()));
            }
            // and with the end record pointing anywhere
            let mut moved = out.clone();
            let end = moved.len() - 6;
            moved[end..end + 4].copy_from_slice(&(cut as u32).to_le_bytes());
            let _ = entries(&moved).map(|l| l.iter().map(|e| e.read(&moved, 1000)).count());
        }
    }

    /// As Windows' own "Compress to ZIP file" and other programs write them.
    #[test]
    fn a_deflated_file_is_read_and_a_bomb_is_not() {
        let deflate = |bytes: &[u8]| {
            let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(bytes).unwrap();
            e.finish().unwrap()
        };
        let check = |bytes: &[u8], max: u64| {
            let packed = deflate(bytes);
            let mut zip = Vec::new();
            zip.extend(LOCAL.to_le_bytes());
            zip.extend([0; 26]);
            zip.extend(&packed);
            let mut crc = flate2::Crc::new();
            crc.update(bytes);
            Entry { name: String::new(), deflated: true, crc: crc.sum(), size: packed.len(), at: 0 }.read(&zip, max)
        };
        assert_eq!(check(GIF, 1000).as_deref(), Some(GIF));
        assert!(check(&vec![0; 5 << 20], 1 << 20).is_none());
    }

    #[test]
    #[ignore = "reads the .zip named in STREAMTUBE_TEST_PACK"]
    fn a_pack_of_another_program_is_read() {
        let zip = std::fs::read(std::env::var("STREAMTUBE_TEST_PACK").unwrap()).unwrap();
        let list = entries(&zip).unwrap();
        let pictures = list.iter().filter(|e| e.read(&zip, bar_style::CUSTOM_LIMIT).is_some_and(|b| kind(&b).is_some())).count();
        println!("{} files, {pictures} pictures, {} deflated", list.len(), list.iter().filter(|e| e.deflated).count());
        assert_eq!(pictures, list.len());
    }

    #[test]
    fn names_in_a_pack_stay_in_the_folder() {
        let name = |n: &str| file_name(n);
        assert_eq!(name("memes/02 Pop Cat.gif").as_deref(), Some("02 Pop Cat.gif"));
        assert_eq!(name("..\\..\\evil.gif").as_deref(), Some("evil.gif"));
        assert_eq!(name("C:x.gif").as_deref(), Some("Cx.gif"));
        assert_eq!(name("a.gif:stream.gif").as_deref(), Some("a.gifstream.gif"));
        assert_eq!(name("con.gif").as_deref(), Some("_con.gif"));
        assert_eq!(name("LPT1.x.gif").as_deref(), Some("_LPT1.x.gif"));
        assert_eq!(name("Mèo béo.png").as_deref(), Some("Mèo béo.png"));
        for none in ["..", "memes/", ".gif", "__MACOSX/a.gif", "x/._a.gif", "noext"] {
            assert_eq!(name(none), None, "{none}");
        }
    }

    #[test]
    fn pictures_are_added_once_and_only_pictures() {
        let dir = std::env::temp_dir().join(format!("streamtube-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut names, mut done) = (Vec::new(), Imported::default());
        for (name, bytes) in [("01 Nyan Cat.gif", GIF), ("05 Nyan Cat.webp", GIF), ("run.exe", GIF), ("fake.gif", b"MZ not a picture")] {
            add_picture(&dir, name, bytes, &mut names, &mut done).unwrap();
        }
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name()).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(files, ["01 Nyan Cat.gif"]);
        assert_eq!(done, Imported { added: 1, had: 1, look: false });
    }

    #[test]
    fn a_pack_sets_only_the_bar() {
        let mut s = store::Settings { volume: 40., ..Default::default() };
        let map = |v: serde_json::Value| v.as_object().unwrap().clone();
        assert!(take_look(&mut s, map(serde_json::json!({ "progress_style": "neon", "progress_thickness": 150, "volume": 100.0, "progress_unknown": 1 })), false));
        assert_eq!((s.progress_style.as_str(), s.progress_thickness, s.volume), ("neon", 150, 40.));
        // wrong types change nothing, and their own picture isn't this one
        assert!(!take_look(&mut s, map(serde_json::json!({ "progress_thickness": "wide" })), false));
        assert!(!take_look(&mut s, map(serde_json::json!({ "progress_style": "custom" })), false));
        assert_eq!((s.progress_style.as_str(), s.progress_thickness), ("neon", 150));
        assert!(take_look(&mut s, map(serde_json::json!({ "progress_style": "custom" })), true));
    }
}
