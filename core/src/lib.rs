//! Download engine for TVideo Downloader.
//!
//! No shell, cookies, credentials or DRM bypass. External tools (yt-dlp, FFmpeg,
//! FFprobe, Deno) are fetched from their official GitHub releases and verified
//! against the SHA-256 digest GitHub publishes for each asset.

pub mod engine;
pub mod paths;
pub mod platform;
pub mod runner;
pub mod settings;
pub mod tools;
