<p align="center">
  <img src="assets/logo.png" alt="Stream Tube Mod" width="120">
</p>

<h1 align="center">Stream Tube Mod</h1>

<p align="center">
  A lightweight community mod/fork of <a href="https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop"><strong>Stream Tube</strong></a> by <a href="https://github.com/Avaneesh-Inamdar">Avaneesh Inamdar</a>.<br>
  Native Rust + GPUI + libmpv YouTube client for Windows and Linux — no browser, no ads, no tracking, zero extra Rust dependencies added.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux-0078D6" alt="Windows and Linux">
  <a href="https://github.com/Kuan2vn/Stream-Tube-Mod/releases"><img src="https://img.shields.io/github/v/release/Kuan2vn/Stream-Tube-Mod?include_prereleases&sort=semver&label=release" alt="Latest release"></a>
  <a href="https://github.com/Kuan2vn/Stream-Tube-Mod/releases"><img src="https://img.shields.io/github/downloads/Kuan2vn/Stream-Tube-Mod/total?label=downloads&color=FF0033&cacheSeconds=3600" alt="Total downloads"></a>
  <img src="https://img.shields.io/badge/upstream-Stream%20Tube%20v1.2.0-222222" alt="Based on Stream Tube v1.2.0">
  <img src="https://img.shields.io/badge/built%20with-Rust-B7410E" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license">
</p>

