"""GTK3 desktop UI, designed for Cinnamon; all I/O runs off the GUI thread."""
import json
import os
import subprocess
import sys
import threading
from collections import deque
from pathlib import Path

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, GLib, Gdk
from . import __version__
from .paths import BIN, CONFIG, OUTPUT
from .engine import QUALITIES, make_command, parse_line, launch, stop_group, video_height, resize_command

CSS = b"""
window { background: #171b22; color: #e9edf4; }
label { color: #e9edf4; }
entry, combobox button, button { border-radius: 8px; padding: 7px; }
button.suggested-action { background: #e9ba56; color: #20242b; border-color: #e9ba56; }
.card { background: #222832; border-radius: 12px; padding: 14px; }
.heading { font-size: 23px; font-weight: bold; }
.subtle { color: #aab5c5; font-size: 12px; }
progressbar progress { background-color: #e9ba56; }
"""

class Window(Gtk.Window):
    def __init__(self):
        super().__init__(title=f"TVideo Downloader {__version__}")
        self.set_default_size(700, 640)
        self.set_border_width(22)
        self.queue = deque()
        self.active = None
        self.proc = None
        self.cancelled = False
        self.updating = False
        self.closing = False
        self.output = OUTPUT
        try:
            self.output = Path(json.loads((CONFIG / "settings.json").read_text())["output"]).expanduser()
        except (OSError, ValueError, KeyError, TypeError):
            pass
        self.connect("delete-event", self.on_close)
        provider = Gtk.CssProvider()
        provider.load_from_data(CSS)
        Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=15)
        self.add(root)
        header = Gtk.Box(spacing=10)
        title = Gtk.Label(label="TVideo Downloader", xalign=0)
        title.get_style_context().add_class("heading")
        header.pack_start(title, True, True, 0)
        self.update_button = Gtk.Button(label="Cập nhật công cụ")
        self.update_button.connect("clicked", self.update_tools)
        header.pack_end(self.update_button, False, False, 0)
        root.pack_start(header, False, False, 0)
        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        panel.get_style_context().add_class("card")
        root.pack_start(panel, False, False, 0)
        panel.pack_start(Gtk.Label(label="Đường dẫn video", xalign=0), False, False, 0)
        self.url = Gtk.Entry(placeholder_text="https://…")
        self.url.connect("activate", self.enqueue)
        panel.pack_start(self.url, False, False, 0)
        row = Gtk.Box(spacing=10)
        row.pack_start(Gtk.Label(label="Tối đa", xalign=0), False, False, 0)
        self.quality = Gtk.ComboBoxText()
        for height in QUALITIES:
            self.quality.append_text(f"{height}p")
        self.quality.set_active(3)
        row.pack_start(self.quality, False, False, 0)
        row.pack_start(Gtk.Label(label="MP4", xalign=0), False, False, 0)
        self.folder_button = Gtk.Button(label="Chọn thư mục")
        self.folder_button.connect("clicked", self.choose_folder)
        row.pack_end(self.folder_button, False, False, 0)
        panel.pack_start(row, False, False, 0)
        self.folder = Gtk.Label(label=str(self.output), xalign=0)
        self.folder.set_ellipsize(3)
        self.folder.get_style_context().add_class("subtle")
        panel.pack_start(self.folder, False, False, 0)
        self.authorized = Gtk.CheckButton(label="Tôi có quyền tải nội dung này.")
        panel.pack_start(self.authorized, False, False, 0)
        self.add_button = Gtk.Button(label="Thêm vào hàng đợi")
        self.add_button.get_style_context().add_class("suggested-action")
        self.add_button.connect("clicked", self.enqueue)
        panel.pack_start(self.add_button, False, False, 0)
        self.status = Gtk.Label(label="Sẵn sàng", xalign=0)
        self.status.set_line_wrap(True)
        root.pack_start(self.status, False, False, 0)
        self.bar = Gtk.ProgressBar(show_text=True)
        root.pack_start(self.bar, False, False, 0)
        controls = Gtk.Box(spacing=9)
        self.cancel = Gtk.Button(label="Hủy tác vụ hiện tại")
        self.cancel.set_sensitive(False)
        self.cancel.connect("clicked", self.cancel_job)
        controls.pack_start(self.cancel, False, False, 0)
        open_folder = Gtk.Button(label="Mở thư mục video")
        open_folder.connect("clicked", self.open_folder)
        controls.pack_end(open_folder, False, False, 0)
        root.pack_start(controls, False, False, 0)
        self.model = Gtk.ListStore(str, str, str)
        tree = Gtk.TreeView(model=self.model)
        for idx, heading in enumerate(("Nguồn", "Chất lượng", "Trạng thái")):
            renderer = Gtk.CellRendererText()
            renderer.set_property("ellipsize", 3)
            col = Gtk.TreeViewColumn(heading, renderer, text=idx)
            col.set_resizable(True)
            if idx == 0:
                col.set_expand(True)
            tree.append_column(col)
        scroll = Gtk.ScrolledWindow()
        scroll.set_min_content_height(130)
        scroll.add(tree)
        root.pack_start(scroll, True, True, 0)
        self.log = Gtk.TextView(editable=False, cursor_visible=False, monospace=True)
        self.log.set_wrap_mode(Gtk.WrapMode.CHAR)
        log_scroll = Gtk.ScrolledWindow()
        log_scroll.set_min_content_height(105)
        log_scroll.add(self.log)
        root.pack_start(log_scroll, True, True, 0)
        missing = [n for n in ("yt-dlp", "ffmpeg", "ffprobe", "deno") if not os.access(BIN / n, os.X_OK)]
        if missing:
            self.status.set_text("Thiếu công cụ: " + ", ".join(missing) + ". Chọn Cập nhật công cụ.")

    def append_log(self, line):
        buf = self.log.get_buffer()
        buf.insert(buf.get_end_iter(), line + "\n")
        if buf.get_char_count() > 40000:
            buf.delete(buf.get_start_iter(), buf.get_iter_at_offset(10000))
        self.log.scroll_to_iter(buf.get_end_iter(), 0, False, 0, 0)
        return False

    def choose_folder(self, *_):
        dialog = Gtk.FileChooserDialog(title="Chọn thư mục lưu", parent=self, action=Gtk.FileChooserAction.SELECT_FOLDER)
        dialog.add_buttons("Hủy", Gtk.ResponseType.CANCEL, "Chọn", Gtk.ResponseType.OK)
        if self.output.exists():
            dialog.set_current_folder(str(self.output))
        if dialog.run() == Gtk.ResponseType.OK:
            self.output = Path(dialog.get_filename())
            self.folder.set_text(str(self.output))
            try:
                CONFIG.mkdir(parents=True, exist_ok=True)
                tmp = CONFIG / "settings.tmp"
                tmp.write_text(json.dumps({"output": str(self.output)}))
                tmp.replace(CONFIG / "settings.json")
            except OSError as exc:
                self.append_log(str(exc))
        dialog.destroy()

    def open_folder(self, *_):
        try:
            self.output.mkdir(parents=True, exist_ok=True)
            subprocess.Popen(["xdg-open", str(self.output)])
        except OSError as exc:
            self.status.set_text(str(exc))

    def enqueue(self, *_):
        if self.updating or self.closing:
            return
        if not self.authorized.get_active():
            self.status.set_text("Hãy xác nhận bạn có quyền tải nội dung.")
            return
        url = self.url.get_text()
        height = QUALITIES[self.quality.get_active()]
        try:
            command = make_command(url, height, self.output, BIN)
            self.output.mkdir(parents=True, exist_ok=True)
        except (ValueError, RuntimeError, OSError) as exc:
            self.status.set_text(str(exc))
            return
        iterator = self.model.append([url, f"{height}p", "Đang chờ"])
        self.queue.append((iterator, command, height))
        self.url.set_text("")
        self.authorized.set_active(False)
        self.next_job()

    def next_job(self):
        if self.active is not None or not self.queue or self.closing:
            return
        self.active, command, height = self.queue.popleft()
        self.cancelled = False
        self.model[self.active][2] = "Đang tải"
        self.bar.set_fraction(0)
        self.bar.set_text("Đang phân tích…")
        self.cancel.set_sensitive(True)
        self.update_button.set_sensitive(False)
        self.status.set_text("Đang xử lý video…")
        threading.Thread(target=self.worker, args=(command, height), daemon=True).start()

    def worker(self, command, height):
        output = ""
        error = ""
        proc = None
        try:
            proc = launch(command)
            self.proc = proc
            if self.cancelled:
                stop_group(proc)
            for line in proc.stdout:
                event = parse_line(line)
                if event[0] == "progress":
                    GLib.idle_add(self.progress, event[1], event[2])
                elif event[0] == "output":
                    output = event[1]
                elif event[1]:
                    error = event[1]
                    GLib.idle_add(self.append_log, error)
            if proc.wait() != 0 or not output or not Path(output).is_file():
                raise RuntimeError(error or "Chưa nhận được file đầu ra.")
            if self.cancelled:
                raise RuntimeError("Đã hủy")
            if video_height(output, BIN) > height:
                GLib.idle_add(self.append_log, f"Đang giảm độ phân giải về {height}p…")
                resize, temporary = resize_command(output, height, BIN)
                try:
                    proc = launch(resize)
                    self.proc = proc
                    if self.cancelled:
                        stop_group(proc)
                    for line in proc.stdout:
                        GLib.idle_add(self.append_log, line.rstrip())
                    if proc.wait() != 0 or self.cancelled or video_height(temporary, BIN) > height:
                        raise RuntimeError("Không thể giới hạn độ phân giải. File nguồn vẫn được giữ lại.")
                    temporary.replace(output)
                finally:
                    temporary.unlink(missing_ok=True)
        except (OSError, RuntimeError, subprocess.SubprocessError, ValueError, KeyError, IndexError) as exc:
            result = (False, str(exc))
        else:
            result = (True, output)
        finally:
            if proc is not None and proc.poll() is None:
                stop_group(proc)
                proc.wait()
            self.proc = None
        GLib.idle_add(self.finish, *result)

    def progress(self, percent, detail):
        self.bar.set_fraction(percent / 100)
        self.bar.set_text(f"{percent:.1f}%  {detail}")
        return False

    def finish(self, ok, detail):
        state = "Đã hủy" if self.cancelled else ("Hoàn tất" if ok else "Lỗi")
        self.model[self.active][2] = state
        self.status.set_text(state + (": " + detail if not self.cancelled else ""))
        if ok and not self.cancelled:
            self.bar.set_fraction(1)
        self.bar.set_text(state)
        self.active = None
        self.cancel.set_sensitive(False)
        self.update_button.set_sensitive(True)
        if self.closing:
            Gtk.main_quit()
        else:
            self.next_job()
        return False

    def cancel_job(self, *_):
        self.cancelled = True
        self.cancel.set_sensitive(False)
        if self.proc is not None:
            stop_group(self.proc)

    def update_tools(self, *_):
        if self.active is not None or self.updating:
            return
        self.updating = True
        self.update_button.set_sensitive(False)
        self.add_button.set_sensitive(False)
        self.status.set_text("Đang cập nhật công cụ từ upstream…")
        def run():
            try:
                p = launch([sys.executable, "-m", "tvideo.tools"])
                for line in p.stdout:
                    GLib.idle_add(self.append_log, line.rstrip())
                ok = p.wait() == 0
            except OSError as exc:
                GLib.idle_add(self.append_log, str(exc))
                ok = False
            GLib.idle_add(done, ok)
        def done(ok):
            self.updating = False
            self.status.set_text("Cập nhật thành công" if ok else "Cập nhật lỗi. Xem nhật ký.")
            self.add_button.set_sensitive(True)
            self.update_button.set_sensitive(True)
            return False
        threading.Thread(target=run, daemon=True).start()

    def on_close(self, *_):
        if self.updating:
            self.status.set_text("Vui lòng chờ cập nhật kết thúc.")
            return True
        if self.active is not None:
            dialog = Gtk.MessageDialog(transient_for=self, modal=True, message_type=Gtk.MessageType.QUESTION,
                                       buttons=Gtk.ButtonsType.YES_NO, text="Hủy tải và thoát ứng dụng?")
            answer = dialog.run()
            dialog.destroy()
            if answer == Gtk.ResponseType.YES:
                self.closing = True
                self.cancel_job()
            return True
        Gtk.main_quit()
        return False

def main():
    if not Gtk.init_check()[0]:
        print("Không tìm thấy phiên desktop GTK.", file=sys.stderr)
        return 1
    window = Window()
    window.show_all()
    Gtk.main()
    return 0
