"""Fetch upstream release assets into the user-owned bin directory.

Dependency archives are not redistributed in the source repository. Each download
is checked against the SHA-256 digest published by GitHub's release API.
"""
import hashlib
import json
import os
from pathlib import Path
import shutil
import tempfile
import tarfile
import urllib.request
import zipfile
from .paths import BIN

ASSETS = [
    ("yt-dlp/yt-dlp", "yt-dlp_linux", ("yt-dlp",)),
    ("FFmpeg-Builds/FFmpeg-Builds", "ffmpeg-master-latest-linux64-gpl.tar.xz", ("ffmpeg", "ffprobe")),
    ("denoland/deno", "deno-x86_64-unknown-linux-gnu.zip", ("deno",)),
]

def request(url):
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "TVideo-Downloader/1.4"}), timeout=90)

def fetch_asset(repo, asset_name, directory):
    with request(f"https://api.github.com/repos/{repo}/releases/latest") as response:
        release = json.load(response)
    asset = next((a for a in release["assets"] if a["name"] == asset_name), None)
    if not asset:
        raise RuntimeError(f"Không tìm thấy {asset_name} trong {repo}")
    digest = asset.get("digest") or ""
    if not digest.startswith("sha256:") or len(digest) != 71:
        raise RuntimeError(f"Không có SHA-256 chính thức cho {asset_name}. Dừng cài đặt.")
    target = directory / asset_name
    print(f"Đang tải {asset_name} ({release['tag_name']})...", flush=True)
    sha = hashlib.sha256()
    with request(asset["browser_download_url"]) as response, target.open("wb") as out:
        for chunk in iter(lambda: response.read(1024 * 1024), b""):
            sha.update(chunk)
            out.write(chunk)
    if sha.hexdigest() != digest[7:].lower():
        raise RuntimeError(f"Sai mã SHA-256: {asset_name}")
    return target, {"repository": repo, "release": release["tag_name"], "asset": asset_name, "digest": digest}

def extract_binaries(archive, names, dest):
    for name in names:
        target = dest / name
        if archive.name.endswith(".tar.xz"):
            with tarfile.open(archive) as tf:
                member = next((m for m in tf.getmembers() if m.isfile() and Path(m.name).name == name and "/bin/" in m.name), None)
                if member is None:
                    raise RuntimeError(f"Không thấy {name} trong archive")
                with tf.extractfile(member) as f, target.open("wb") as out:
                    shutil.copyfileobj(f, out)
        elif archive.name.endswith(".zip"):
            with zipfile.ZipFile(archive) as zf:
                with zf.open(name) as f, target.open("wb") as out:
                    shutil.copyfileobj(f, out)
        else:
            shutil.copyfile(archive, target)
        target.chmod(0o755)

def install_tools(bin_dir=BIN, only_missing=False):
    bin_dir.mkdir(parents=True, exist_ok=True)
    metadata_file = bin_dir / "upstream.json"
    previous = json.loads(metadata_file.read_text()) if metadata_file.exists() else {}
    with tempfile.TemporaryDirectory(prefix=".tools-", dir=bin_dir) as d:
        stage = Path(d)
        metadata = dict(previous)
        for repo, asset_name, names in ASSETS:
            if only_missing and all(os.access(bin_dir / n, os.X_OK) for n in names):
                continue
            archive, info = fetch_asset(repo, asset_name, stage)
            extract_binaries(archive, names, stage)
            archive.unlink()
            metadata[repo] = info
        # No existing binaries replaced until all downloads and verification complete.
        for _, _, names in ASSETS:
            for name in names:
                if (stage / name).exists():
                    os.replace(stage / name, bin_dir / name)
        tmp = stage / "upstream.json"
        tmp.write_text(json.dumps(metadata, indent=2) + "\n")
        os.replace(tmp, metadata_file)
    print("Công cụ đã sẵn sàng.", flush=True)

if __name__ == "__main__":
    import argparse
    import platform
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin-dir", type=Path, default=BIN)
    parser.add_argument("--only-missing", action="store_true")
    args = parser.parse_args()
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        parser.error("Bản này chỉ dành cho Linux x86_64")
    install_tools(args.bin_dir, args.only_missing)
