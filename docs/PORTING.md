# Kế hoạch port — app desktop Linux + Windows

**Phạm vi:** TVideo Downloader chạy trên **Windows 10/11 x64** và **Linux x86_64**, cùng một codebase, đóng gói
thành app tự chứa (người dùng không cần cài Python/GTK/Qt). macOS **ngoài phạm vi**. Extension trình duyệt
làm **sau**, là phần bổ sung tùy chọn (mục 8).

Giữ nguyên nguyên tắc hiện có: không sudo/admin, không cookie, không đăng nhập, không vượt DRM, subprocess
không qua shell, tool upstream (yt-dlp, FFmpeg/FFprobe, Deno) tải từ GitHub release có kiểm SHA-256,
hàng đợi tuần tự, không xóa video người dùng.

---

## 0. Trạng thái (2026-12-17)

**Đã chốt: hướng B — Rust + Tauri 2** (mục 7). Code B0–B5 đã viết; **chưa biên dịch lần nào** vì máy dev
không có Rust. Lần kiểm đầu tiên là CI (`.github/workflows/ci.yml`) hoặc máy có Rust.

| Giai đoạn | Trạng thái | Ghi chú |
|---|---|---|
| B0 Khung | Viết xong | `git init`; workspace `Cargo.toml`; `core/`, `src-tauri/`, `ui/`; Python cũ chuyển vào `legacy/python-gtk/`. Chưa chọn LICENSE |
| B1 engine/paths/platform | Viết xong, có unit test | Đã dịch các test Python; thêm test path theo OS |
| B2 tools | Viết xong, có unit test | Test tar.xz, zip lồng thư mục, file thực thi trần, digest, bảng asset |
| B3 queue/runner | Viết xong | Hủy kill cả cây process; ép UTF-8 bằng `PYTHONIOENCODING`/`PYTHONUTF8` thay cho `--encoding` |
| B4 UI | Viết xong | Port 1:1, kiểm cú pháp bằng `node --check`; chưa chụp màn hình trên WebView thật |
| B5 Đóng gói + CI | Viết xong | NSIS currentUser, deb, AppImage; CI test Ubuntu + Windows, release khi tag; `examples/integration.rs` thay `integration_local.py` |
| B6 Kiểm thử tay | Chưa làm | Mục 5 |

Khác với kế hoạch ban đầu: hủy trên Windows dùng `taskkill /T /F` thay Job Object (ít code `unsafe` hơn);
gói offline chưa port.

---

## 1. Chọn công nghệ

### 1.1 Hiệu năng thực sự nằm ở đâu

App chỉ là lớp điều khiển: phần nặng (mạng, ghép luồng, mã hóa video) do **yt-dlp và FFmpeg** làm, chạy
thành process riêng. Viết lại app bằng Rust **không làm tải nhanh hơn hay resize nhanh hơn**. Rust chỉ cải
thiện phần vỏ: dung lượng bộ cài, thời gian mở app, RAM của app, và bỏ được runtime Python.

### 1.2 So sánh

| | Python + PySide6 | Rust + Tauri 2 | Rust + egui |
|---|---|---|---|
| Giao diện | Qt Widgets, gần native | HTML/CSS trong WebView (WebView2 trên Windows, WebKitGTK trên Linux) | Vẽ tức thời, không native |
| Bộ cài | ~60–90 MB | ~5–15 MB | ~5–10 MB |
| Mở app | 1–3 giây | < 1 giây | < 0,5 giây |
| RAM app | ~80–120 MB | ~80–150 MB (process WebView) | ~30–60 MB |
| Tái dùng code hiện có | ~70% lõi giữ nguyên, chỉ viết lại GUI | Viết lại toàn bộ (~550 dòng Python → Rust + HTML) | Viết lại toàn bộ |
| Đóng gói | PyInstaller + Inno Setup (tự ghép) | Có sẵn bundler: NSIS/MSI (Windows), `.deb`/AppImage (Linux) | Tự ghép (cargo + NSIS/tarball) |
| Phụ thuộc hệ thống | Không (Qt nằm trong bundle) | Windows: WebView2 (có sẵn Win11, Win10 đa số có qua Edge; bundler kèm bootstrapper). Linux: `libwebkit2gtk-4.1` (Mint 22 có sẵn) | Không |
| Antivirus / SmartScreen | PyInstaller hay bị nghi ngờ nhầm | Ít bị hơn | Ít bị hơn |
| Tiếng Việt | Tốt | Tốt (font hệ thống) | Phải nhúng font (Noto Sans) |
| Thời gian ước lượng | ≈ 3,5–4 buổi | ≈ 5–6 buổi | ≈ 5–6 buổi |

