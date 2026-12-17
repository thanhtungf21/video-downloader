# Development notes (2.0, Rust + Tauri)

- `core/src/engine.rs`: URL validation, yt-dlp/ffmpeg command lines, progress parsing, ffprobe height. Arguments are
  lists, never a shell string. Keep `--ignore-config`; never add cookie or credential options.
- `core/src/platform.rs`: the only place with `#[cfg(windows)]` / `#[cfg(unix)]` process code: `.exe` names,
  `CREATE_NO_WINDOW`, process groups, stopping a process tree.
- `core/src/runner.rs`: one job = yt-dlp, then optional ffmpeg resize. `Control` is shared with the UI thread for
  cancellation. Never delete the source file.
- `core/src/tools.rs`: official upstream release assets, SHA-256 from the GitHub API, selective extraction, replace
  binaries only after all downloads verified. Asset names per platform live in one table.
- `core/src/paths.rs`, `settings.rs`: per-user locations (Linux keeps the 1.x XDG layout), `settings.json`.
- `src-tauri/src/main.rs`: queue state behind one mutex, worker thread, Tauri commands and events, close handling.
  Validate everything here; treat data from the WebView as untrusted.
- `ui/`: plain HTML/CSS/JS using `window.__TAURI__` (no bundler). Never build DOM from data with `innerHTML`.
  CSP in `tauri.conf.json` allows only local scripts and styles.

Events from Rust to the UI: `job` (JobView), `progress` ({id, percent, detail}), `log` (string), `status` (string),
`busy` ({active, updating}), `tools` (missing tool names).

Roadmap: persistent history/queue, metadata preview, aggregate progress for separate streams, single-instance,
browser extension that sends URLs to the app via Native Messaging (docs/PORTING.md §8), code signing.

Before a release: run the checklist in docs/PORTING.md §5 on Windows 11 and Linux Mint 22 with a fresh user account.
Choose and add a LICENSE.
