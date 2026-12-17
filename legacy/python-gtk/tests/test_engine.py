import tempfile
import unittest
from pathlib import Path
from tvideo.engine import validate_url, make_command, parse_line
from tvideo.tools import extract_binaries
import tarfile
import io

class EngineTests(unittest.TestCase):
    def test_urls(self):
        self.assertEqual(validate_url("https://example.org/v.mp4"),"https://example.org/v.mp4")
        self.assertEqual(validate_url("https://www.youtube.com/watch?v=example"),"https://www.youtube.com/watch?v=example")
        for url in ("file:///etc/passwd","https://user:password@example.com","--help","https://a.test/b\nc"):
            with self.assertRaises(ValueError):
                validate_url(url)

    def test_command(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d)
            for name in ("yt-dlp", "ffmpeg", "ffprobe", "deno"):
                tool = p / name
                tool.touch()
                tool.chmod(0o755)
            cmd = make_command("https://example.org/v.mp4",720,p,p)
            self.assertIn("bv*[height<=720]+ba/b[height<=720]/b[height<=?720]",cmd)
            self.assertIn("--ignore-config",cmd)
            self.assertEqual(cmd[-2:],["--","https://example.org/v.mp4"])
            self.assertNotIn("--cookies-from-browser",cmd)
            with self.assertRaises(ValueError):
                make_command("https://example.org/v.mp4",1440,p,p)

    def test_missing(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(RuntimeError):
                make_command("https://example.org",1080,d,d)

    def test_progress(self):
        self.assertEqual(parse_line("TVPROGRESS: 50.5%|2MiB/s|00:10"),("progress",50.5,"2MiB/s · 00:10"))
        self.assertEqual(parse_line("TVOUTPUT:/tmp/file.mp4"),("output","/tmp/file.mp4"))
        self.assertEqual(parse_line("TVPROGRESS: NA|NA|NA"),("progress",0,""))

    def test_tar_extraction(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d)
            arc = p/"test.tar.xz"
            with tarfile.open(arc,"w:xz") as tf:
                info=tarfile.TarInfo("release/bin/ffmpeg")
                data=b"sample"
                info.size=len(data)
                tf.addfile(info, io.BytesIO(data))
                evil=tarfile.TarInfo("../../bad")
                evil.size=len(data)
                tf.addfile(evil,io.BytesIO(data))
            extract_binaries(arc,("ffmpeg",),p)
            self.assertEqual((p/"ffmpeg").read_bytes(),b"sample")
            self.assertFalse((p/"bad").exists())