### 1.3 Đề xuất

- **Muốn ra bản nhanh, rủi ro thấp → PySide6** (mục 6).
- **Muốn app nhẹ, mở nhanh, bộ cài nhỏ, ít bị antivirus chặn, chấp nhận viết lại → Rust + Tauri 2** (mục 7).
  Chọn Tauri thay vì egui vì: port giao diện tối hiện tại sang CSS dễ, bundler Windows/Linux có sẵn, có plugin
  auto-update, và giao diện HTML tái dùng được nếu sau này làm extension.

Phần chung (mục 2–5) áp dụng cho cả hai hướng.

---

## 2. Hiện trạng — chỗ nào gắn với Linux

| File | Chỗ gắn Linux |
|---|---|
| `tvideo/gui.py` (313 dòng) | GTK3/PyGObject, `GLib.idle_add`, `xdg-open` |
| `tvideo/engine.py` | `os.access(X_OK)`, tên tool không đuôi `.exe`, `start_new_session`, `os.killpg` |
| `tvideo/tools.py` | `ASSETS` chỉ có asset Linux; chặn khác Linux x86_64; giải nén zip chỉ đọc file ở gốc (zip FFmpeg Windows để file trong `…/bin/`); cập nhật bằng `sys.executable -m tvideo.tools` (hỏng khi đã đóng gói) |
| `tvideo/paths.py` | Đường dẫn XDG |
| `install.sh`, `uninstall.sh`, `scripts/build-offline.sh` | Bash, `.desktop`, `/usr/bin/python3` + GI |
| `.github/workflows/ci.yml` | Chỉ Ubuntu, smoke test GTK |
| `tests/test_engine.py` | Tool giả tạo bằng `chmod 0o755`, tên không đuôi |

Không phụ thuộc OS (giữ logic, hoặc dịch nguyên sang Rust): `validate_url`, `parse_line`, chuỗi `--format`,
logic resize FFprobe/FFmpeg, logic hàng đợi, thông điệp tiếng Việt.

---

## 3. Khác biệt Windows / Linux cần xử lý

| Việc | Windows | Linux |
|---|---|---|
| Tên tool | `yt-dlp.exe`, `ffmpeg.exe`, `ffprobe.exe`, `deno.exe` | không đuôi |
| Kiểm tool chạy được | file tồn tại | `X_OK` |
| Khởi tạo process | `CREATE_NEW_PROCESS_GROUP \| CREATE_NO_WINDOW` (không có cờ này mỗi lần gọi tool bật cửa sổ console) | session mới (`setsid`) |
| Hủy tải | kill cả cây process: `taskkill /PID <pid> /T /F` hoặc Job Object (yt-dlp sinh ffmpeg con) | `killpg(SIGTERM)` |
| Mở thư mục | `explorer` / `os.startfile` | `xdg-open` |
| Mã hóa stdout yt-dlp | thêm `--encoding utf-8` (console Windows mặc định cp1252/cp1258 làm hỏng tên file tiếng Việt trong `TVOUTPUT:`) | UTF-8 sẵn |
| Tên file | yt-dlp tự áp `--windows-filenames` trên Windows; giữ giới hạn 150 byte cho title | như hiện tại |

### 3.1 Đường dẫn

