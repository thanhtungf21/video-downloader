//! URL validation, yt-dlp/ffmpeg command lines and yt-dlp output parsing.
//! Ported from tvideo/engine.py (v1.4) with the same arguments and messages.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::platform::{self, tool_path};

pub const QUALITIES: [u32; 4] = [360, 480, 720, 1080];
pub const TOOLS: [&str; 4] = ["yt-dlp", "ffmpeg", "ffprobe", "deno"];

const PROGRESS_PREFIX: &str = "TVPROGRESS:";
const OUTPUT_PREFIX: &str = "TVOUTPUT:";

/// A program and its arguments; run without a shell.
#[derive(Debug, Clone)]
pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Cmd {
    pub fn has_arg(&self, value: &str) -> bool {
        self.args.iter().any(|a| a == value)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Progress { percent: f64, detail: String },
    Output(String),
    Log(String),
}

pub fn validate_url(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.len() > 8192 || value.chars().any(|c| c.is_whitespace() || (c as u32) < 32) {
        return Err("URL không hợp lệ.".into());
    }
    let parsed = url::Url::parse(value).map_err(|_| "URL không hợp lệ.".to_string())?;
    let host_ok = parsed.host_str().is_some_and(|h| !h.is_empty());
    if !matches!(parsed.scheme(), "http" | "https") || !host_ok || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Chỉ hỗ trợ URL HTTP(S), không chứa thông tin đăng nhập.".into());
    }
    Ok(value.to_string())
}

/// Tools that are absent or not executable in `bin`.
pub fn missing_tools(bin: &Path) -> Vec<&'static str> {
    TOOLS.iter().copied().filter(|n| !platform::is_runnable(&tool_path(bin, n))).collect()
}

pub fn make_command(url: &str, height: u32, output: &Path, bin: &Path) -> Result<Cmd, String> {
    let url = validate_url(url)?;
    if !QUALITIES.contains(&height) {
        return Err("Chất lượng không hợp lệ.".into());
    }
    if let Some(name) = missing_tools(bin).first() {
        return Err(format!("Thiếu {name}. Chọn Cập nhật công cụ."));
    }
    let mut js_runtime = OsString::from("deno:");
    js_runtime.push(tool_path(bin, "deno"));
    let mut args: Vec<OsString> = [
        "--ignore-config",
        "--no-playlist",
        "--no-overwrites",
        "--newline",
        "--progress",
        "--no-simulate",
        "--progress-template",
        "download:TVPROGRESS:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
        "--print",
        "after_move:TVOUTPUT:%(filepath)s",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    args.push("--format".into());
    args.push(format!("bv*[height<={height}]+ba/b[height<={height}]/b[height<=?{height}]").into());
    args.extend(["--merge-output-format", "mp4", "--recode-video", "mp4"].map(OsString::from));
    args.push("--ffmpeg-location".into());
    args.push(bin.as_os_str().to_owned());
    args.push("--js-runtimes".into());
    args.push(js_runtime);
    args.push("--paths".into());
    args.push(output.as_os_str().to_owned());
    args.push("--output".into());
    args.push(format!("%(title).150B [%(id)s] [max{height}p].%(ext)s").into());
    args.push("--".into());
    args.push(url.into());
    Ok(Cmd { program: tool_path(bin, "yt-dlp"), args })
}

pub fn parse_line(line: &str) -> Line {
    if let Some(rest) = line.strip_prefix(PROGRESS_PREFIX) {
        let fields: Vec<&str> = rest.trim().splitn(3, '|').collect();
        let percent = fields[0]
            .trim()
            .trim_end_matches('%')
            .parse::<f64>()
            .ok()
            .filter(|p| p.is_finite())
            .map_or(0.0, |p| p.clamp(0.0, 99.0));
        let detail = fields[1..]
            .iter()
            .map(|f| f.trim())
            .filter(|f| !matches!(*f, "" | "NA" | "Unknown"))
            .collect::<Vec<_>>()
            .join(" · ");
        return Line::Progress { percent, detail };
    }
    if let Some(rest) = line.strip_prefix(OUTPUT_PREFIX) {
        return Line::Output(rest.trim().to_string());
    }
    Line::Log(line.trim().to_string())
}

/// Height of the first video stream, read with ffprobe (30 s limit).
pub fn video_height(path: &Path, bin: &Path) -> Result<u32, String> {
    let mut child = platform::command(tool_path(bin, "ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=height", "-of", "json"])
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Không chạy được ffprobe: {e}"))?;
    let mut stdout = child.stdout.take().expect("piped stdout");
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("ffprobe quá thời gian.".into());
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err("ffprobe không đọc được video.".into());
    }
    parse_ffprobe_height(&text)
}

