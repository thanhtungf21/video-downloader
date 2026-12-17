# Local validation — 2026-12-17

Environment: Debian 13 x86_64, Python 3.12/3.13, GTK3 imports successfully. No graphical display available in the build environment.

- Unit tests: 5 passed; Python compile and shell syntax checks completed.
- Installer/uninstaller with mock tools in temporary HOME: passed.
- Upstream download and GitHub SHA-256 verification: passed for yt-dlp 2026.12.12, FFmpeg/FFprobe N-130073-g2a475454f8-20261216, Deno 2.9.9. All binaries launched successfully.
- Local synthetic MP4 HTTP download: passed; FFprobe checked original 1280x720 height, FFmpeg converted to 360p and FFprobe verified.
- Not tested: GUI on actual Mint desktop, real YouTube or other external video downloads, GitHub workflow execution, offline archive installation on Mint. No promise that every source is supported.
