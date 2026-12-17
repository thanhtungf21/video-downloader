//! `settings.json`: same format as v1.x, `{"output": "<folder>"}`.

use std::path::{Path, PathBuf};

const FILE: &str = "settings.json";

/// The saved output folder, if the file exists and is valid.
pub fn load_output(config_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(config_dir.join(FILE)).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let output = value.get("output")?.as_str()?;
    (!output.is_empty()).then(|| PathBuf::from(output))
}

/// Save atomically: write a temporary file, then rename over the old one.
pub fn save_output(config_dir: &Path, output: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(config_dir)?;
    let tmp = config_dir.join("settings.tmp");
    let body = serde_json::json!({ "output": output.to_string_lossy() });
    std::fs::write(&tmp, body.to_string())?;
    std::fs::rename(&tmp, config_dir.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("cfg");
        assert_eq!(load_output(&config), None);
        let out = dir.path().join("Video tiếng Việt");
        save_output(&config, &out).unwrap();
        assert_eq!(load_output(&config), Some(out));
        std::fs::write(config.join(FILE), "{bad").unwrap();
        assert_eq!(load_output(&config), None);
    }
}
