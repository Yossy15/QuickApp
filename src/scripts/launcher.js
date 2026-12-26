import { invoke } from "@tauri-apps/api/core";

const grid = document.getElementById("grid");
const status = document.getElementById("status");

let config;
let statusTimer;

function showStatus(msg) {
  status.textContent = msg;
  clearTimeout(statusTimer);
  statusTimer = setTimeout(() => (status.textContent = ""), 2500);
}

function slotName(slot) {
  if (slot.name) return slot.name;
  const p = slot.exec_path || "";
  const base = p.split(/[\\/]/).pop() || "";
  return base.replace(/\.(exe|desktop|AppImage)$/i, "") || "Program";
}

function render() {
  grid.innerHTML = "";
  for (const slot of config.slots) {
    const btn = document.createElement("button");
    btn.className = "cell" + (slot.exec_path ? "" : " empty");
    btn.innerHTML = slot.exec_path
      ? `<span class="num">${slot.id}</span><span class="name"></span>`
      : `<span class="num">${slot.id}</span><span>×</span>`;
    if (slot.exec_path) {
      btn.querySelector(".name").textContent = slotName(slot);
      btn.title = slot.exec_path;
    }
    btn.addEventListener("click", () => onSlot(slot));
    grid.appendChild(btn);
  }
}

async function onSlot(slot) {
  if (slot.exec_path) {
    try {
      await invoke("launch_app", { id: slot.id });
    } catch (e) {
      showStatus(String(e));
    }
  } else {
    await invoke("open_settings", { slot: slot.id });
  }
}

function onKeydown(e) {
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  if (e.key >= "1" && e.key <= "6") {
    const slot = config.slots.find((s) => s.id === Number(e.key));
    if (slot?.exec_path) onSlot(slot);
  } else if (e.key === "Escape") {
    invoke("hide_win", { win: "main" });
  }
}

async function init() {
  config = await invoke("get_config");
  applyTheme(config.theme);
  render();
  window.addEventListener("keydown", onKeydown);
}

function applyTheme(theme) {
  if (theme === "system") {
    const dark = matchMedia("(prefers-color-scheme: dark)").matches;
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  } else {
    document.documentElement.dataset.theme = theme;
  }
}

init();
