// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tauri shell: sequential download queue, tool updates and window lifecycle.
//! All validation happens here in Rust; the web UI is only a view.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Window, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;
use tvideo_core::engine::{self, Cmd};
use tvideo_core::paths::Paths;
use tvideo_core::runner::{self, Control, JobEvent};
use tvideo_core::{settings, tools};

const WAITING: &str = "Đang chờ";
const RUNNING: &str = "Đang tải";
const DONE: &str = "Hoàn tất";
const FAILED: &str = "Lỗi";
const CANCELLED: &str = "Đã hủy";

#[derive(Clone, Serialize)]
struct JobView {
    id: u64,
    url: String,
    quality: String,
    state: String,
}

#[derive(Clone, Serialize)]
struct ProgressEvent {
    id: u64,
    percent: f64,
    detail: String,
}

#[derive(Clone, Serialize)]
struct Busy {
    /// A download job is running or queued.
    active: bool,
    /// Tools are being downloaded.
    updating: bool,
}

#[derive(Serialize)]
struct Snapshot {
    version: &'static str,
    output: String,
    missing: Vec<&'static str>,
    jobs: Vec<JobView>,
    busy: Busy,
}

struct Pending {
    id: u64,
    cmd: Cmd,
    height: u32,
}

struct Inner {
    queue: VecDeque<Pending>,
    jobs: Vec<JobView>,
    worker: bool,
    updating: bool,
    closing: bool,
    output: PathBuf,
    next_id: u64,
}

struct AppState {
    inner: Mutex<Inner>,
    control: Control,
    paths: Paths,
}

impl AppState {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn busy(inner: &Inner) -> Busy {
    Busy { active: inner.worker, updating: inner.updating }
}

fn set_job_state(inner: &mut Inner, id: u64, state: &str) -> Option<JobView> {
    let job = inner.jobs.iter_mut().find(|j| j.id == id)?;
    job.state = state.to_string();
    Some(job.clone())
}

#[tauri::command]
fn snapshot(state: State<'_, AppState>) -> Snapshot {
    let inner = state.lock();
    Snapshot {
        version: env!("CARGO_PKG_VERSION"),
        output: inner.output.display().to_string(),
        missing: engine::missing_tools(&state.paths.bin),
        jobs: inner.jobs.clone(),
        busy: busy(&inner),
    }
}

#[tauri::command]
fn enqueue(app: AppHandle, state: State<'_, AppState>, url: String, height: u32, authorized: bool) -> Result<JobView, String> {
    let mut inner = state.lock();
    if inner.closing {
        return Err("Ứng dụng đang thoát.".into());
    }
    if inner.updating {
        return Err("Đang cập nhật công cụ. Thử lại khi cập nhật xong.".into());
    }
    if !authorized {
        return Err("Hãy xác nhận bạn có quyền tải nội dung.".into());
    }
    let cmd = engine::make_command(&url, height, &inner.output, &state.paths.bin)?;
    std::fs::create_dir_all(&inner.output).map_err(|e| format!("Không tạo được thư mục lưu: {e}"))?;
    inner.next_id += 1;
    let id = inner.next_id;
    let job = JobView { id, url: url.trim().to_string(), quality: format!("{height}p"), state: WAITING.into() };
    inner.jobs.push(job.clone());
    inner.queue.push_back(Pending { id, cmd, height });
    if !inner.worker {
        inner.worker = true;
        let _ = app.emit("busy", busy(&inner));
        let worker_app = app.clone();
        std::thread::spawn(move || worker(worker_app));
    }
    Ok(job)
}

/// Runs queued jobs one after another until the queue is empty.
fn worker(app: AppHandle) {
    let state = app.state::<AppState>();
    loop {
        let (pending, running) = {
            let mut inner = state.lock();
            let next = if inner.closing { None } else { inner.queue.pop_front() };
            let Some(pending) = next else {
                inner.worker = false;
                let closing = inner.closing;
                let b = busy(&inner);
                drop(inner);
                if closing {
                    app.exit(0);
                } else {
                    let _ = app.emit("busy", b);
                }
                return;
            };
            // Reset before the job becomes visible, so a cancel aimed at it is never lost.
            state.control.reset();
            let running = set_job_state(&mut inner, pending.id, RUNNING);
            (pending, running)
        };
        if let Some(job) = running {
            let _ = app.emit("job", job);
        }
        let _ = app.emit("status", "Đang xử lý video…");

        let id = pending.id;
        let emit = |event: JobEvent| match event {
            JobEvent::Progress { percent, detail } => {
                let _ = app.emit("progress", ProgressEvent { id, percent, detail });
            }
            JobEvent::Log(line) => {
                let _ = app.emit("log", line);
            }
        };
        let result = runner::run_job(&pending.cmd, pending.height, &state.paths.bin, &state.control, &emit);

        let (label, status) = match (&result, state.control.is_cancelled()) {
            (_, true) => (CANCELLED, CANCELLED.to_string()),
            (Ok(path), false) => (DONE, format!("{DONE}: {}", path.display())),
            (Err(e), false) => (FAILED, format!("{FAILED}: {e}")),
        };
        let (finished, closing) = {
            let mut inner = state.lock();
            (set_job_state(&mut inner, id, label), inner.closing)
        };
        if let Some(job) = finished {
            let _ = app.emit("job", job);
        }
        let _ = app.emit("status", status);
        if closing {
            state.lock().worker = false;
            app.exit(0);
            return;
        }
    }
}

#[tauri::command]
fn cancel_current(state: State<'_, AppState>) {
    if state.lock().worker {
        state.control.cancel();
    }
}

#[tauri::command]
async fn choose_folder(app: AppHandle) -> Result<Option<String>, String> {
    let start = app.state::<AppState>().lock().output.clone();
    let picker = app.clone();
    let picked = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = picker.dialog().file().set_title("Chọn thư mục lưu");
        if start.is_dir() {
            dialog = dialog.set_directory(&start);
        }
        dialog.blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let state = app.state::<AppState>();
    state.lock().output = path.clone();
    if let Err(e) = settings::save_output(&state.paths.config, &path) {
        let _ = app.emit("log", format!("Không lưu được cấu hình: {e}"));
    }
    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn open_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let output = state.lock().output.clone();
    std::fs::create_dir_all(&output).map_err(|e| format!("Không tạo được thư mục: {e}"))?;
    app.opener()
        .open_path(output.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| format!("Không mở được thư mục: {e}"))
}

#[tauri::command]
fn update_tools(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut inner = state.lock();
        if inner.worker {
            return Err("Đang tải video. Cập nhật khi hàng đợi trống.".into());
        }
        if inner.updating {
            return Err("Đang cập nhật công cụ.".into());
        }
        inner.updating = true;
        let _ = app.emit("busy", busy(&inner));
    }
    let _ = app.emit("status", "Đang cập nhật công cụ từ upstream…");
    let worker_app = app.clone();
    std::thread::spawn(move || {
        let state = worker_app.state::<AppState>();
        let log = |line: String| {
            let _ = worker_app.emit("log", line);
        };
        let result = tools::install_tools(&state.paths.bin, false, &log);
        if let Err(e) = &result {
            log(e.clone());
        }
        let b = {
            let mut inner = state.lock();
            inner.updating = false;
            busy(&inner)
        };
        let _ = worker_app.emit("busy", b);
        let _ = worker_app.emit("tools", engine::missing_tools(&state.paths.bin));
        let _ = worker_app.emit("status", if result.is_ok() { "Cập nhật thành công" } else { "Cập nhật lỗi. Xem nhật ký." });
    });
    Ok(())
}

fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle().clone();
    let state = app.state::<AppState>();
    let (updating, working, closing) = {
        let inner = state.lock();
        (inner.updating, inner.worker, inner.closing)
    };
    if updating {
        api.prevent_close();
        let _ = app.emit("status", "Vui lòng chờ cập nhật kết thúc.");
        return;
    }
    if closing {
        api.prevent_close();
        return;
    }
    if !working {
        return;
    }
    api.prevent_close();
    let confirm_app = app.clone();
    app.dialog()
        .message("Video đang tải sẽ bị hủy. Phần đã tải (.part) có thể còn lại trong thư mục lưu.")
        .title("Hủy tải và thoát?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Hủy tải và thoát".into(), "Tiếp tục tải".into()))
        .show(move |confirmed| {
            if !confirmed {
                return;
            }
            let state = confirm_app.state::<AppState>();
            let still_working = {
                let mut inner = state.lock();
                inner.closing = true;
                inner.worker
            };
            if still_working {
                state.control.cancel();
            } else {
                confirm_app.exit(0);
            }
        });
}

fn main() {
    let paths = Paths::detect();
    let output = settings::load_output(&paths.config).unwrap_or_else(|| paths.default_output.clone());
    let state = AppState {
        inner: Mutex::new(Inner {
            queue: VecDeque::new(),
            jobs: Vec::new(),
            worker: false,
            updating: false,
            closing: false,
            output,
            next_id: 0,
        }),
        control: Control::new(),
        paths,
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![snapshot, enqueue, cancel_current, choose_folder, open_folder, update_tools])
        .on_window_event(on_window_event)
        .run(tauri::generate_context!())
        .expect("không khởi động được TVideo Downloader");
}
