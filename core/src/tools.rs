//! Fetch upstream release assets into the user-owned bin directory.
//!
//! Each download is checked against the SHA-256 digest published by GitHub's
//! release API before anything is extracted. Only the wanted executables are
//! extracted, and existing binaries are replaced only after every download has
//! been verified.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::platform::{self, exe_name, tool_path};

const USER_AGENT: &str = concat!("TVideo-Downloader/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    /// GitHub `owner/name`.
    pub repo: &'static str,
    /// Release asset file name.
    pub name: &'static str,
    /// Executables to take from the asset (without `.exe`).
    pub binaries: &'static [&'static str],
}

const LINUX_X64: &[Asset] = &[
    Asset { repo: "yt-dlp/yt-dlp", name: "yt-dlp_linux", binaries: &["yt-dlp"] },
    Asset {
        repo: "FFmpeg-Builds/FFmpeg-Builds",
        name: "ffmpeg-master-latest-linux64-gpl.tar.xz",
        binaries: &["ffmpeg", "ffprobe"],
    },
    Asset { repo: "denoland/deno", name: "deno-x86_64-unknown-linux-gnu.zip", binaries: &["deno"] },
];

const WINDOWS_X64: &[Asset] = &[
    Asset { repo: "yt-dlp/yt-dlp", name: "yt-dlp.exe", binaries: &["yt-dlp"] },
    Asset {
        repo: "FFmpeg-Builds/FFmpeg-Builds",
        name: "ffmpeg-master-latest-win64-gpl.zip",
        binaries: &["ffmpeg", "ffprobe"],
    },
    Asset { repo: "denoland/deno", name: "deno-x86_64-pc-windows-msvc.zip", binaries: &["deno"] },
];

/// Assets for an OS/architecture pair as named by `std::env::consts`.
pub fn assets_for(os: &str, arch: &str) -> Result<&'static [Asset], String> {
    match (os, arch) {
        ("linux", "x86_64") => Ok(LINUX_X64),
        ("windows", "x86_64") => Ok(WINDOWS_X64),
        _ => Err(format!("Chưa hỗ trợ nền tảng {os}/{arch}. Chỉ hỗ trợ Windows x64 và Linux x64.")),
    }
}

pub fn current_assets() -> Result<&'static [Asset], String> {
    assets_for(std::env::consts::OS, std::env::consts::ARCH)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_secs(30 * 60))
        .build()
        .map_err(|e| e.to_string())
}

/// `sha256:<64 hex>` → lowercase hex, or an error if GitHub gave no digest.
pub fn parse_digest(digest: Option<&str>, asset: &str) -> Result<String, String> {
    match digest.and_then(|d| d.strip_prefix("sha256:")) {
        Some(hex) if hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()) => Ok(hex.to_ascii_lowercase()),
        _ => Err(format!("Không có SHA-256 chính thức cho {asset}. Dừng cài đặt.")),
    }
}

/// Download one asset into `dir`, verifying its digest. Returns the file and
/// the metadata recorded in `upstream.json`.
fn fetch_asset(client: &reqwest::blocking::Client, asset: &Asset, dir: &Path, log: &dyn Fn(String)) -> Result<(PathBuf, serde_json::Value), String> {
    let api = format!("https://api.github.com/repos/{}/releases/latest", asset.repo);
    let release: Release = client
        .get(&api)
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| format!("Lỗi GitHub API ({}): {e}", asset.repo))?;
    let found = release
        .assets
        .iter()
        .find(|a| a.name == asset.name)
        .ok_or_else(|| format!("Không tìm thấy {} trong {}", asset.name, asset.repo))?;
    let expected = parse_digest(found.digest.as_deref(), asset.name)?;
    log(format!("Đang tải {} ({})...", asset.name, release.tag_name));

    let target = dir.join(asset.name);
    let mut response = client
        .get(&found.browser_download_url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Lỗi tải {}: {e}", asset.name))?;
    let mut out = File::create(&target).map_err(|e| e.to_string())?;
    let mut sha = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = response.read(&mut buf).map_err(|e| format!("Lỗi tải {}: {e}", asset.name))?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    out.sync_all().map_err(|e| e.to_string())?;
    if hex::encode(sha.finalize()) != expected {
        return Err(format!("Sai mã SHA-256: {}", asset.name));
    }
    let info = serde_json::json!({
        "repository": asset.repo,
        "release": release.tag_name,
        "asset": asset.name,
        "digest": format!("sha256:{expected}"),
    });
    Ok((target, info))
}

