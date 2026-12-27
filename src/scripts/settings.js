import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWindow } from "@tauri-apps/api/window";

const slotsEl = document.getElementById("slots");
const hotkeyEl = document.getElementById("hotkey");
const positionEl = document.getElementById("position");
const themeEl = document.getElementById("theme");
const autostartEl = document.getElementById("autostart");
const saveBtn = document.getElementById("save");
const closeBtn = document.getElementById("close");
const saveStatus = document.getElementById("save-status");
const hotkeyNote = document.getElementById("hotkey-note");
const pickerEl = document.getElementById("app-picker");
const appSearchEl = document.getElementById("app-search");
const appListEl = document.getElementById("app-list");

let config;
let hotkeyBackend = "native";
let uiReady = false;
let pickerSlot = null;
let appsCache = null;

function applyTheme(theme) {
  if (theme === "system") {
    const dark = matchMedia("(prefers-color-scheme: dark)").matches;
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  } else {
    document.documentElement.dataset.theme = theme;
  }
}

function slotName(slot) {
  return slot.name || "";
}

function renderSlots() {
  slotsEl.innerHTML = "";
  for (const slot of config.slots) {
    const row = document.createElement("div");
    row.className = "slot-row";
    row.innerHTML = `
      <span class="idx">${slot.id}</span>
      <input type="text" data-field="name" placeholder="Name" />
      <div class="actions">
        <button class="small" data-act="browse">Browse…</button>
        <button class="small" data-act="apps">Apps…</button>
        <button class="small" data-act="clear">Clear</button>
      </div>
      <div class="path"></div>`;
    const nameInput = row.querySelector('[data-field="name"]');
    nameInput.value = slotName(slot);
    nameInput.addEventListener("input", () => (slot.name = nameInput.value || null));
    row.querySelector('[data-act="browse"]').addEventListener("click", () => browse(slot));
    row.querySelector('[data-act="apps"]').addEventListener("click", () => openPicker(slot));
    row.querySelector('[data-act="clear"]').addEventListener("click", () => {
      slot.exec_path = null;
      slot.args = [];
      slot.name = null;
      slot.desktop_file = null;
      renderSlots();
    });
    updatePath(row, slot);
    slotsEl.appendChild(row);
  }
}

function updatePath(row, slot) {
  row.querySelector(".path").textContent = slot.exec_path || "No program selected";
}

async function browse(slot) {
  let selected;
  try {
    selected = await open({
      multiple: false,
      directory: false,
      title: `Choose program for slot ${slot.id}`,
    });
  } catch (e) {
    saveStatus.textContent = String(e);
    return;
  }
  if (!selected) return;
  slot.exec_path = selected;
  slot.desktop_file = /\.desktop$/i.test(selected) ? selected : null;
  if (!slot.name) {
    const base = selected.split(/[\\/]/).pop() || "";
    slot.name = base.replace(/\.(exe|desktop|AppImage)$/i, "") || null;
  }
  renderSlots();
}

// ---- Installed apps picker ----

async function openPicker(slot) {
  pickerSlot = slot;
  pickerEl.classList.remove("hidden");
  appSearchEl.value = "";
  appSearchEl.focus();
  if (appsCache === null) {
    appListEl.innerHTML = '<div class="app-empty">Loading…</div>';
    try {
      appsCache = await invoke("list_apps");
    } catch (e) {
      appsCache = [];
      saveStatus.textContent = String(e);
    }
  }
  renderAppList("");
}

function closePicker() {
  pickerEl.classList.add("hidden");
  pickerSlot = null;
}

function renderAppList(filter) {
  const q = filter.trim().toLowerCase();
  const apps = (appsCache || []).filter(
    (a) => !q || a.name.toLowerCase().includes(q) || a.exec_path.toLowerCase().includes(q)
  );
  appListEl.innerHTML = "";
  if (!apps.length) {
    appListEl.innerHTML = '<div class="app-empty">No apps found</div>';
    return;
  }
  for (const app of apps.slice(0, 500)) {
    const item = document.createElement("button");
    item.className = "app-item";
    item.innerHTML = `<span class="app-name"></span><span class="app-path"></span>`;
    item.querySelector(".app-name").textContent = app.name;
    item.querySelector(".app-path").textContent = app.exec_path;
    item.addEventListener("click", () => {
      if (pickerSlot) {
        pickerSlot.exec_path = app.exec_path;
        pickerSlot.args = app.args || [];
        pickerSlot.desktop_file = app.desktop_file || null;
        if (!pickerSlot.name) pickerSlot.name = app.name;
        renderSlots();
      }
      closePicker();
    });
    appListEl.appendChild(item);
  }
}

