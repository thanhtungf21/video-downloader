#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
mkdir -p dist
temp="$(mktemp -d)"
trap 'rm -rf -- "$temp"' EXIT
name="tvideo-downloader-$(cat VERSION)-linux-x86_64"
mkdir -p "$temp/$name/vendor/bin"
cp -a tvideo assets install.sh uninstall.sh README.md VERSION THIRD_PARTY.md "$temp/$name/"
python3 -m tvideo.tools --bin-dir "$temp/$name/vendor/bin"
(cd "$temp/$name/vendor/bin" && sha256sum yt-dlp ffmpeg ffprobe deno > SHA256SUMS)
tar -C "$temp" -czf "dist/$name.tar.gz" "$name"
echo "Offline package: dist/$name.tar.gz (GTK3/Python hệ thống vẫn cần có)."