| | Windows | Linux (giữ nguyên, tương thích ngược) |
|---|---|---|
| App (cài per-user) | `%LOCALAPPDATA%\Programs\TVideo Downloader` | `~/.local/share/tvideo-downloader/app` |
| Tool upstream | `%LOCALAPPDATA%\TVideo Downloader\bin` | `$XDG_DATA_HOME/tvideo-downloader/bin` |
| Config | `%APPDATA%\TVideo Downloader\settings.json` | `$XDG_CONFIG_HOME/tvideo-downloader/settings.json` |
| Video mặc định | `%USERPROFILE%\Videos\TVideo Downloader` | `~/Videos/TVideo Downloader` |

Tool để ở thư mục data của người dùng (ghi được) để nút “Cập nhật công cụ” không cần quyền admin.

### 3.2 Asset upstream

| Nền tảng | yt-dlp | FFmpeg/FFprobe | Deno |
|---|---|---|---|
| Windows x64 | `yt-dlp.exe` | `ffmpeg-master-latest-win64-gpl.zip` (FFmpeg-Builds) | `deno-x86_64-pc-windows-msvc.zip` |
| Linux x64 | `yt-dlp_linux` | `ffmpeg-master-latest-linux64-gpl.tar.xz` | `deno-x86_64-unknown-linux-gnu.zip` |

Kiểm lại tên asset trên trang release khi làm. Giải nén chỉ đúng file cần (tìm theo tên trong archive, kể cả
thư mục lồng), chặn path traversal, kiểm SHA-256 từ GitHub API trước khi giải nén, chỉ thay binary cũ sau khi
mọi file đã tải và kiểm xong — như hiện tại.

---

## 4. Đóng gói và phát hành

- **Windows:** bộ cài per-user (không cần admin) + shortcut Start Menu + trình gỡ (giữ video và config).
  Kèm bản `.zip` portable.
- **Linux:** tarball/AppImage + `install.sh` mới (copy vào `~/.local/share/tvideo-downloader/app`, tạo
  launcher + `.desktop`, giữ `app.previous`). Không còn phụ thuộc GTK/GI của hệ thống (PySide6) hoặc chỉ cần
  `libwebkit2gtk-4.1` (Tauri). Với Tauri có thể phát hành thêm `.deb`.
- Tool upstream **không** nằm trong bộ cài mặc định: lần đầu mở app hỏi tải. Gói offline tùy chọn (dùng cá
  nhân) chứa sẵn tool, app copy sang thư mục data ở lần chạy đầu.
- **Chưa ký số** ở bản đầu: Windows SmartScreen sẽ cảnh báo “Unknown publisher” → README hướng dẫn
  “More info → Run anyway”. Ký số (chứng chỉ code signing) cân nhắc ở bản sau.
- CI: ma trận `ubuntu-24.04` + `windows-latest`; push tag `v*` → build cả hai, upload bộ cài + `SHA256SUMS`
  lên GitHub Release; kiểm tag khớp `VERSION` như hiện tại.
- Cập nhật `README.md` (hướng dẫn Windows), `THIRD_PARTY.md` (Qt/PySide6 LGPLv3 hoặc Tauri + crate Rust).

---

## 5. Kiểm thử tay (Windows 11 và Linux Mint 22, tài khoản mới)

- [ ] Cài không cần admin/sudo; shortcut menu hoạt động
- [ ] Lần đầu tải tool, kiểm SHA-256, báo lỗi rõ khi mất mạng
- [ ] Cả 4 mức 360/480/720/1080p; nguồn không báo chiều cao → resize bằng FFmpeg
- [ ] Chưa tick quyền → bị chặn
- [ ] Nhiều URL trong hàng đợi, tải tuần tự
- [ ] Hủy giữa chừng: không còn yt-dlp/ffmpeg chạy ngầm (Task Manager / `ps`)
- [ ] Đóng app khi đang tải (hỏi xác nhận); đóng khi đang cập nhật bị chặn
- [ ] Tên video tiếng Việt, ký tự đặc biệt; thư mục có dấu cách và tiếng Việt
- [ ] Chọn thư mục, mở thư mục, config được nhớ sau khi mở lại
- [ ] Cập nhật công cụ; cài đè bản mới; gỡ cài đặt giữ video + config
- [ ] Windows: không bật cửa sổ console; cách SmartScreen hiển thị khi chưa ký

---

