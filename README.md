# TVideo Downloader 2.0 — Windows và Linux

Ứng dụng desktop tải video bạn có quyền lưu, chạy trên **Windows 10/11 x64** và **Linux x86_64**. Viết bằng
Rust + Tauri 2. Không cần quyền admin/sudo, không nhập cookie, không đăng nhập, không vượt DRM.

Phần tải và xử lý video do **yt-dlp**, **FFmpeg/FFprobe** và **Deno** đảm nhiệm. App tải các công cụ này từ
GitHub release chính thức vào thư mục của người dùng và kiểm SHA-256 do GitHub công bố trước khi dùng.

> Trạng thái: bản 2.0 vừa viết lại từ bản Python/GTK 1.4. Cần chạy CI và kiểm thử trên máy thật
> (`docs/PORTING.md` mục 5) trước khi phát hành.

## Cài đặt

Tải bộ cài từ trang GitHub Releases:

| Hệ điều hành | File | Ghi chú |
|---|---|---|
| Windows | `*_x64-setup.exe` | Cài cho user hiện tại, không cần admin. Bản chưa ký số: nếu SmartScreen cảnh báo, chọn **More info → Run anyway**. Windows 10 thiếu WebView2 thì bộ cài tự tải. |
| Linux (Debian/Ubuntu/Mint) | `*_amd64.deb` | `sudo apt install ./<tên file>.deb` |
| Linux (không cần quyền root) | `*_amd64.AppImage` | `chmod +x *.AppImage` rồi chạy |

Lần mở đầu tiên, nếu thiếu công cụ, nhấn **Cập nhật công cụ** (cần Internet).

## Sử dụng

1. Dán đường dẫn video.
2. Chọn độ phân giải tối đa 360 / 480 / 720 / 1080p (không upscale).
3. Chọn thư mục lưu nếu cần.
4. Tick “Tôi có quyền tải nội dung này”, nhấn **Thêm vào hàng đợi**.
5. Thêm URL khác bất cứ lúc nào; app tải lần lượt từng video.
6. Theo dõi tiến trình và nhật ký, hoặc hủy tác vụ hiện tại.

Nếu nguồn không báo chiều cao, app tải về rồi dùng FFprobe kiểm tra; vượt ngưỡng thì FFmpeg thu nhỏ. Thu nhỏ
lỗi thì app báo lỗi và giữ file gốc. Hủy tải có thể để lại file `.part`; app không tự xóa video.

**YouTube:** khả năng tải phụ thuộc yt-dlp, nguồn, quyền tải và chính sách của nền tảng. Không đảm bảo tải mọi
video hoặc 1080p.

## Vị trí file

| | Windows | Linux |
|---|---|---|
| Công cụ (yt-dlp, ffmpeg…) | `%LOCALAPPDATA%\TVideo Downloader\bin` | `~/.local/share/tvideo-downloader/bin` |
| Cấu hình | `%APPDATA%\TVideo Downloader\settings.json` | `~/.config/tvideo-downloader/settings.json` |
| Video mặc định | `%USERPROFILE%\Videos\TVideo Downloader` | `~/Videos/TVideo Downloader` |

Linux dùng lại đúng đường dẫn của bản 1.4 (hỗ trợ `XDG_DATA_HOME`, `XDG_CONFIG_HOME`), nên công cụ, cấu hình và
video có sẵn được giữ nguyên.

## Phát triển

```text
core/        # tvideo-core: engine, paths, platform, runner, settings, tools (+ unit test)
src-tauri/   # app Tauri: hàng đợi, lệnh cho UI, đóng cửa sổ
ui/          # HTML/CSS/JS thuần, không cần bundler
legacy/      # bản Python/GTK 1.4, chỉ để tham chiếu hành vi
docs/        # PORTING.md (kế hoạch + trạng thái), DEVELOPMENT.md
```

Yêu cầu: Rust stable (≥ 1.77.2). Linux cần thêm:

```bash
sudo apt install pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
  libjavascriptcoregtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev
```

Windows cần Visual Studio Build Tools (C++) và WebView2 (Windows 11 có sẵn).

```bash
cargo test -p tvideo-core                          # unit test, không cần Tauri
cargo run -p tvideo-core --example integration     # tải tool thật + tải video từ server local
cargo run -p tvideo-downloader                     # chạy app (bản debug)
npx @tauri-apps/cli@2 build                        # tạo bộ cài vào target/release/bundle
```

Khi đổi phiên bản: sửa `VERSION`, `Cargo.toml` (`[workspace.package]`) và `src-tauri/tauri.conf.json`, rồi tag
`v<version>`. CI (`.github/workflows/ci.yml`) chạy test trên Ubuntu + Windows và tạo GitHub Release khi push tag.

Không commit binary upstream, `target/` hay video. Xem `THIRD_PARTY.md` về license của công cụ upstream.
