//! Per-user locations. Linux keeps the XDG layout of v1.x so existing tools,
//! settings and videos are reused after upgrading.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Application data (downloaded tools live in `bin`).
    pub data: PathBuf,
    /// Directory holding `settings.json`.
    pub config: PathBuf,
    /// yt-dlp, ffmpeg, ffprobe, deno.
    pub bin: PathBuf,
    /// Where videos go unless the user picked another folder.
    pub default_output: PathBuf,
}

impl Paths {
    /// Locations for the current user on the running OS.
    pub fn detect() -> Self {
        Self::resolve(|name| std::env::var_os(name).map(PathBuf::from), cfg!(windows))
    }

    /// Resolve paths from an environment lookup. `windows` selects the layout,
    /// which keeps this testable on any OS.
    pub fn resolve(env: impl Fn(&str) -> Option<PathBuf>, windows: bool) -> Self {
        let get = |name: &str| env(name).filter(|p| !p.as_os_str().is_empty());
        let home = get(if windows { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| PathBuf::from("."));
        let (data, config) = if windows {
            let local = get("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData").join("Local"));
            let roaming = get("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming"));
            (local.join("TVideo Downloader"), roaming.join("TVideo Downloader"))
        } else {
            let data = get("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"));
            let config = get("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
            (data.join("tvideo-downloader"), config.join("tvideo-downloader"))
        };
        Paths {
            bin: data.join("bin"),
            data,
            config,
            default_output: home.join("Videos").join("TVideo Downloader"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<PathBuf> {
        let map: HashMap<String, PathBuf> = vars.iter().map(|(k, v)| (k.to_string(), PathBuf::from(v))).collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn windows_layout() {
        let home = PathBuf::from("C:/Users/an");
        let p = Paths::resolve(env(&[("USERPROFILE", "C:/Users/an")]), true);
        assert_eq!(p.data, home.join("AppData").join("Local").join("TVideo Downloader"));
        assert_eq!(p.config, home.join("AppData").join("Roaming").join("TVideo Downloader"));
        assert_eq!(p.bin, p.data.join("bin"));
        assert_eq!(p.default_output, home.join("Videos").join("TVideo Downloader"));

        let p = Paths::resolve(env(&[("USERPROFILE", "C:/Users/an"), ("LOCALAPPDATA", "D:/L"), ("APPDATA", "D:/R")]), true);
        assert_eq!(p.data, PathBuf::from("D:/L").join("TVideo Downloader"));
        assert_eq!(p.config, PathBuf::from("D:/R").join("TVideo Downloader"));
    }

    #[test]
    fn linux_layout_matches_v1() {
        let home = PathBuf::from("/home/an");
        let p = Paths::resolve(env(&[("HOME", "/home/an")]), false);
        assert_eq!(p.data, home.join(".local/share/tvideo-downloader"));
        assert_eq!(p.config, home.join(".config/tvideo-downloader"));
        assert_eq!(p.bin, home.join(".local/share/tvideo-downloader/bin"));
        assert_eq!(p.default_output, home.join("Videos/TVideo Downloader"));

        let p = Paths::resolve(env(&[("HOME", "/home/an"), ("XDG_DATA_HOME", "/d"), ("XDG_CONFIG_HOME", "")]), false);
        assert_eq!(p.data, PathBuf::from("/d/tvideo-downloader"));
        assert_eq!(p.config, home.join(".config/tvideo-downloader"));
    }
}