## 6. Hướng A — Python + PySide6

### A0. Chuẩn bị (0,5 buổi)
`git init`, commit mốc v1.4.0; `requirements.txt` (pin PySide6), `requirements-dev.txt` (pin PyInstaller);
Python ≥ 3.11; chọn LICENSE.

### A1. Lõi đa nền tảng (1 buổi)
- Thêm `tvideo/platform.py`: `exe_name()`, `is_runnable()`, `launch_kwargs()`, `stop_tree()`, `open_path()`,
  `is_frozen()` theo mục 3.
- `engine.py` dùng `platform.py`; thêm `--encoding utf-8`.
- `paths.py` theo mục 3.1 (viết tay, không thêm `platformdirs`).
- `tools.py`: bảng asset theo mục 3.2; giải nén zip tìm theo tên; `chmod` chỉ trên Linux; tách
  `install_tools()` thành API gọi trong thread của GUI (bỏ `sys.executable -m`), giữ `python -m tvideo.tools`
  cho dev/CI; nền tảng ngoài bảng → lỗi rõ ràng.
- Test: sửa `test_engine.py` dùng `exe_name`; thêm test bảng asset, zip lồng thư mục + entry độc hại,
  `paths` theo OS; `integration_local.py` chạy được trên Windows.
- **Xong khi:** unit test xanh trên Windows + Linux; bản GTK cũ vẫn chạy trên Linux với lõi mới.

### A2. GUI PySide6 (1 buổi)
Port 1:1 bố cục và hành vi, không redesign (cải thiện UX làm riêng sau, theo skill `ui-flow`).

| GTK | PySide6 |
|---|---|
| `Gtk.Window` + `delete-event` | `QMainWindow` + `closeEvent` |
| `Gtk.Box` | `QVBoxLayout` / `QHBoxLayout` |
| CSS GTK (nền tối, nút `#e9ba56`) | Qt stylesheet |
| `Gtk.Entry` + `activate` | `QLineEdit` + `returnPressed` |
| `Gtk.ComboBoxText` / `CheckButton` | `QComboBox` / `QCheckBox` |
| `Gtk.FileChooserDialog` | `QFileDialog.getExistingDirectory` |
| `Gtk.ProgressBar` | `QProgressBar` + `setFormat` |
| `Gtk.TreeView` + `ListStore` | `QTableWidget` 3 cột, lưu chỉ số dòng thay `TreeIter` |
| `Gtk.TextView` log (cắt > 40 000 ký tự) | `QPlainTextEdit` + `setMaximumBlockCount` |
| `Gtk.MessageDialog` | `QMessageBox.question` |
| `GLib.idle_add` | `QObject` cầu nối có `Signal` (worker vẫn là `threading.Thread`) |

Icon: `assets/tvideo.svg` → `.ico`. Xong thì xóa bản GTK.

### A3. Đóng gói + CI (1 buổi)
PyInstaller `onedir` (không `onefile`: chậm, dễ bị antivirus nghi, khó tuân thủ LGPL), chỉ gom
QtCore/QtGui/QtWidgets, tắt UPX. Windows: Inno Setup `PrivilegesRequired=lowest`. Linux: tarball +
`install.sh` mới. CI theo mục 4. Smoke test: `QT_QPA_PLATFORM=offscreen`.

### A4. Kiểm thử tay (0,5 buổi / OS) — mục 5.

---

## 7. Hướng B — Rust + Tauri 2

### Cấu trúc

```text
src-tauri/
├── Cargo.toml
├── tauri.conf.json      # bundler: nsis (Windows, perMachine=false), deb + appimage (Linux)
└── src/
    ├── main.rs          # khởi tạo Tauri, đăng ký command
    ├── engine.rs        # validate_url, make_command, parse_line, video_height, resize_command
    ├── platform.rs      # exe_name, spawn flags, kill tree, open folder (#[cfg(windows)] / #[cfg(unix)])
    ├── queue.rs         # hàng đợi tuần tự, trạng thái job, hủy
    ├── tools.rs         # GitHub API, tải, SHA-256, giải nén chọn lọc, thay binary nguyên tử
    └── paths.rs         # mục 3.1 (crate `directories`)
ui/
├── index.html           # bố cục như GTK hiện tại
├── style.css            # nền #171b22, card #222832, nút #e9ba56
└── main.js              # gọi invoke(), nghe event progress/log/finished
```

