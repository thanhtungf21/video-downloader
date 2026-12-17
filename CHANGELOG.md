# Changelog

## 2.0.0 — Rust + Tauri, Windows và Linux (chưa phát hành)

- Viết lại bằng Rust + Tauri 2; chạy trên Windows 10/11 x64 và Linux x86_64.
- Lõi `tvideo-core` tách riêng, có unit test; giữ nguyên tham số yt-dlp/FFmpeg, thông điệp và hành vi của 1.4.
- Windows: tool `.exe`, không bật cửa sổ console, hủy tải dừng cả cây process (`taskkill /T`), ép UTF-8 cho
  stdout yt-dlp để tên file tiếng Việt không hỏng.
- Giải nén zip tìm file trong thư mục con (zip FFmpeg Windows).
- Cập nhật công cụ chạy trong app, không gọi lại trình thông dịch Python.
- Bộ cài: NSIS per-user (Windows), `.deb` và AppImage (Linux). Linux giữ đường dẫn dữ liệu của 1.4.
- Giao diện HTML port 1:1 từ GTK; thêm trạng thái hàng đợi trống, nhãn và vùng thông báo cho trình đọc màn hình,
  viền focus khi dùng bàn phím.
- Bản Python/GTK chuyển vào `legacy/python-gtk/` để tham chiếu.

## 1.4.0 — Desktop preview

- New GTK3 desktop UI, local sequential queue, cancellation and progress.
- Replaces Chrome Native Messaging requirement with a user-level launcher.
- Downloads upstream yt-dlp, FFmpeg, FFprobe and Deno; verifies release SHA-256.
- Up to 1080p with choice of lower resolution and FFprobe/FFmpeg fallback.
- User-level install/update/uninstall, menu shortcut, offline package builder.
- GitHub Actions CI and source release workflow.
- Known limitations: no packaged offline binary in source release, no Chrome integration, no persistent queue, no metadata preview. GUI still needs Mint validation.