pub fn parse_ffprobe_height(json: &str) -> Result<u32, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("ffprobe trả về dữ liệu lạ: {e}"))?;
    value["streams"][0]["height"]
        .as_u64()
        .and_then(|h| u32::try_from(h).ok())
        .ok_or_else(|| "Không xác định được chiều cao video.".to_string())
}

/// ffmpeg command that scales `path` down to `height`, plus the temporary output path.
pub fn resize_command(path: &Path, height: u32, bin: &Path) -> (Cmd, PathBuf) {
    let stem = path.file_stem().map(|s| s.to_os_string()).unwrap_or_default();
    let mut name = stem;
    name.push(".tvideo-resize.mp4");
    let temp = path.with_file_name(name);
    let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-i"].map(OsString::from).to_vec();
    args.push(path.as_os_str().to_owned());
    args.extend(["-map", "0:v:0", "-map", "0:a:0?", "-vf"].map(OsString::from));
    args.push(format!("scale=-2:{height}").into());
    args.extend(
        ["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-c:a", "aac", "-movflags", "+faststart"].map(OsString::from),
    );
    args.push(temp.as_os_str().to_owned());
    (Cmd { program: tool_path(bin, "ffmpeg"), args }, temp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_tools(dir: &Path) {
        for name in TOOLS {
            let tool = tool_path(dir, name);
            std::fs::write(&tool, b"").unwrap();
            platform::make_executable(&tool).unwrap();
        }
    }

    #[test]
    fn urls() {
        assert_eq!(validate_url("https://example.org/v.mp4").unwrap(), "https://example.org/v.mp4");
        assert_eq!(
            validate_url("  https://www.youtube.com/watch?v=example ").unwrap(),
            "https://www.youtube.com/watch?v=example"
        );
        for bad in ["file:///etc/passwd", "https://user:password@example.com", "--help", "https://a.test/b\nc", "https://a.test/b c", ""] {
            assert!(validate_url(bad).is_err(), "{bad:?} must be rejected");
        }
        assert!(validate_url(&format!("https://a.test/{}", "x".repeat(8200))).is_err());
    }

    #[test]
    fn command() {
        let dir = tempfile::tempdir().unwrap();
        fake_tools(dir.path());
        let cmd = make_command("https://example.org/v.mp4", 720, dir.path(), dir.path()).unwrap();
        assert_eq!(cmd.program, tool_path(dir.path(), "yt-dlp"));
        assert!(cmd.has_arg("bv*[height<=720]+ba/b[height<=720]/b[height<=?720]"));
        assert!(cmd.has_arg("--ignore-config"));
        assert!(!cmd.has_arg("--cookies-from-browser"));
        let n = cmd.args.len();
        assert_eq!(cmd.args[n - 2], "--");
        assert_eq!(cmd.args[n - 1], "https://example.org/v.mp4");
        assert!(make_command("https://example.org/v.mp4", 1440, dir.path(), dir.path()).is_err());
    }

    #[test]
    fn missing() {
        let dir = tempfile::tempdir().unwrap();
        let err = make_command("https://example.org", 1080, dir.path(), dir.path()).unwrap_err();
        assert!(err.contains("yt-dlp"));
        assert_eq!(missing_tools(dir.path()), TOOLS.to_vec());
        fake_tools(dir.path());
        assert!(missing_tools(dir.path()).is_empty());
    }

    #[test]
    fn progress() {
        assert_eq!(
            parse_line("TVPROGRESS: 50.5%|2MiB/s|00:10"),
            Line::Progress { percent: 50.5, detail: "2MiB/s · 00:10".into() }
        );
        assert_eq!(parse_line("TVPROGRESS: 100%|x|y"), Line::Progress { percent: 99.0, detail: "x · y".into() });
        assert_eq!(parse_line("TVPROGRESS: NA|NA|Unknown"), Line::Progress { percent: 0.0, detail: String::new() });
        assert_eq!(parse_line("TVPROGRESS: nan%|NA|NA"), Line::Progress { percent: 0.0, detail: String::new() });
        assert_eq!(parse_line("TVOUTPUT:/tmp/file.mp4\n"), Line::Output("/tmp/file.mp4".into()));
        assert_eq!(parse_line("  ERROR: x \r"), Line::Log("ERROR: x".into()));
    }

    #[test]
    fn ffprobe_json() {
        assert_eq!(parse_ffprobe_height(r#"{"streams":[{"height":720}]}"#).unwrap(), 720);
        assert!(parse_ffprobe_height(r#"{"streams":[]}"#).is_err());
        assert!(parse_ffprobe_height("nope").is_err());
    }

    #[test]
    fn resize() {
        let bin = Path::new("bin");
        let (cmd, temp) = resize_command(Path::new("out/a b [x].mp4"), 480, bin);
        assert_eq!(temp, Path::new("out").join("a b [x].tvideo-resize.mp4"));
        assert!(cmd.has_arg("scale=-2:480"));
        assert_eq!(cmd.args.last().unwrap(), temp.as_os_str());
    }
}
