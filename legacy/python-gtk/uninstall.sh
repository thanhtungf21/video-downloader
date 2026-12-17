#!/usr/bin/env bash
set -euo pipefail
data="${XDG_DATA_HOME:-$HOME/.local/share}"
rm -rf -- "$data/tvideo-downloader"
rm -f -- "$data/applications/tvideo-downloader.desktop" "$HOME/.local/bin/tvideo-downloader"
echo "Đã gỡ ứng dụng. Video và cấu hình người dùng được giữ lại."
