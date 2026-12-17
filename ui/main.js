"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (id) => document.getElementById(id);
const el = {
  form: $("add-form"), url: $("url"), quality: $("quality"), authorized: $("authorized"),
  add: $("add"), choose: $("choose"), folder: $("folder"), update: $("update"),
  status: $("status"), bar: $("bar"), barFill: $("bar-fill"), barText: $("bar-text"),
  cancel: $("cancel"), open: $("open"), jobs: $("jobs"), empty: $("empty"), log: $("log"),
  version: $("version"),
};

const LOG_LIMIT = 40000;
const LOG_TRIM = 10000;
const DONE = "Hoàn tất";
const TERMINAL = new Set([DONE, "Lỗi", "Đã hủy"]);
const rows = new Map();

function setStatus(text) {
  el.status.textContent = text;
}

function setProgress(percent, text) {
  const p = Math.max(0, Math.min(100, percent));
  el.barFill.style.transform = `scaleX(${p / 100})`;
  el.bar.setAttribute("aria-valuenow", String(Math.round(p)));
  el.bar.setAttribute("aria-valuetext", text);
  el.barText.textContent = text;
}

function appendLog(line) {
  const atBottom = el.log.parentElement.scrollHeight - el.log.parentElement.scrollTop - el.log.parentElement.clientHeight < 24;
  let text = el.log.textContent + line + "\n";
  if (text.length > LOG_LIMIT) {
    text = text.slice(LOG_TRIM);
  }
  el.log.textContent = text;
  if (atBottom) {
    el.log.parentElement.scrollTop = el.log.parentElement.scrollHeight;
  }
}

function showFolder(path) {
  el.folder.textContent = path;
  el.folder.parentElement.title = path;
}

function upsertJob(job) {
  let tr = rows.get(job.id);
  if (!tr) {
    tr = document.createElement("tr");
    for (let i = 0; i < 3; i += 1) {
      tr.appendChild(document.createElement("td"));
    }
    rows.set(job.id, tr);
    el.jobs.appendChild(tr);
    el.empty.hidden = true;
  }
  const [source, quality, state] = tr.children;
  source.textContent = job.url;
  source.title = job.url;
  quality.textContent = job.quality;
  state.textContent = job.state;
}

function onJobState(job) {
  upsertJob(job);
  if (job.state === "Đang tải") {
    setProgress(0, "Đang phân tích…");
  } else if (TERMINAL.has(job.state)) {
    setProgress(job.state === DONE ? 100 : Number(el.bar.getAttribute("aria-valuenow")), job.state);
  }
}

function applyBusy(busy) {
  el.cancel.disabled = !busy.active;
  el.update.disabled = busy.active || busy.updating;
  el.add.disabled = busy.updating;
}

function showMissing(missing) {
  if (missing.length > 0) {
    setStatus(`Thiếu công cụ: ${missing.join(", ")}. Chọn Cập nhật công cụ.`);
  }
}

async function call(command, args) {
  try {
    return await invoke(command, args);
  } catch (error) {
    setStatus(String(error));
    return undefined;
  }
}

el.form.addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    await invoke("enqueue", {
      url: el.url.value,
      height: Number(el.quality.value),
      authorized: el.authorized.checked,
    });
    el.url.value = "";
    el.authorized.checked = false;
    el.url.focus();
  } catch (error) {
    setStatus(String(error));
    (el.authorized.checked ? el.url : el.authorized).focus();
  }
});

el.choose.addEventListener("click", async () => {
  const path = await call("choose_folder");
  if (path) {
    showFolder(path);
  }
});

el.open.addEventListener("click", () => call("open_folder"));

el.cancel.addEventListener("click", () => {
  el.cancel.disabled = true;
  call("cancel_current");
});

el.update.addEventListener("click", () => {
  el.update.disabled = true;
  call("update_tools");
});

async function start() {
  await Promise.all([
    listen("job", (e) => onJobState(e.payload)),
    listen("progress", (e) => {
      const { percent, detail } = e.payload;
      setProgress(percent, `${percent.toFixed(1)}%${detail ? "  " + detail : ""}`);
    }),
    listen("log", (e) => appendLog(e.payload)),
    listen("status", (e) => setStatus(e.payload)),
    listen("busy", (e) => applyBusy(e.payload)),
    listen("tools", (e) => showMissing(e.payload)),
  ]);
  const snap = await call("snapshot");
  if (!snap) {
    return;
  }
  el.version.textContent = snap.version;
  showFolder(snap.output);
  snap.jobs.forEach(upsertJob);
  applyBusy(snap.busy);
  showMissing(snap.missing);
  el.url.focus();
}

start();