appSearchEl.addEventListener("input", () => renderAppList(appSearchEl.value));
document.getElementById("app-picker-close").addEventListener("click", closePicker);
pickerEl.addEventListener("click", (e) => {
  if (e.target === pickerEl) closePicker();
});

// ---- Hotkey recorder ----

const KEY_NAMES = {
  " ": "Space",
  Escape: "Escape",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  Delete: "Delete",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
};

function formatAccelerator(e) {
  const parts = [];
  if (e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  let key = e.key;
  if (KEY_NAMES[key]) key = KEY_NAMES[key];
  else if (key.length === 1) key = key.toUpperCase();
  else if (/^F\d{1,2}$/.test(key)) key = key; // F1..F24 already fine
  else return null;
  parts.push(key);
  return parts.join("+");
}

hotkeyEl.addEventListener("keydown", (e) => {
  e.preventDefault();
  const accel = formatAccelerator(e);
  if (accel) hotkeyEl.value = accel;
});

hotkeyEl.addEventListener("blur", () => {
  if (!hotkeyEl.value) hotkeyEl.value = config.hotkey;
});

// ---- Save / close ----

saveBtn.addEventListener("click", async () => {
  saveStatus.textContent = "Saving…";
  let note = "";
  try {
    if (hotkeyBackend === "velocityos_command" && hotkeyEl.value) {
      // On VelocityOS the compositor owns keybindings; (re)install the binding
      // that runs `quick-launcher --toggle`. Idempotent, so run on every save.
      note = await invoke("install_compositor_hotkey", { accel: hotkeyEl.value });
      config.hotkey = hotkeyEl.value;
    } else if (hotkeyEl.value && hotkeyEl.value !== config.hotkey) {
      await invoke("set_hotkey", { accel: hotkeyEl.value });
      config.hotkey = hotkeyEl.value;
    }
    await invoke("save_config", { cfg: config });
    saveStatus.textContent = note ? `Saved. ${note}` : "Saved";
    setTimeout(() => (saveStatus.textContent = ""), 6000);
  } catch (e) {
    saveStatus.textContent = String(e);
  }
});

closeBtn.addEventListener("click", () => invoke("hide_win", { win: "settings" }));

// Highlight a slot when the settings window is focused after being opened
// from an empty overlay cell. Polling on focus (instead of a one-shot event)
// cannot miss the signal even if the page was still loading.
function focusSlot(id) {
  const input = slotsEl.querySelectorAll('[data-field="name"]')[id - 1];
  input?.focus();
  input?.closest(".slot-row")?.scrollIntoView({ block: "center" });
}

async function consumePendingSlot() {
  try {
    const slotId = await invoke("take_pending_slot");
    if (slotId) focusSlot(slotId);
  } catch {
    /* pending slot is best-effort */
  }
}

async function consumePendingNotice() {
  try {
    const notice = await invoke("take_pending_notice");
    if (notice) {
      hotkeyNote.textContent = notice;
      hotkeyNote.hidden = false;
    }
  } catch {
    /* pending notice is best-effort */
  }
}

getCurrentWindow().onFocusChanged(({ payload: focused }) => {
  // Skip until init() has rendered the slot rows, otherwise focusSlot would
  // find no inputs while take_pending_slot already cleared the value.
  if (focused && uiReady) {
    consumePendingSlot();
    consumePendingNotice();
  }
});

async function init() {
  config = await invoke("get_config");
  applyTheme(config.theme);
  renderSlots();

  hotkeyEl.value = config.hotkey;
  hotkeyBackend = await invoke("get_hotkey_status");
  if (hotkeyBackend === "velocityos_command") {
    hotkeyNote.textContent =
      "VelocityOS: the compositor owns shortcuts. Saving writes a binding that runs this app with --toggle.";
    hotkeyNote.hidden = false;
  } else if (hotkeyBackend === "unavailable") {
    hotkeyNote.textContent =
      "This Wayland session cannot deliver global hotkeys to apps.";
    hotkeyNote.hidden = false;
  }
  positionEl.value = config.position;
  themeEl.value = config.theme;
  themeEl.addEventListener("change", () => applyTheme(themeEl.value));
  positionEl.addEventListener("change", () => (config.position = positionEl.value));
  themeEl.addEventListener("change", () => (config.theme = themeEl.value));

  autostartEl.checked = await invoke("get_autostart");
  autostartEl.addEventListener("change", async () => {
    try {
      await invoke("set_autostart", { enabled: autostartEl.checked });
    } catch (e) {
      saveStatus.textContent = String(e);
      autostartEl.checked = !autostartEl.checked;
    }
  });

  uiReady = true;
  // Covers the case where the window was focused while init() was still running.
  consumePendingSlot();
  consumePendingNotice();
}

init();
