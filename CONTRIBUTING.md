# Contributing

Thanks for taking a look at Omnibolic. Bug reports, platform fixes, and PRs are welcome.

## Project Layout

- `src/` — React 19 + TypeScript + Tailwind frontend (views in `src/components/`).
- `src-tauri/src/` — Rust / Tauri 2 backend:
  - `app_paths.rs` — standard and portable data paths.
  - `engine_manager.rs` — Windows self-bootstrapping downloader with SHA-256 checks.
  - `browser_detector.rs` — browser and profile discovery across macOS, Windows, and Linux.
  - `cookie_engine.rs` — Firefox SQLite reading, macOS Keychain + Windows DPAPI/AES-GCM decryption, `v20` detection, and Netscape `cookies.txt` import.
  - `downloader.rs` — `yt-dlp` / `ffmpeg` process runner, progress parsing, and concurrency queue.
  - `gallery.rs` — native gallery extraction and `gallery-dl` fallback.
  - `twitter.rs` — X / Twitter preview and media resolution.
  - `settings.rs`, `models.rs`, `lib.rs`, `main.rs` — config persistence, IPC commands, tray popover, and idle WebView unload.

## Local Setup

Prerequisites:
- Node.js 20+ and `pnpm` 9+
- Rust 1.85+ (edition 2024)
- Platform prerequisites for Tauri 2 (Xcode Command Line Tools on macOS, WebView2 on Windows, `libwebkit2gtk-4.1-dev` and `libappindicator3-dev` on Ubuntu/Debian)

```sh
pnpm install
pnpm tauri dev
```

## Checks Before Opening a PR

```sh
pnpm build
cargo test --lib --manifest-path src-tauri/Cargo.toml
```

Keep platform-specific changes behind `#[cfg(target_os = "...")]` so macOS, Windows, and Linux builds do not break each other.

Do not submit PRs that inject code or DLLs into running browsers to bypass Chrome App-Bound Encryption (`v20`). Omnibolic uses `cookies.txt` import or Firefox for those profiles instead.
