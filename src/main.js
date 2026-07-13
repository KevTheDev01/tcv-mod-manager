const { invoke } = window.__TAURI__.core;

const TABS = [
  { key: "all", label: "All" },
  { key: "voice", label: "Voice & Dub" },
  { key: "players", label: "Players" },
  { key: "studios", label: "Studios" },
  { key: "judges", label: "Judges" },
  { key: "menus", label: "Menus" },
  { key: "hosts", label: "Hosts" },
  { key: "chatter", label: "Chatter" },
];

let page = 1;
let total = 0;
let allMods = [];
let installed = new Set();
let activeTab = "all";
let loading = false;

const grid = document.getElementById("grid");
const statusEl = document.getElementById("status");
const searchEl = document.getElementById("search");
const refreshBtn = document.getElementById("refresh");
const playBtn = document.getElementById("play");
const tabsEl = document.getElementById("tabs");
const countEl = document.getElementById("count");

function modType(cat) {
  const c = (cat || "").toLowerCase();
  if (c.includes("player") || c.includes("contestant")) return "players";
  if (c.includes("studio")) return "studios";
  if (c.includes("judge")) return "judges";
  if (c.includes("menu")) return "menus";
  if (c.includes("host")) return "hosts";
  if (c.includes("chatter")) return "chatter";
  return "voice";
}

async function init() {
  try {
    const info = await invoke("get_game_path");
    statusEl.textContent = `Game found (${info.packs.length} pack folders)`;
    statusEl.className = "status ok";
  } catch (e) {
    statusEl.textContent = e;
    statusEl.className = "status bad";
  }
  try {
    installed = new Set(await invoke("list_installed"));
  } catch (e) {}
  renderTabs();
  loadAll(true);
}

async function loadAll(reset) {
  if (loading) return;
  loading = true;
  if (reset) {
    page = 1;
    total = 0;
    allMods = [];
    render();
  }
  do {
    let res;
    try {
      res = await invoke("list_mods", { page });
    } catch (e) {
      statusEl.textContent = e;
      statusEl.className = "status bad";
      break;
    }
    total = res.total;
    if (!res.mods.length) break;
    allMods = allMods.concat(res.mods);
    page += 1;
    render();
    updateCount();
    await new Promise((r) => setTimeout(r, 120));
  } while (allMods.length < total);
  loading = false;
  updateCount();
  render();
}

function updateCount() {
  countEl.textContent = loading
    ? `Loading mods... ${allMods.length} of ${total}`
    : `${allMods.length} mods loaded`;
}

function renderTabs() {
  tabsEl.innerHTML = "";
  for (const t of TABS) {
    const b = document.createElement("button");
    b.className = "tab" + (t.key === activeTab ? " active" : "");
    b.textContent = t.label;
    b.addEventListener("click", () => {
      activeTab = t.key;
      renderTabs();
      render();
    });
    tabsEl.appendChild(b);
  }
}

function render() {
  const q = searchEl.value.trim().toLowerCase();
  let list = allMods;
  if (activeTab !== "all") {
    list = list.filter((m) => modType(m.category) === activeTab);
  }
  if (q) {
    list = list.filter(
      (m) =>
        m.name.toLowerCase().includes(q) || m.author.toLowerCase().includes(q)
    );
  }
  grid.innerHTML = "";
  if (list.length === 0) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = loading
      ? "Loading mods..."
      : "Nothing here. Try another tab or clear the search.";
    grid.appendChild(empty);
    return;
  }
  for (const m of list) grid.appendChild(card(m));
}

function card(m) {
  const el = document.createElement("div");
  el.className = "card";
  const thumb = m.thumb
    ? `<img src="${m.thumb}" loading="lazy" />`
    : `<div class="noimg">No image</div>`;
  const done = installed.has(m.id);
  el.innerHTML = `
    <div class="thumb">${thumb}</div>
    <div class="meta">
      <div class="name" title="${m.name}">${m.name}</div>
      <div class="sub">${m.category || "Mod"} · ${m.author}</div>
    </div>
    <button class="install ${done ? "done" : ""}">${done ? "Uninstall" : "Install"}</button>
  `;
  el.querySelector("button").addEventListener("click", (ev) =>
    toggle(m, ev.currentTarget)
  );
  return el;
}

async function toggle(m, btn) {
  btn.disabled = true;
  const wasDone = installed.has(m.id);
  btn.textContent = wasDone ? "Removing..." : "Installing...";
  try {
    if (wasDone) {
      await invoke("uninstall_mod", { id: m.id });
      installed.delete(m.id);
    } else {
      await invoke("install_mod", { id: m.id, name: m.name, category: m.category });
      installed.add(m.id);
      showToast("Mod Installed Successfully!");
    }
  } catch (e) {
    alert(e);
  }
  const done = installed.has(m.id);
  btn.className = "install " + (done ? "done" : "");
  btn.textContent = done ? "Uninstall" : "Install";
  btn.disabled = false;
}

async function launchGame() {
  playBtn.disabled = true;
  try {
    await invoke("launch_game");
  } catch (e) {
    if (e && e !== "No file selected") alert(e);
  }
  playBtn.disabled = false;
}

function showToast(message, ms = 3000) {
  const wrap = document.getElementById("toasts");
  const t = document.createElement("div");
  t.className = "toast";
  t.innerHTML = `
    <svg class="check" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>
    <div class="msg"></div>
    <div class="bar"></div>
  `;
  t.querySelector(".msg").textContent = message;
  wrap.appendChild(t);
  t.querySelector(".bar").style.animationDuration = ms + "ms";
  setTimeout(() => {
    t.classList.add("out");
    setTimeout(() => t.remove(), 300);
  }, ms);
}

searchEl.addEventListener("input", render);
refreshBtn.addEventListener("click", async () => {
  try {
    installed = new Set(await invoke("list_installed"));
  } catch (e) {}
  loadAll(true);
});
playBtn.addEventListener("click", launchGame);

init();