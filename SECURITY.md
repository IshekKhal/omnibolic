# Security Policy

## Reporting a Vulnerability

If you find a security issue in Omnibolic, please open a private report through **GitHub Security Advisories** on this repository (`Security` -> `Report a vulnerability`) rather than posting details in a public issue.

Include:
- Your OS and Omnibolic version
- Steps to reproduce
- What data or behavior is affected

## Scope & Design Notes

- **Cookies stay local.** Browser cookies are read only from your local machine, written only to temporary files when passed to `yt-dlp` or `gallery-dl`, and never sent to any Omnibolic server (there is no server).
- **No browser injection.** On Windows, Omnibolic never injects DLLs or shellcode into `chrome.exe` or `msedge.exe` to bypass Chrome 127+ App-Bound Encryption (`v20`). Users can import a Netscape `cookies.txt` file or read sessions from Firefox instead.
- **Engine verification.** On Windows, the built-in engine manager checks SHA-256 checksums before moving downloaded `yt-dlp.exe`, `deno.exe`, `ffmpeg.exe`, `ffprobe.exe`, or `gallery-dl.exe` binaries into `%LOCALAPPDATA%\Omnibolic\bin\`.
- **Unsigned binaries.** Current releases are unsigned (no Apple Developer ID or Windows code-signing certificate yet). Always verify downloaded installers against the `SHA256SUMS` file attached to each GitHub Release.
