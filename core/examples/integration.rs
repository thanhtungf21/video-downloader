//! End-to-end check with the real upstream tools (needs Internet for GitHub):
//! download yt-dlp/FFmpeg/Deno, serve a 720p test video from a local HTTP
//! server, download it with a 360p limit and confirm it was scaled down.
//!
//! Run: cargo run -p tvideo-core --example integration [-- <existing-bin-dir>]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use tvideo_core::engine::{make_command, video_height};
use tvideo_core::platform::{command, tool_path};
use tvideo_core::runner::{run_job, Control, JobEvent};
use tvideo_core::tools::install_tools;

fn serve(listener: TcpListener, file: PathBuf) {
    for stream in listener.incoming().flatten() {
        let file = file.clone();
        std::thread::spawn(move || {
            let _ = respond(stream, &file);
        });
    }
}

fn respond(mut stream: TcpStream, file: &Path) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header == "\r\n" || header == "\n" {
            break;
        }
    }
    let body = std::fs::read(file)?;
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    if !request_line.starts_with("HEAD") {
        stream.write_all(&body)?;
    }
    stream.flush()
}

fn main() -> Result<(), String> {
    let work = tempfile::tempdir().map_err(|e| e.to_string())?;
    let bin = match std::env::args().nth(1) {
        Some(dir) => PathBuf::from(dir),
        None => {
            let bin = work.path().join("bin");
            install_tools(&bin, false, &|line| println!("{line}"))?;
            bin
        }
    };

    let media = work.path().join("media");
    std::fs::create_dir_all(&media).map_err(|e| e.to_string())?;
    let source = media.join("test.mp4");
    let status = command(tool_path(&bin, "ffmpeg"))
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=blue:s=1280x720:r=10", "-t", "1", "-c:v", "libx264"])
        .arg(&source)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("ffmpeg could not create the test video".into());
    }
    assert_eq!(video_height(&source, &bin)?, 720);

    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    std::thread::spawn(move || serve(listener, source));

    // Output folder with spaces and Vietnamese to exercise path handling.
    let output = work.path().join("Video tải về");
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let cmd = make_command(&format!("http://127.0.0.1:{port}/test.mp4"), 360, &output, &bin)?;
    let ctl = Control::new();
    let emit = |event: JobEvent| {
        if let JobEvent::Log(line) = event {
            println!("{line}");
        }
    };
    let result = run_job(&cmd, 360, &bin, &ctl, &emit)?;
    let height = video_height(&result, &bin)?;
    println!("Output: {} ({height}p)", result.display());
    assert_eq!(height, 360, "video must be scaled down to the limit");
    assert!(result.starts_with(&output));
    println!("Integration test passed.");
    Ok(())
}
