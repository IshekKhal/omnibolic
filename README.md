<p align="center">
  <img src="assets/readme/omnibolic-logo.svg" width="112" alt="Omnibolic logo">
</p>

<h1 align="center">Omnibolic</h1>

<p align="center">
  Free, open-source desktop media downloader for Windows, macOS, and Linux.<br>
  Paste a link, keep your own browser sessions, skip the command line.
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#what-it-does">Features</a> ·
  <a href="#how-browser-cookies-work">Cookie Matrix</a> ·
  <a href="#unsigned-app-warnings">Unsigned Warning</a> ·
  <a href="#build-it-yourself">Build from Source</a> ·
  <a href="#faq">FAQ</a>
</p>

<p align="center">
  <a href="https://github.com/IshekKhal/omnibolic/releases"><img src="https://img.shields.io/github/v/release/IshekKhal/omnibolic?label=release&color=0ea5e9" alt="Latest release"></a>
  <a href="https://github.com/IshekKhal/omnibolic/releases"><img src="https://img.shields.io/github/downloads/IshekKhal/omnibolic/total?color=0ea5e9" alt="Downloads"></a>
  <a href="#install"><img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-1e293b" alt="Windows, macOS, and Linux"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-2563eb" alt="License GPL 3.0 or later"></a>
</p>

<p align="center">
  <img src="assets/readme/home.png" width="840" alt="Omnibolic desktop interface showing YouTube, Instagram, X/Twitter, Reddit, and TikTok download bar with live engine status">
</p>

Omnibolic wraps `yt-dlp`, `gallery-dl`, `ffmpeg`, and `deno` inside a native Tauri 2 + Rust desktop app. No account, no subscription, no telemetry, and no terminal flags to memorize. On Windows it downloads and SHA-256 checks its own engine binaries on first launch, so you do not need Python or `ffmpeg` installed beforehand.

## What it does

### Supported platforms

