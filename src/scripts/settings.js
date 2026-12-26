import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";

const slotsEl = document.getElementById("slots");
const hotkeyEl = document.getElementById("hotkey");
const positionEl = document.getElementById("position");
const themeEl = document.getElementById("theme");
const autostartEl = document.getElementById("autostart");
const saveBtn = document.getElementById("save");
const closeBtn = document.getElementById("close");
const saveStatus = document.getElementById("save-status");

let config;
let pendingSlot = null;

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
        <button class="small" data-act="clear">Clear</button>
      </div>
      <div class="path"></div>`;
    const nameInput = row.querySelector('[data-field="name"]');
    nameInput.value = slotName(slot);
    nameInput.addEventListener("input", () => (slot.name = nameInput.value || null));
    row.querySelector('[data-act="browse"]').addEventListener("click", () => browse(slot));
    row.querySelector('[data-act="clear"]').addEventListener("click", () => {
      slot.exec_path = null;
      slot.args = [];
      slot.name = null;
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
  if (!slot.name) {
    const base = selected.split(/[\\/]/).pop() || "";
    slot.name = base.replace(/\.(exe|desktop|AppImage)$/i, "") || null;
  }
  renderSlots();
}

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
  try {
    if (hotkeyEl.value && hotkeyEl.value !== config.hotkey) {
      await invoke("set_hotkey", { accel: hotkeyEl.value });
      config.hotkey = hotkeyEl.value;
    }
    await invoke("save_config", { cfg: config });
    saveStatus.textContent = "Saved";
    setTimeout(() => (saveStatus.textContent = ""), 2000);
  } catch (e) {
    saveStatus.textContent = String(e);
  }
});

closeBtn.addEventListener("click", () => invoke("hide_win", { win: "settings" }));

// Highlight a slot when opened from an empty overlay cell.
listen("open-slot", (e) => {
  pendingSlot = e.payload;
  const input = slotsEl.querySelectorAll('[data-field="name"]')[pendingSlot - 1];
  input?.focus();
  input?.closest(".slot-row")?.scrollIntoView({ block: "center" });
});

async function init() {
  config = await invoke("get_config");
  applyTheme(config.theme);
  renderSlots();

  hotkeyEl.value = config.hotkey;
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
}

init();
