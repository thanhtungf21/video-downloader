# Third-party components

This source repository itself does not redistribute the following binaries. The app fetches upstream release assets on first use or when the user chooses "Cập nhật công cụ"; release names/digests are recorded in bin/upstream.json (Windows: %LOCALAPPDATA%\TVideo Downloader\bin; Linux: ~/.local/share/tvideo-downloader/bin).

- yt-dlp: https://github.com/yt-dlp/yt-dlp — refer to upstream LICENSE and bundled dependency notices (standalone binaries can contain components with different licenses).
- FFmpeg / FFprobe: https://github.com/FFmpeg-Builds/FFmpeg-Builds — the selected static GPL build contains GPL components; source and build information: https://github.com/FFmpeg-Builds/FFmpeg-Builds and https://ffmpeg.org/legal.html.
- Deno: https://github.com/denoland/deno — refer to LICENSE and third-party notices.
- Tauri 2 and Rust crates (MIT/Apache-2.0 and compatible licenses) are compiled into the app; `cargo about` or `cargo license` can list them for release notices.
- The system WebView is used at runtime (WebView2 on Windows, WebKitGTK on Linux) and is not redistributed, except that the Windows installer may download the official WebView2 bootstrapper.
- The legacy Python/GTK version (legacy/python-gtk) uses GTK3 / PyGObject / Python from the operating system.

Before redistributing third-party binaries, collect applicable copyright notices, licenses and corresponding source/build materials as required by each license. Do not treat a source link alone as satisfying all license obligations.

No license has been selected for the author's own code; choose one before public distribution if desired. GitHub repository visibility does not itself grant an open-source license.