Crate dự kiến: `tauri` 2, `tokio` (process, `kill_on_drop`), `reqwest` (rustls), `sha2`, `zip`, `tar` + `xz2`,
`serde`/`serde_json`, `url`, `directories`, `thiserror`. Windows kill cây process: Job Object
(`windows` crate, `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) — chặt hơn `taskkill`, process con chết theo khi app
thoát bất thường.

Bảo mật Tauri: bật CSP chặt, chỉ mở command cần thiết qua capabilities, UI không tải tài nguyên từ mạng,
mọi kiểm tra (URL, quality, đường dẫn) làm ở phía Rust, không tin dữ liệu từ WebView.

### Giai đoạn

| | Việc | Thời gian |
|---|---|---|
| B0 | `git init`, khung Tauri, CI build trống Windows + Linux, chọn LICENSE | 0,5 buổi |
| B1 | `engine.rs`, `paths.rs`, `platform.rs` + unit test dịch từ `tests/test_engine.py` | 1 buổi |
| B2 | `tools.rs` (tải, digest, zip/tar.xz chọn lọc, chống path traversal) + test | 1 buổi |
| B3 | `queue.rs`: chạy yt-dlp, đọc stdout từng dòng, event progress, hủy, resize, đóng app khi đang tải | 1 buổi |
| B4 | UI HTML/CSS/JS port 1:1, chọn thư mục (`tauri-plugin-dialog`), mở thư mục (`tauri-plugin-opener`) | 1 buổi |
| B5 | Bundler NSIS + deb/AppImage, CI release, integration test với tool thật | 0,5–1 buổi |
| B6 | Kiểm thử tay mục 5 | 0,5 buổi / OS |

Python source hiện tại giữ trong repo đến hết B3 làm tham chiếu hành vi, sau đó xóa.

---

## 8. Extension trình duyệt (sau, tùy chọn)

Extension không chạy được yt-dlp/ffmpeg (sandbox trình duyệt), nên chỉ làm nút “Gửi URL sang TVideo”
(toolbar + menu chuột phải) qua **Native Messaging**: bộ cài app đăng ký native host (registry
`HKCU\Software\Google\Chrome\NativeMessagingHosts\…` trên Windows, file manifest trong
`~/.config/google-chrome/NativeMessagingHosts/` trên Linux; tương tự cho Edge/Chromium/Firefox). Native host
chỉ nhận URL, kiểm bằng `validate_url`, đẩy vào hàng đợi của app đang mở (hoặc mở app). Chrome Web Store cấm
extension tải YouTube → phát hành extension dạng tự cài hoặc store khác. Lên kế hoạch chi tiết khi app ổn định.

---

## 9. Rủi ro

| Rủi ro | Giảm thiểu |
|---|---|
| Hủy trên Windows để lại ffmpeg con | Kill cả cây (taskkill /T hoặc Job Object); test mục 5 |
| Mã hóa stdout yt-dlp hỏng tên file tiếng Việt | `--encoding utf-8`; test tên tiếng Việt |
| Antivirus nghi ngờ bundle | PyInstaller `onedir` không UPX, hoặc chọn Tauri; ký số ở bản sau |
| Upstream đổi tên asset | Bảng asset tập trung; CI integration test bắt sớm |
| Win10 thiếu WebView2 (hướng B) | Bundler NSIS kèm WebView2 bootstrapper |
| Viết lại Rust làm lệch hành vi (hướng B) | Dịch test Python sang Rust trước khi viết logic; giữ Python làm tham chiếu đến B3 |

---

## 10. Quyết định cần chốt

1. ~~Hướng A hay B~~ — đã chọn **B** (2026-12-17).
2. **LICENSE** cho code dự án (bắt buộc trước khi phát hành công khai).
3. Ký số Windows ngay hay để sau (đề xuất: để sau).