fn file_name_is(path: &Path, wanted: &str) -> bool {
    path.file_name().is_some_and(|n| n == wanted)
}

fn in_bin_dir(path: &Path) -> bool {
    path.components().any(|c| matches!(c, Component::Normal(n) if n == "bin"))
}

/// Copy the wanted executables out of `archive` into `dest`. Nothing else is
/// extracted and archive paths are never used as output paths.
pub fn extract_binaries(archive: &Path, binaries: &[&str], dest: &Path) -> Result<(), String> {
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let wanted: Vec<String> = binaries.iter().map(|b| exe_name(b)).collect();
    let mut found = vec![false; wanted.len()];

    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(File::open(archive).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            if entry.is_dir() {
                continue;
            }
            let entry_path = PathBuf::from(entry.name().replace('\\', "/"));
            if let Some(k) = wanted.iter().position(|w| file_name_is(&entry_path, w)) {
                if !found[k] {
                    copy_to(&mut entry, &dest.join(&wanted[k]))?;
                    found[k] = true;
                }
            }
        }
    } else if name.ends_with(".tar.xz") {
        let file = File::open(archive).map_err(|e| e.to_string())?;
        let mut tar = tar::Archive::new(xz2::read::XzDecoder::new(file));
        for entry in tar.entries().map_err(|e| e.to_string())? {
            let mut entry = entry.map_err(|e| e.to_string())?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let entry_path = entry.path().map_err(|e| e.to_string())?.into_owned();
            if !in_bin_dir(&entry_path) {
                continue;
            }
            if let Some(k) = wanted.iter().position(|w| file_name_is(&entry_path, w)) {
                if !found[k] {
                    copy_to(&mut entry, &dest.join(&wanted[k]))?;
                    found[k] = true;
                }
            }
        }
    } else {
        // A bare executable (yt-dlp release assets).
        std::fs::copy(archive, dest.join(&wanted[0])).map_err(|e| e.to_string())?;
        found[0] = true;
    }

    for (k, ok) in found.iter().enumerate() {
        if !ok {
            return Err(format!("Không thấy {} trong {name}", wanted[k]));
        }
        platform::make_executable(&dest.join(&wanted[k])).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_to(reader: &mut impl Read, target: &Path) -> Result<(), String> {
    let mut out = File::create(target).map_err(|e| e.to_string())?;
    io::copy(reader, &mut out).map_err(|e| e.to_string())?;
    Ok(())
}

/// Download (or update) every tool. With `only_missing`, tools that are
/// already present are kept. `log` receives progress lines in Vietnamese.
pub fn install_tools(bin: &Path, only_missing: bool, log: &dyn Fn(String)) -> Result<(), String> {
    let assets = current_assets()?;
    std::fs::create_dir_all(bin).map_err(|e| e.to_string())?;
    let metadata_file = bin.join("upstream.json");
    let mut metadata: BTreeMap<String, serde_json::Value> = std::fs::read_to_string(&metadata_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();

    let stage = tempfile::Builder::new().prefix(".tools-").tempdir_in(bin).map_err(|e| e.to_string())?;
    let client = client()?;
    for asset in assets {
        if only_missing && asset.binaries.iter().all(|b| platform::is_runnable(&tool_path(bin, b))) {
            continue;
        }
        let (archive, info) = fetch_asset(&client, asset, stage.path(), log)?;
        extract_binaries(&archive, asset.binaries, stage.path())?;
        let _ = std::fs::remove_file(&archive);
        metadata.insert(asset.repo.to_string(), info);
    }

    // Nothing is replaced until every download has been verified.
    for asset in assets {
        for b in asset.binaries {
            let staged = tool_path(stage.path(), b);
            if staged.exists() {
                std::fs::rename(&staged, tool_path(bin, b)).map_err(|e| format!("Không thay được {}: {e}", exe_name(b)))?;
            }
        }
    }
    let tmp = stage.path().join("upstream.json");
    let body = serde_json::to_string_pretty(&metadata).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &metadata_file).map_err(|e| e.to_string())?;
    log("Công cụ đã sẵn sàng.".into());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_per_platform() {
        let linux = assets_for("linux", "x86_64").unwrap();
        assert_eq!(linux[0].name, "yt-dlp_linux");
        let windows = assets_for("windows", "x86_64").unwrap();
        assert!(windows.iter().all(|a| !a.name.contains("linux")));
        assert_eq!(windows.iter().flat_map(|a| a.binaries.iter()).count(), 4);
        assert!(assets_for("macos", "aarch64").is_err());
        assert!(assets_for("linux", "aarch64").is_err());
    }

    #[test]
    fn digest_format() {
        let hex = "a".repeat(64);
        assert_eq!(parse_digest(Some(&format!("sha256:{}", hex.to_uppercase())), "x").unwrap(), hex);
        assert!(parse_digest(None, "x").is_err());
        assert!(parse_digest(Some("sha1:abc"), "x").is_err());
        assert!(parse_digest(Some(&format!("sha256:{}", "g".repeat(64))), "x").is_err());
    }

    #[test]
    fn tar_extraction_only_takes_bin_files() {
        let dir = tempfile::tempdir().unwrap();
        let arc = dir.path().join("test.tar.xz");
        {
            let enc = xz2::write::XzEncoder::new(File::create(&arc).unwrap(), 6);
            let mut builder = tar::Builder::new(enc);
            // Real archives hold ffmpeg.exe on Windows; mirror that so the test runs on both OSes.
            for (path, data) in [
                (format!("release/doc/{}", exe_name("ffmpeg")), b"doc".as_slice()),
                (format!("release/bin/{}", exe_name("ffmpeg")), b"sample".as_slice()),
                (format!("release/bin/{}", exe_name("ffprobe")), b"probe".as_slice()),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder.append_data(&mut header, path, data).unwrap();
            }
            builder.into_inner().unwrap().finish().unwrap();
        }
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        extract_binaries(&arc, &["ffmpeg", "ffprobe"], &out).unwrap();
        assert_eq!(std::fs::read(tool_path(&out, "ffmpeg")).unwrap(), b"sample");
        assert_eq!(std::fs::read(tool_path(&out, "ffprobe")).unwrap(), b"probe");
        assert!(platform::is_runnable(&tool_path(&out, "ffmpeg")));
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2);
    }

    #[test]
    fn zip_extraction_finds_nested_files() {
        let dir = tempfile::tempdir().unwrap();
        let arc = dir.path().join("ffmpeg-win64.zip");
        {
            let mut zip = zip::ZipWriter::new(File::create(&arc).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("ffmpeg-master/bin/ffmpeg.exe", opts).unwrap();
            zip.write_all(b"win").unwrap();
            zip.start_file("ffmpeg-master/bin/ffmpeg", opts).unwrap();
            zip.write_all(b"unix").unwrap();
            zip.start_file("../../evil", opts).unwrap();
            zip.write_all(b"evil").unwrap();
            zip.finish().unwrap();
        }
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        extract_binaries(&arc, &["ffmpeg"], &out).unwrap();
        let expected: &[u8] = if cfg!(windows) { b"win" } else { b"unix" };
        assert_eq!(std::fs::read(tool_path(&out, "ffmpeg")).unwrap(), expected);
        assert!(!dir.path().join("evil").exists());
        assert!(extract_binaries(&arc, &["deno"], &out).is_err());
    }

    #[test]
    fn bare_executable_is_copied() {
        let dir = tempfile::tempdir().unwrap();
        let arc = dir.path().join("yt-dlp_linux");
        std::fs::write(&arc, b"bin").unwrap();
        let out = dir.path().join("out");
        std::fs::create_dir(&out).unwrap();
        extract_binaries(&arc, &["yt-dlp"], &out).unwrap();
        assert!(platform::is_runnable(&tool_path(&out, "yt-dlp")));
    }
}
