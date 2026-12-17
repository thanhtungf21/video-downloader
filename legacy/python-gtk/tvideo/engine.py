"""External download engine. No shell, cookies, credentials or DRM bypass."""
import os
import signal
import subprocess
import json
from urllib.parse import urlsplit
from pathlib import Path

QUALITIES = (360, 480, 720, 1080)

def validate_url(value):
    value = value.strip()
    if len(value) > 8192 or any(c.isspace() or ord(c) < 32 for c in value):
        raise ValueError("URL không hợp lệ.")
    p = urlsplit(value)
    if p.scheme not in ("http", "https") or not p.hostname or p.username or p.password:
        raise ValueError("Chỉ hỗ trợ URL HTTP(S), không chứa thông tin đăng nhập.")
    return value

def make_command(url, height, output, bin_dir):
    url = validate_url(url)
    if height not in QUALITIES:
        raise ValueError("Chất lượng không hợp lệ.")
    bin_dir = Path(bin_dir)
    for name in ("yt-dlp", "ffmpeg", "ffprobe", "deno"):
        if not os.access(bin_dir / name, os.X_OK):
            raise RuntimeError(f"Thiếu {name}. Chạy install.sh hoặc cập nhật công cụ.")
    return [str(bin_dir / "yt-dlp"), "--ignore-config", "--no-playlist", "--no-overwrites",
            "--newline", "--progress", "--no-simulate",
            "--progress-template", "download:TVPROGRESS:%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
            "--print", "after_move:TVOUTPUT:%(filepath)s",
            "--format", f"bv*[height<={height}]+ba/b[height<={height}]/b[height<=?{height}]",
            "--merge-output-format", "mp4", "--recode-video", "mp4",
            "--ffmpeg-location", str(bin_dir), "--js-runtimes", f"deno:{bin_dir / 'deno'}",
            "--paths", str(Path(output).expanduser().resolve()),
            "--output", f"%(title).150B [%(id)s] [max{height}p].%(ext)s",
            "--", url]

def parse_line(line):
    if line.startswith("TVPROGRESS:"):
        fields = line.removeprefix("TVPROGRESS:").strip().split("|", 2)
        try:
            p = max(0, min(99, float(fields[0].strip().rstrip("%"))))
        except ValueError:
            p = 0
        return ("progress", p, " · ".join(f.strip() for f in fields[1:] if f.strip() not in ("", "NA", "Unknown")))
    if line.startswith("TVOUTPUT:"):
        return ("output", line.removeprefix("TVOUTPUT:").strip())
    return ("log", line.strip())

def stop_group(process):
    if process.poll() is None:
        try:
            os.killpg(process.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass

def launch(command):
    # The application uses its own bundled binaries and ignores user yt-dlp config.
    return subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, encoding="utf-8", errors="replace", bufsize=1,
                            start_new_session=True)

def video_height(path, bin_dir):
    result = subprocess.run([str(Path(bin_dir) / "ffprobe"), "-v", "error",
                             "-select_streams", "v:0", "-show_entries", "stream=height",
                             "-of", "json", str(path)], capture_output=True, text=True,
                            timeout=30, check=True)
    return int(json.loads(result.stdout)["streams"][0]["height"])

def resize_command(path, height, bin_dir):
    path = Path(path)
    temp = path.with_name(path.stem + ".tvideo-resize.mp4")
    return [str(Path(bin_dir) / "ffmpeg"), "-hide_banner", "-nostdin", "-y",
            "-loglevel", "error", "-i", str(path), "-map", "0:v:0", "-map", "0:a:0?",
            "-vf", f"scale=-2:{height}", "-c:v", "libx264", "-preset", "veryfast",
            "-crf", "20", "-c:a", "aac", "-movflags", "+faststart", str(temp)], temp