- **YouTube** — videos, shorts, playlists, and audio-only downloads. Uses `deno` (`>= 2.3.0`) so modern YouTube JS challenges work out of the box.
- **Instagram** — reels, posts, carousels, stories, and highlights. Includes support paired with upstream [`yt-dlp` PR #18091](https://github.com/yt-dlp/yt-dlp/pull/18091) for story and highlight extraction from embedded reels data.
- **X / Twitter** — videos, single photos, and multi-image carousels with clean title handling.
- **Reddit** — videos, single-image posts, and multi-image galleries, with automatic `gallery-dl` fallback.
- **TikTok** — videos with session cookie routing when needed.

### Downloader & desktop features

- **Real-time queue and progress.** Concurrent downloads (configurable 1–10) with live percentage, speed, and ETA parsed straight from `yt-dlp` and `gallery-dl`, plus pooled `reqwest` streaming for direct image galleries.
- **Format presets & hardware encoding.** Best quality, 1080p, 720p, compatibility MP4 (`H.264`/`AAC` planning when containers need it), and audio-only extraction. Probes hardware encoders (`h264_nvenc`, `h264_qsv`, `h264_amf` on Windows; `VideoToolbox` on macOS) before falling back to `libx264`.
- **Clean output folders.** Passes `--no-write-thumbnail --no-embed-thumbnail` by default so your download folder stays free of stray `.jpg` files unless you opt in.
- **Quick-download tray popover.** Click the menu bar or system tray icon to paste a link, pick Photo/Video/Audio, and queue a download without bringing up the main window.
- **Idle WebView memory unload.** When closed to the tray, Omnibolic tears down hidden UI WebViews after your configured timeout (`webview_idle_timeout_minutes`) so the background process drops down to ~30 MB until you click the tray icon again.
- **Native desktop polish.** System toast notifications on completion, reveal in Explorer / Finder, portable mode on Windows (`portable.txt` next to `omnibolic.exe` keeps config, history, and `bin\` in `.\data\`).

## How browser cookies work

The **Cookie Matrix** scans installed browsers (Chrome, Brave, Edge, Arc, Vivaldi, Opera, Opera GX, Chromium, and Firefox), reads friendly profile names from `Local State` / `profiles.ini`, and lets you assign a different browser profile per site. All decryption runs in-process in Rust with zero Python extraction scripts.

| Platform | Firefox | Chromium browsers (`Chrome`, `Brave`, `Edge`, etc.) |
| :--- | :--- | :--- |
| **macOS** | Supported (`cookies.sqlite`) | Supported via macOS Keychain (`Safe Storage`) + PBKDF2/AES-128-CBC |
| **Windows** | Supported (`cookies.sqlite`) | `v10`/`v11` decrypted via DPAPI + AES-256-GCM. Chrome 127+ `v20` App-Bound cookies are flagged `v20 Locked` — use Firefox or import a Netscape `cookies.txt` file per site |
| **Linux** | Supported (`cookies.sqlite`) | Basic `peanuts` key decryption; use Firefox or import `cookies.txt` if your browser uses a desktop keyring |

**Why Chrome shows `v20 Locked` on Windows:** Chrome 127+ locks cookies using App-Bound Encryption tied to Chrome's elevation service. External programs cannot decrypt `v20` cookies without injecting code into `chrome.exe`, which triggers Windows Defender and SmartScreen. Omnibolic refuses to do that. Instead, it ignores expired cookies and anonymous trackers, warns you if a running Chrome window is holding an exclusive file lock (`os error 32`), and gives you a one-click `cookies.txt` import button per platform.

### How to export `cookies.txt` on Windows

1. **Easiest option:** Sign in on **Firefox**, then click **Rescan Browsers** in Cookie Matrix. Omnibolic reads Firefox cookies directly.
2. **From Chrome, Edge, or Brave:** Install **Get cookies.txt LOCALLY** from the Chrome Web Store or Edge Add-ons, open the site while signed in, export that site's cookies in **Netscape** `.txt` format (keep it private), and click the blue upload icon next to that platform in Cookie Matrix.

## Isolated engine manager (Windows)

On Windows, Omnibolic ignores broken or outdated tools sitting on your system `PATH`. On first run (or from **Settings -> Subsystems**), it downloads official releases into `%LOCALAPPDATA%\Omnibolic\bin\`, verifies SHA-256 checksums in `.staging\`, and swaps them in atomically with `.bak` rollback:

- `yt-dlp.exe`
- `deno.exe` (`>= 2.3.0`)
- `ffmpeg.exe` and `ffprobe.exe`
- `gallery-dl.exe`

No console or PowerShell windows flash while downloading or extracting. If you place an empty `portable.txt` next to `omnibolic.exe`, everything (binaries, settings, history, cache) stays inside `.\data\`.

On **macOS** and **Linux**, Omnibolic uses `yt-dlp`, `ffmpeg`, `deno`, and `gallery-dl` installed on your system `PATH`.

## Install

Grab the latest file from the [Releases page](https://github.com/IshekKhal/omnibolic/releases).

### Windows (recommended: `.exe` installer)

Download **`Omnibolic_1.0.0_x64-setup.exe`** and run it.

- Installs cleanly per-user into `%LOCALAPPDATA%\Omnibolic\` (no admin prompt required).
- Includes WebView2 detection and clean in-place upgrades.
- Why `.exe` (NSIS) instead of `.msi`? It is smaller (~3.3 MB), needs no administrator elevation, handles upgrades reliably for single-user desktop apps, and requires zero WiX setup.

### Linux

Download either artifact from the [Releases page](https://github.com/IshekKhal/omnibolic/releases):

- **Debian / Ubuntu (`.deb`):** `sudo apt install ./Omnibolic_*.deb`
- **Universal (`.AppImage`):** `chmod +x Omnibolic_*.AppImage && ./Omnibolic_*.AppImage`

Install runtime media tools with your package manager so downloads work immediately:

```sh
sudo apt install ffmpeg yt-dlp
# Recommended: install deno (>= 2.3.0) and gallery-dl for YouTube JS challenges and galleries
```

### macOS (Apple Silicon)

Install with the personal Homebrew tap (recommended):

```sh
brew tap ishekkhal/tap
brew trust ishekkhal/tap
brew install --cask ishekkhal/tap/omnibolic
xattr -cr /Applications/Omnibolic.app
```

Or download **`Omnibolic_1.0.0_aarch64.dmg`** directly from the [Releases page](https://github.com/IshekKhal/omnibolic/releases), drag `Omnibolic.app` into **Applications**, and clear the Gatekeeper quarantine flag (or click **Open Anyway** in **System Settings -> Privacy & Security**).

Recommended tools on macOS:

```sh
brew install yt-dlp ffmpeg deno gallery-dl
```

## Unsigned app warnings

Omnibolic is built and shared for free with **no paid Apple Developer ID certificate and no Windows code-signing certificate yet**. Because of that, your OS will warn you the first time you run it:

- **Windows SmartScreen:** Click **More info**, then **Run anyway**.
- **macOS Gatekeeper:** Open **System Settings -> Privacy & Security** and click **Open Anyway**, or run:
  ```sh
  xattr -cr /Applications/Omnibolic.app
  ```

Every GitHub Release includes a `SHA256SUMS` file so you can verify the download before running it. If you prefer not to run unsigned binaries, the entire source is right here and builds with `pnpm tauri build`.

## Uninstall

- **Windows:** Open **Settings -> Apps -> Installed apps -> Omnibolic -> Uninstall**. Delete `%LOCALAPPDATA%\Omnibolic\` if you also want to remove the downloaded engine binaries and settings.
- **macOS:** Move `Omnibolic.app` from `/Applications` to the Trash.
- **Linux (`.deb`):** `sudo apt remove omnibolic`.

## Privacy

Omnibolic is local-first. There are no Omnibolic accounts, servers, analytics, or crash trackers. Network requests happen only for URLs you paste, optional preview metadata (`api.fxtwitter.com` / `api.vxtwitter.com` for X posts), and downloading engine binaries on Windows from official upstream GitHub/Codeberg releases. Your browser cookies stay on your machine.

## Build it yourself

### Prerequisites

- Node.js 20+ and `pnpm` 9+
- Rust 1.85+ (edition 2024)
- **Windows:** Microsoft Edge WebView2 Runtime (preinstalled on Windows 11 and most Windows 10 systems) and MSVC build tools
- **macOS:** Xcode Command Line Tools
- **Linux (Ubuntu/Debian):**
  ```sh
  sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev libgtk-3-dev libxdo-dev build-essential
  ```

### Run in development

```sh
git clone https://github.com/IshekKhal/omnibolic.git
cd omnibolic
pnpm install
pnpm tauri dev
```

### Build release bundles

```sh
# Windows (NSIS .exe)
pnpm tauri build --config src-tauri/tauri.windows.conf.json

# Linux (.AppImage and .deb)
pnpm tauri build --config src-tauri/tauri.linux.conf.json

# macOS (.app and .dmg)
pnpm tauri build
```

Run the test suite with:

```sh
pnpm build
cargo test --lib --manifest-path src-tauri/Cargo.toml
```

## FAQ

**Is Omnibolic free?**
Yes. It is free and licensed under GPL-3.0-or-later, with no paid tier or ads.

**Do I need Python, `yt-dlp`, or `ffmpeg` installed first?**
Not on Windows. Omnibolic downloads standalone `yt-dlp.exe`, `deno.exe`, `ffmpeg.exe`, `ffprobe.exe`, and `gallery-dl.exe` into `%LOCALAPPDATA%\Omnibolic\bin\` on first launch. On macOS and Linux, install them via Homebrew or your system package manager.

**Why does Chrome show `v20 Locked` on Windows?**
Chrome 127+ uses App-Bound Encryption (`v20`), which blocks external apps from reading session cookies without injecting into the browser process. Omnibolic does not inject into browsers. Sign in on Firefox (unencrypted SQLite) or click the upload icon in the Cookie Matrix row to import a Netscape `cookies.txt` file.

**Why does a download open cleanly without leaving extra `.jpg` files?**
Thumbnails are disabled by default (`--no-write-thumbnail --no-embed-thumbnail`). Turn them back on in **Settings -> Metadata & Subtitles** if you want them.

**Where is my data stored?**
Downloads go to your configured save folder (default `Downloads\Omnibolic` on Windows). On Windows, settings, history, imported cookies, and engine binaries live in `%LOCALAPPDATA%\Omnibolic\` (or `.\data\` in portable mode).

**Can I run Omnibolic as a portable app on Windows?**
Yes. Place an empty file named `portable.txt` next to `omnibolic.exe`.

## Documentation

- [Contributing](CONTRIBUTING.md) — repo layout, dev setup, and PR checks
- [Security](SECURITY.md) — vulnerability reporting and cookie/binary safety notes
- [License](LICENSE) — GPL-3.0-or-later

## Acknowledgements & License

Omnibolic builds on [`yt-dlp`](https://github.com/yt-dlp/yt-dlp), [`gallery-dl`](https://github.com/mikf/gallery-dl), [`FFmpeg`](https://ffmpeg.org/), [`Deno`](https://deno.com/), [`Tauri`](https://tauri.app/), and [`React`](https://react.dev/). Instagram story/highlight extraction support is paired with upstream [`yt-dlp` PR #18091](https://github.com/yt-dlp/yt-dlp/pull/18091).

Source code is licensed under [GPL-3.0-or-later](LICENSE), copyright 2026 Abhishek Khanra.