> **Huge thanks to [Avaneesh Inamdar](https://github.com/Avaneesh-Inamdar) and all [Stream Tube contributors](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/graphs/contributors)** for creating and open-sourcing [Stream Tube](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop) under the MIT License!
> This fork builds directly on top of upstream Stream Tube while preserving its fast, minimal, native philosophy (0 extra crates added). Upstream `main` is kept clean so future upstream releases can be merged cleanly.

<p align="center">
  <img src="docs/screenshots/watch.png" alt="Watching a video, with the tabs in the title row" width="900">
</p>

## What's New in Stream Tube Mod

Everything from upstream [Stream Tube v1.2.0](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/releases/tag/v1.2.0) is included, together with the changes merged upstream right after it (caption auto-translate, mini player while scrolling the comments, taskbar progress, screenshot to clipboard, Picture and speed buttons, *Read further ahead*, hardware decoding modes, richer Windows media controls, *Start with Windows*, history by day), plus these additions:

### 0. New in 1.2.0-mod.1 to mod.3
- **Coming back to a video tab is instant**: with *Independent tab playback*, a tab you leave keeps its last picture and goes on playing without being drawn, so returning shows the moving picture right away instead of reloading. A tab left for more than 10 minutes stops decoding the picture to save work; its video segments are fetched before it is shown again, so the sound does not drop out.
- **Tabs on top, like a browser**: tabs live in the title row next to the window buttons; drag to reorder, middle-click to close, right-click for *Pin / Duplicate / Reopen closed / Close others*, `Ctrl+Shift+T` to reopen a closed tab. A tab whose video plays in the background shows it, and its icon pauses it.
- **Tabs where and how you like them** (*Settings → Appearance → Tab bar*): in a row on top, in the toolbar (one row for everything), or as a column on the left. The column can stay, shrink to icons or hide completely; a toolbar button opens it, and so does resting the pointer on the window's left edge unless you turn that off. Six styles: Chrome, pills, underline, blocks, full width, icons.
- **A calmer, slimmer toolbar**, with sliders for its height and for the space above the video; no logo, navigation on the left, a centred search field (`/` to focus it), downloads, settings and account on the right.
- **Your tabs come back** the next time you start the app (*Settings → General → Reopen last session's tabs*; Incognito tabs are never saved). Videos in them load only when you open the tab.
- **Sleep timer** in the player's settings menu: 15 minutes to 2 hours, or at the end of the video, with the sound fading out.
- **Its own logo**: a red screen whose play button a stream runs through, in your accent colour, with separately drawn small sizes for the taskbar and notification area (`tools/accent_icons.py` makes every icon file).
- **Clicking anywhere in a long video plays sooner**: a segment is handed to the player while it still downloads, one at a time instead of two at once, and resting the pointer on the progress bar fetches the start of that place ahead (at most 384 KB per track).
- **A slimmer sidebar you can drag** wider, narrower or down to icons; double-click its edge for the normal width.
- **"+5 / −5" over the progress bar** when you seek with the keyboard, adding up as you press again (*Settings → Player → Seconds over the bar when seeking* turns it off).
- **A smaller player at a click**: the button left of theater mode makes the video take less of the page and gives Up next a wider column with larger pictures and longer titles, about as youtube.com lays it out.
- **Progress bar styles** (*Settings → Player*): classic, five glowing ones (a light trail, flowing colours, neon, a wave and fire, in eleven colour mixes or three colours of your own, with sliders for brightness and length; the light is added to the picture, not painted over it), rainbow, rocket, rubber duck, a dachshund that grows as the video plays, your own picture or GIF, or any GIF, WebP or PNG in the `memes` folder of the data directory (*Open the memes folder*; `01 Nyan Cat.gif` shows as "Nyan Cat", with its rainbow). No memes come with the app, as they belong to their makers. Each meme turns the bar into a scene of its own (Sonic runs over Green Hill towards rings, Bongo Cat plays a piano, Among Us fills the task bar, Crying Cat floods it); other pictures give the bar a light trail in their main colour. Thickness, figure size, colours and effects have their own settings with a preview. The mini player and the picture-in-picture window use the same bar with a smaller figure; in picture-in-picture it lies on the window's lower edge and leaves only a thin line when the controls hide. The figures move with the video's clock, so they need no redraws of their own.
- **Progress bars in one file**: *Export…* below the styles puts all your pictures and the bar's settings in a plain `.zip`; *Import…* takes such a file, any `.zip` of pictures, or single GIFs, and they show at once. An import never replaces a picture you have.
- **The bar answers the pointer**: a click or a seek sends light both ways along it, a soft spot follows the pointer, dragging draws the light in until you let go, and a new video starts with one sweep. One switch turns it all off, and nothing is redrawn while none of it moves.
- **"You're incognito" can be hidden**: once hidden it stays away until you start a new Incognito session; the tab and the account button still show the Incognito icon.
- **Theater mode keeps the live chat or the playlist beside the video**, down to the bottom of the window (the playlist can go back below the video with the button in its header).
- **The live chat and the playlist the way you like them**: the "⋮" in their header sets the width (small, default, large, or drag the edge), the size of text and pictures (type any percent from 60 to 200, or `Ctrl` + wheel over the panel), and whether the panel stands beside the video or floats over it; the playlist can also go below.
- **Zoom in on anything**: `Ctrl` + wheel or a pinch on the touchpad enlarges the picture when the pointer is over the video (up to 8 times), and the page anywhere else (title, comments, lists; up to 5 times, with sharp text). Scroll to move around; `Ctrl+0` or the "✕" beside the percent shows everything again.
- **Settings sorted by what you want to do**: small groups with headings, the section list stays in place while you scroll, and the search also understands Vietnamese typed without accents and the English names.
- **Light motion**: tabs grow in, menus and suggestions fade in, thumbnails appear softly, the player's controls, the sidebar and settings fade instead of popping. Nothing keeps animating while idle, and *Settings → Appearance → Animations* turns it all off.

### 1. Personalized Web "Up next", Playlists & YouTube Mixes + Web-Faithful Order
- Shows **Playlists and YouTube Mixes (`RD...`)** directly in the Home feed (both TV OAuth and connected Web session clients), instead of filtering Home down to single videos only.
- Uses your connected **Browser session** (or **TV OAuth** fallback when only TV sign-in is active) for Watch page **"Up next" recommendations** and continuations, matching youtube.com's personalized queue and filter chips (*All / From channel / Related*) without extra bloat.
- Adds a one-click **Mix** button right beside Share/Download/Save on the Watch page to launch any track's related `RD...` Mix queue immediately.
- Resolves dynamic `RD...` mixes via Innertube `next` so clicking a **Mix** on Home or Watch Related opens straight into the player with its generated queue ready (no empty `0 video` playlist screen).
- Preserves YouTube's natural Home feed ordering (no random chunk shuffling) and auto-loads enough items on the first screen.

### 2. Non-English Live Badges & Channel Video View Counts Fix
- Detects localized **Live** / **Trực tiếp** / **Upcoming** thumbnail badges reliably via Innertube `badgeStyle` (`THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE`, `THUMBNAIL_OVERLAY_BADGE_STYLE_UPCOMING`) and `LIVE` icon markers instead of matching `"live"` text only.
- Preserves view counts (e.g. Vietnamese `"9,1 N lượt xem"`) on Channel Videos/Live tabs by preventing single-row Channel lockups from stealing the view count as `channel_name`.

### 3. Per-Tab Profiles & Multi-Account Switcher with Upstream Incognito Mode
- **Per-tab profiles**: switching accounts, signing in/out, or toggling **Incognito mode** in one tab only affects that tab — other tabs keep their own account/Incognito state and their active video playback keeps running uninterrupted (both with and without *Independent tab playback*).
- **Latest-choice inheritance**: newly opened tabs automatically inherit the most recent profile change (whether an account switch or Incognito toggle), while existing tabs keep their own assigned profile and show a subtle tab badge when profiles differ.
- **A shorter right-click menu on the video**: looping, music mode, the link at this moment, a screenshot, and where to open it. The rest (A-B repeat, frame steps, other copies, stats, troubleshooting) is one click further, under *More options*, in groups; once an A-B mark is set, its rows come to the front.
- **Open one video differently**: a video's right-click menu opens it in a new Incognito tab, or signed in as another saved account. Only that tab, and what you open from it, uses that profile.
- **Privacy & cookie isolation**: background Incognito playback never leaks into local watch history or watchtime reporting when another normal tab is active, and saved TV accounts are isolated from conflicting browser cookie sessions.
- **Multiple saved accounts**: sign in to multiple Google/YouTube accounts and switch between them anytime from the top-right account menu or *Settings → General → YouTube accounts*, without logging out your previous account.
- **Full Incognito integration**: uses upstream's `crate::incognito` engine (top banner, clean local history/search/rating/speed isolation, resets on restart) seamlessly alongside saved accounts and upstream brand-account matching (`same_account`).

### 4. System Fonts (UI & Captions)
- Pick **any font installed on your computer** (including Vietnamese font families like **UVN**, **UTM**, Segoe UI, etc.) for both the **Interface font** and **Caption font**.
- Uses GPUI's native OS font discovery lazily with a fast searchable dropdown — no heavy upfront font scanning or memory bloat.

### 5. Crisp Native HiDPI Captions with Full Styling
- Subtitles are rendered **natively by GPUI / DirectWrite at full monitor DPI** (fed via libmpv's `sub-text` property with `sub-visibility=no`), eliminating the blurry / low-resolution scaling that happens when subtitles are burned into libmpv's software video buffer.
- Combines upstream's smooth **Font size** & **3-place alignment** (*Left / Center / Right*) sliders with full, **independent** caption styling in both *Settings → Captions* (live preview) and *Subtitles/CC → Options*:
  - Font family (presets or any installed OS font), size, alignment, color, opacity
  - **Bold** & **Italic** toggles
  - **Background box** toggle, color, and opacity
  - **8-way Outline** toggle, thickness, color, and opacity
  - **Drop shadow** toggle, offset, color, and opacity

### 6. Resizable Miniplayer (8 Edges/Corners) & Floating PiP Window
- **In-app Mini Player**: drag any of the **4 edges or 4 corners** cleanly (without blocking the top-left expand or top-right close buttons) while automatically locking to the **video's original aspect ratio** (e.g. 16:9, 4:3, 9:16 Shorts). Dragging the left/right half of a horizontal edge expands left/right, and dragging the top/bottom half of a vertical edge expands up/down.
- **Floating Always-on-Top PiP Window**: native OS border/corner resize (`WS_THICKFRAME` + `WM_SIZING` aspect-ratio lock + cursor half-edge directional expansion on Windows, defaulting upward/leftward from bottom-right), combined with upstream's position/display persistence, *Automatic picture-in-picture* on minimize, and aspect-fitted restoration across sessions.

### 7. Clickable Audio-Only Exit Pill & Extended Vietnamese UI (`Tiếng Việt`)
- When **Audio only** mode is enabled (including accidentally pressing hotkey `A`), the top-left `Audio only` badge in the main player is clickable with a close icon and tooltip to switch straight back to video.
- Uses upstream's built-in Vietnamese catalog (`src/i18n/locales/vi.json`) plus Vietnamese translations (`vi_custom_extra`) for every mod-specific setting and menu item, and for the newer upstream texts its catalog still leaves in English.

### 8. Instant Video Start, Snappy Seeking & Auto-Cleaning Caches
- **Near-instant cold playback & hover/click prewarm**: pre-warms TLS + INNERTUBE `visitor_data` in the background, triggers stream/opening segment prefetch on hover (200 ms) and mouse-down before click release, and pre-buffers the `init` + first media segment (`PREWARM` 4 MiB / 30 s TTL, `OPENING` 24 MiB / 30 s TTL) so local HLS `/p/` & `/h/` playback starts immediately without cold DASH wait.
- **$O(\log N)$ Binary-Search Seeking + `N+1` Lookahead**: parses HLS byte-range playlists into `IndexedPlaylist` with synchronous `prefetch_opening` / `prefetch_seek` / `prefetch_seek_preview`, lookahead segment prefetching, and persistent HTTP/1.1 keep-alive loopback pooling + `ureq` 90 s connection pool.
- **Zero-bloat auto-cleaning caches**: strict bounded RAM caps (`PREWARM` 4 MiB, `OPENING` 24 MiB, `PLAYLISTS` 12 MiB / 12 entries, `StreamTable` 60k LRU, `ProfileCacheKey` 64-entry stream cache) plus startup `cleanup_stale_caches()` sweeping temporary files so disk & memory usage never grows unbounded.

### 9. Side-by-Side Installation on Windows
- Installs as **Stream Tube Mod** (`%LOCALAPPDATA%\Programs\Stream Tube Mod`) with its own installer AppId, so you can install and run it alongside official **Stream Tube** without overwriting your original installation.

---

## Upstream Stream Tube Highlights

All core features from [Avaneesh-Inamdar/Stream-Tube-Desktop](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop) remain intact:
- **Zero ads**: direct stream playback, no pre-roll/mid-roll/promoted cards, built-in **SponsorBlock**, **DeArrow**, and **Return YouTube Dislike**.
- **Native GPU UI + libmpv**: GPUI rendering, hardware decoding, up to 4K / enhanced bitrate, AV1/VP9/H.264 preference, audio-only mode, volume normalization, equalizer, ultrawide aspect ratio auto-crop, video rotation, wheel volume, full-resolution toggle, PiP (`auto_pip` on minimize + saved bounds/display), theater mode, ambient glow, tabs (`independent_tab_playback`), Shorts player, side-by-side live chat, restored classic YouTube annotations, chapters, foldable comments on narrow windows, and Stats for nerds.
- **Navigation & UX**: 50–150% interface scaling (`Ctrl +/-/0`), smooth scrolling, middle-click autoscroll, hover *Hide* (`×`) with real *Not interested* feedback, optional Home feed hiding, download progress indicator, and support for 16 UI languages including Polish, Portuguese, and Vietnamese.
- **Downloads & Privacy**: built-in `yt-dlp` & FFmpeg installer, MP4/WebM/audio downloads with SponsorBlock chapters, `.txt` / `.srt` caption export, local SQLite storage (`%APPDATA%\StreamTube\streamtube.db` on Windows, `~/.local/share/StreamTube/streamtube.db` on Linux, or portable `Data/` folder beside executable when `portable.txt` is present), Takeout/NewPipe/FreeTube/OPML import & export, proxy & IPv4 support.

## Install

Download the latest release from the [Releases page](https://github.com/Kuan2vn/Stream-Tube-Mod/releases).

**Windows 10/11 (64-bit)**:
- **Installer**: run `StreamTubeMod-<version>-setup.exe` (per-user install, no admin prompt required; installs side-by-side in `%LOCALAPPDATA%\Programs\Stream Tube Mod` and supports one-click in-app updates via *Settings → About*).
- **Portable**: extract `StreamTubeMod-<version>-windows-x64.zip` and run `streamtube.exe` (keep `libmpv-2.dll` and `vulkan/` beside it; create an empty `portable.txt` next to it for portable data).

**Linux (x86_64)**:
- **AppImage** (all distros, bundles libmpv): `chmod +x StreamTubeMod-<version>-x86_64.AppImage && ./StreamTubeMod-<version>-x86_64.AppImage`
- **Debian / Ubuntu / Mint**: `sudo apt install ./streamtube_<version>_amd64.deb`
- **Fedora / openSUSE**: `sudo dnf install ./streamtube-<version>.x86_64.rpm`
- **Tarball**: unpack `StreamTubeMod-<version>-linux-x86_64.tar.gz` and run `./install.sh` (requires `libmpv2` / `libmpv1` / `mpv-libs`).

### Verifying a download

Every release asset is built publicly on GitHub Actions by [`.github/workflows/release.yml`](.github/workflows/release.yml) with `SHA256SUMS.txt` and signed Sigstore build provenance attestations:

```sh
gh attestation verify StreamTubeMod-1.2.0-mod.3-setup.exe --repo Kuan2vn/Stream-Tube-Mod
```

## Building from Source

Requirements:
- **Rust 1.85+** (edition 2024) via [rustup.rs](https://rustup.rs)
- **libmpv**: grab `libmpv-2.dll` from [shinchiro's mpv builds](https://github.com/shinchiro/mpv-winbuild-cmake/releases) and place it in `third_party/mpv/` (or beside `streamtube.exe`).

```powershell
git clone https://github.com/Kuan2vn/Stream-Tube-Mod.git
cd Stream-Tube-Mod
cargo build --release --locked
```

The binary is built at `target\release\streamtube.exe`. To build the Windows installer with [Inno Setup 6](https://jrsoftware.org/isinfo.php):

```powershell
ISCC.exe /DAppVersion=1.2.0-mod.3 installer\streamtube.iss
```

### Keeping Up with Upstream

Branch `main` mirrors `Avaneesh-Inamdar/Stream-Tube-Desktop` untouched, and all mod commits live on branch `custom`:

```sh
git remote add upstream https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop.git
git fetch upstream --tags
git checkout main && git merge --ff-only upstream/main
git checkout custom && git merge v1.2.0
```

## Credits & License

- **Original project**: [Stream Tube](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop) by **Avaneesh Inamdar** and its [contributors](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop/graphs/contributors). Thank you for building such a clean, fast native YouTube client!
- **Upstream ecosystem**: [mpv](https://mpv.io), [yt-dlp](https://github.com/yt-dlp/yt-dlp), [SponsorBlock](https://sponsor.ajay.app), [DeArrow](https://dearrow.ajay.app), [Return YouTube Dislike](https://returnyoutubedislike.com), [GPUI](https://www.gpui.rs), [FFmpeg](https://ffmpeg.org), and [Archive Team](https://wiki.archiveteam.org/index.php/YouTube/Annotations).
- Independent project, not affiliated with or endorsed by YouTube or Google.
- Released under the [MIT License](LICENSE).
