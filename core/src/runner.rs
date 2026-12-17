//! Runs one download job: yt-dlp, then an optional ffmpeg resize when the
//! source did not honour the height limit. Cancellation stops the whole
//! process tree. The source file is never deleted.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use crate::engine::{self, Cmd, Line};
use crate::platform;

#[derive(Debug, Clone, PartialEq)]
pub enum JobEvent {
    Progress { percent: f64, detail: String },
    Log(String),
}

/// Shared between the worker thread and the UI thread that may cancel.
#[derive(Default)]
pub struct Control {
    cancelled: AtomicBool,
    pid: Mutex<Option<u32>>,
}

impl Control {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Request cancellation and stop the running process tree, if any.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(pid) = *self.pid.lock().unwrap_or_else(|e| e.into_inner()) {
            platform::stop_tree(pid);
        }
    }

    fn attach(&self, pid: u32) {
        *self.pid.lock().unwrap_or_else(|e| e.into_inner()) = Some(pid);
        // cancel() may have run before the pid was known.
        if self.is_cancelled() {
            platform::stop_tree(pid);
        }
    }

    fn detach(&self) {
        *self.pid.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

pub type Emit<'a> = &'a (dyn Fn(JobEvent) + Sync);

/// Download with `cmd` (from `engine::make_command`) and make sure the result
/// is at most `height` pixels high. Returns the final file path.
pub fn run_job(cmd: &Cmd, height: u32, bin: &Path, ctl: &Control, emit: Emit) -> Result<PathBuf, String> {
    let mut output: Option<String> = None;
    let mut last_error = String::new();
    let (status, stderr_last) = run_streaming(cmd, ctl, emit, |line| match engine::parse_line(&line) {
        Line::Progress { percent, detail } => emit(JobEvent::Progress { percent, detail }),
        Line::Output(path) => output = Some(path),
        Line::Log(text) if !text.is_empty() => {
            emit(JobEvent::Log(text.clone()));
            last_error = text;
        }
        Line::Log(_) => {}
    })?;
    if ctl.is_cancelled() {
        return Err("Đã hủy".into());
    }
    let output = output.map(PathBuf::from).filter(|p| p.is_file());
    let output = match (status.success(), output) {
        (true, Some(path)) => path,
        _ => {
            let reason = if !stderr_last.is_empty() { stderr_last } else { last_error };
            return Err(if reason.is_empty() { "Chưa nhận được file đầu ra.".into() } else { reason });
        }
    };

    if engine::video_height(&output, bin)? > height {
        emit(JobEvent::Log(format!("Đang giảm độ phân giải về {height}p…")));
        let (resize, temp) = engine::resize_command(&output, height, bin);
        let result = resize_into(&resize, &temp, &output, height, bin, ctl, emit);
        let _ = std::fs::remove_file(&temp);
        result?;
    }
    Ok(output)
}

fn resize_into(resize: &Cmd, temp: &Path, output: &Path, height: u32, bin: &Path, ctl: &Control, emit: Emit) -> Result<(), String> {
    const FAILED: &str = "Không thể giới hạn độ phân giải. File nguồn vẫn được giữ lại.";
    let (status, _) = run_streaming(resize, ctl, emit, |line| {
        let text = line.trim();
        if !text.is_empty() {
            emit(JobEvent::Log(text.to_string()));
        }
    })?;
    if ctl.is_cancelled() {
        return Err("Đã hủy".into());
    }
    if !status.success() || engine::video_height(temp, bin).map_or(true, |h| h > height) {
        return Err(FAILED.into());
    }
    std::fs::rename(temp, output).map_err(|e| format!("{FAILED} ({e})"))
}

/// Run `cmd`, feed each stdout line to `on_line`, log stderr lines.
/// Returns the exit status and the last non-empty stderr line.
fn run_streaming(cmd: &Cmd, ctl: &Control, emit: Emit, mut on_line: impl FnMut(String)) -> Result<(ExitStatus, String), String> {
    let mut child = platform::group_command(&cmd.program)
        .args(&cmd.args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // yt-dlp.exe is a frozen Python program: force UTF-8 on its pipes so
        // Vietnamese file names survive the Windows console code page.
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .spawn()
        .map_err(|e| format!("Không chạy được {}: {e}", cmd.program.display()))?;
    ctl.attach(child.id());
    let stdout = child.stdout.take().expect("piped stdout");
    let stderr = child.stderr.take().expect("piped stderr");
    let stderr_last = std::thread::scope(|scope| {
        let errors = scope.spawn(move || {
            let mut last = String::new();
            for line in lines(stderr) {
                let text = line.trim();
                if !text.is_empty() {
                    emit(JobEvent::Log(text.to_string()));
                    last = text.to_string();
                }
            }
            last
        });
        for line in lines(stdout) {
            on_line(line);
        }
        errors.join().unwrap_or_default()
    });
    let status = child.wait();
    ctl.detach();
    Ok((status.map_err(|e| e.to_string())?, stderr_last))
}

/// Lines of a byte stream, tolerant of invalid UTF-8 and CRLF.
fn lines(reader: impl Read) -> impl Iterator<Item = String> {
    BufReader::new(reader).split(b'\n').map_while(Result::ok).map(|bytes| {
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if text.ends_with('\r') {
            text.pop();
        }
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_handle_crlf_and_invalid_utf8() {
        let data: &[u8] = b"a\r\nb\xff\nlast";
        let got: Vec<String> = lines(data).collect();
        assert_eq!(got, vec!["a".to_string(), "b\u{fffd}".to_string(), "last".to_string()]);
    }

    #[test]
    fn cancel_before_start_is_remembered() {
        let ctl = Control::new();
        ctl.cancel();
        assert!(ctl.is_cancelled());
        ctl.reset();
        assert!(!ctl.is_cancelled());
    }

    #[test]
    fn missing_program_is_an_error() {
        let ctl = Control::new();
        let cmd = Cmd { program: PathBuf::from("/definitely/not/here/yt-dlp"), args: vec![] };
        let err = run_job(&cmd, 720, Path::new("."), &ctl, &|_| {}).unwrap_err();
        assert!(err.contains("Không chạy được"));
    }
}
