"""Run with: python3 -m tests.integration_local /path/to/bin (no Internet)."""
import functools
import http.server
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
from tvideo.engine import make_command, parse_line, video_height, resize_command

def main(bins):
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        out = root / "output"
        out.mkdir()
        subprocess.run([str(bins / "ffmpeg"), "-hide_banner", "-loglevel", "error",
                        "-f", "lavfi", "-i", "color=c=blue:s=1280x720:r=10", "-t", "1",
                        "-c:v", "libx264", str(root / "test.mp4")], check=True)
        srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0),
                   functools.partial(http.server.SimpleHTTPRequestHandler, directory=d))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        try:
            command = make_command(f"http://127.0.0.1:{srv.server_port}/test.mp4", 360, out, bins)
            result = subprocess.run(command, capture_output=True, text=True, timeout=60, check=True)
            events = [parse_line(x) for x in result.stdout.splitlines()]
            output = next(Path(e[1]) for e in events if e[0] == "output")
            assert video_height(output, bins) == 720
            resize, tmp = resize_command(output, 360, bins)
            subprocess.run(resize, check=True, timeout=60)
            assert video_height(tmp, bins) == 360
            tmp.replace(output)
            print("PASS: generated MP4 downloaded, resized from 720p to 360p and verified.")
        finally:
            srv.shutdown()

if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
