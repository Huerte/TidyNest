// Small helpers every page uses.
import { android, bridge } from "./device.js";

const call = window.__TAURI__.core.invoke;

// Anything that takes a moment says so, or a slow device looks frozen. Left out: what answers
// at once, what has its own progress screen, and the Windows file choosers.
const QUIET = new Set(["index_status", "rescan", "can_undo", "pack_stop", "copies_stop", "pick_folder", "pick_files", "open_item", "open_recycle_bin", "open_link",
  "preview", "organize_items", "undo", "clean_check", "copies_check", "clean_items", "zip_paths", "zip_old", "unzip_file", "shrink_folder", "remove_originals", "old_things"]);
const SAYS = { list_dir: "Opening the folder…", find: "Searching…", dashboard: "Reading your files…", space_map: "Reading your files…",
  bin_list: "Opening the bin…", bin_restore: "Putting it back…", bin_empty: "Emptying the bin…" };
const running = new Map();

function showBusy() {
  const says = [...running.values()].at(-1);
  document.getElementById("busy").hidden = !says;
  if (says) document.getElementById("busy-text").textContent = says;
}

export async function invoke(command, args) {
  if (QUIET.has(command)) return call(command, args);
  const key = {};
  // Quick answers show nothing: a sign that only flashes is worse than none.
  const timer = setTimeout(() => { running.set(key, SAYS[command] ?? "Working…"); showBusy(); }, 300);
  try {
    return await call(command, args);
  } finally {
    clearTimeout(timer);
    running.delete(key);
    showBusy();
  }
}
export const listen = window.__TAURI__.event.listen;
export const $ = (id) => document.getElementById(id);

// Code points in the icon font that comes with Windows.
const ICONS = {
  home: 0xe80f, sort: 0xe8cb, folder: 0xe8b7, search: 0xe721, broom: 0xea99, settings: 0xe713, next: 0xe76c, clock: 0xe823,
  refresh: 0xe72c, picture: 0xeb9f, video: 0xe714, music: 0xe8d6, document: 0xe8a5, archive: 0xf012, unzip: 0xe838, shrink: 0xe73f,
  app: 0xe71d, other: 0xe712, system: 0xe7f8, globe: 0xe774, alert: 0xe7ba, download: 0xe896, code: 0xe943, copy: 0xe8c8,
  heavy: 0xeda2, bin: 0xe74d, list: 0xe8fd, grid: 0xf0e2, share: 0xe72d, rename: 0xe8ac, move: 0xe8de, check: 0xe73e, undo: 0xe7a7, menu: 0xe700, down: 0xe70d, open: 0xe8a7, question: 0xe897, stay: 0xe72e, back: 0xe72b,
};

const DRAWN = {"coffee":"M18 8h1a4 4 0 0 1 0 8h-1M2 8h16v9a4 4 0 0 1-4 4H6a4 4 0 0 1-4-4zM6 1v3M10 1v3M14 1v3","github":"M9 19c-5 1.5-5-2.5-7-3m14 6v-3.87a3.37 3.37 0 0 0-.94-2.61c3.14-.35 6.44-1.54 6.44-7A5.44 5.44 0 0 0 20 4.77 5.07 5.07 0 0 0 19.91 1S18.73.65 16 2.48a13.38 13.38 0 0 0-7 0C6.27.65 5.09 1 5.09 1A5.07 5.07 0 0 0 5 4.77a5.44 5.44 0 0 0-1.5 3.78c0 5.42 3.3 6.61 6.44 7A3.37 3.37 0 0 0 9 18.13V22"};
// Waited for here, because other files draw icons as soon as they load.
if (android) Object.assign(DRAWN, (await import("../phone/icons.js")).default);

export function icon(name) {
  // The Windows icon font has neither a cup nor the GitHub cat, so those two are drawn everywhere.
  if (!android && name !== "coffee" && name !== "github") return el("span", { className: "icon", "aria-hidden": "true" }, String.fromCodePoint(ICONS[name]));
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon drawn");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", DRAWN[name]);
  svg.append(path);
  return svg;
}

const unfolded = new Set();
/** The first few of a long list, and a button for the rest. `key` remembers that it was opened. */
export function fold(key, nodes, first = 3) {
  if (nodes.length <= first) return nodes;
  const more = el("button", { className: "button more" });
  const draw = () => {
    const all = unfolded.has(key);
    for (const node of nodes.slice(first)) node.hidden = !all;
    more.textContent = all ? "Show less" : `See ${nodes.length - first} more`;
    more.setAttribute("aria-expanded", all);
  };
  more.onclick = () => {
    unfolded.has(key) ? unfolded.delete(key) : unfolded.add(key);
    draw();
  };
  draw();
  return [...nodes, more];
}

/** A list of choices: [icon, title, note, what happens]. */
export function menu(...rows) {
  return el("div", { className: "menu" }, ...rows.map(([name, text, note, onclick]) =>
    el("button", { onclick }, icon(name), el("span", { className: "grow" }, el("b", {}, text), note && el("small", {}, note)), icon("next"))));
}

/** el("div", { className, onclick... }, ...children). File names are untrusted: strings always become plain text. */
export function el(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (key.startsWith("aria-") || key.startsWith("data-")) node.setAttribute(key, value);
    else node[key] = value;
  }
  node.append(...children.filter((c) => c !== null && c !== undefined && c !== false));
  return node;
}

export function button(text, onclick, { main, large, iconName } = {}) {
  return el("button", { className: `button${main ? " main" : ""}${large ? " large" : ""}`, onclick }, iconName && icon(iconName), text);
}

export function bytes(n) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1000 && i < units.length - 1) { n /= 1024; i++; }
  return `${n >= 100 || i < 2 ? Math.round(n) : n.toFixed(1)} ${units[i]}`;
}

export const count = (n, one, many) => `${n.toLocaleString()} ${n === 1 ? one : many}`;

export function ago(unix) {
  if (!unix) return "";
  const days = Math.floor((Date.now() / 1000 - unix) / 86400);
  if (days < 1) return "today";
  if (days < 2) return "yesterday";
  if (days < 31) return `${days} days ago`;
  if (days < 365) return count(Math.floor(days / 30.4), "month ago", "months ago");
  return count(Math.floor(days / 365), "year ago", "years ago");
}

let toastTimer;
export function toast(text) {
  $("toast").textContent = text;
  $("toast").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($("toast").hidden = true), 5000);
}

export function openItem(path, reveal) {
  if (!android) return invoke("open_item", { path, reveal }).catch((e) => toast(String(e)));
  // Android opens files, not folders-with-a-file-picked: show where it is instead.
  if (reveal) return toast(path.replace("/storage/emulated/0/", ""));
  const why = bridge?.open(path);
  if (why) toast(why);
}

/** The project page or the coffee page, in the browser. */
export function openLink(link) {
  if (android) return bridge?.link(link);
  return invoke("open_link", { link }).catch((e) => toast(String(e)));
}

/** The Recycle Bin window on Windows, our own page on a phone. */
export function openBin() {
  if (!android) return invoke("open_recycle_bin");
  go("bin");
}

// The pages passed through, so Back goes one step, and where each one was scrolled to.
const trail = [];
const scrolls = new Map();
export const here = () => document.querySelector("main:not([hidden])").id;
export const back = () => go(trail.pop() ?? "home", true);

/** Shows a page and marks where you are. Pages listen for "enter" to refresh themselves. */
export function go(page, returning) {
  const from = here();
  scrolls.set(from, $(from).scrollTop);
  if (page === "home") trail.length = 0;
  else if (!returning && from !== page) {
    const seen = trail.indexOf(page);
    if (seen < 0) trail.push(from);
    else trail.length = seen;
  }
  for (const main of document.querySelectorAll("main")) main.hidden = main.id !== page;
  // A page without a tab of its own (Zip, Settings and the bin on a phone) belongs to Home.
  const tabs = [...document.querySelectorAll("nav button")];
  const tab = tabs.some((b) => b.dataset.go === page) ? page : "home";
  for (const b of tabs) {
    if (b.dataset.go === tab) b.setAttribute("aria-current", "page");
    else b.removeAttribute("aria-current");
  }
  $(page).scrollTop = scrolls.get(page) ?? 0;
  $(page).dispatchEvent(new Event("enter"));
}

/** A new screen on the same page starts at the top. */
export function step(page) {
  scrolls.delete(page);
  $(page).scrollTop = 0;
}

export function title(text, sub) {
  return el("div", {}, el("h1", {}, text), sub && el("p", { className: "lead" }, sub));
}

/** One line with a turning circle, for a wait inside a page. */
export const loading = (text) => el("p", { className: "loading", role: "status" }, el("span", { className: "spinner small" }), text);

/** Grey rows where a list is about to appear. `says` is read out, not shown. */
export const skeleton = (says, rows = 3) => el("div", { className: "skeleton", role: "status", "aria-label": says },
  ...Array.from({ length: rows }, () => el("div", { className: "bone" }, el("i"), el("span"), el("b"))));

/** A whole page waiting for one job: the ring and what it is doing, side by side in the middle. */
export function waiting(text, onstop, { note, ring } = {}) {
  return el("div", { className: "wait" },
    el("div", { className: "wait-line" }, ring ?? el("div", { className: "spinner" }),
      el("div", {}, el("h2", { role: "status" }, text), note ?? el("p", { className: "dim" }, "Please wait a moment."))),
    onstop && button("Stop", onstop));
}

/** Asks before anything that cannot be undone. Cancel has the focus, so Enter never removes things by accident. */
export function confirm(question, lines, yes) {
  const box = $("confirm");
  return new Promise((resolve) => {
    const answer = (value) => { box.onclose = null; box.close(); resolve(value); };
    const cancel = button("Cancel", () => answer(false));
    box.replaceChildren(
      el("h2", {}, question),
      ...lines.map(([name, big, small]) => el("div", { className: "row" }, icon(name), el("div", { className: "grow" }, el("b", {}, big), el("span", { className: "dim" }, small)))),
      el("div", { className: "buttons" }, cancel, button(yes, () => answer(true), { main: true })),
    );
    box.onclose = () => resolve(false);
    box.showModal();
    cancel.focus();
  });
}

export function failures(list) {
  if (!list.length) return null;
  return el("details", { className: "fails" },
    el("summary", {}, count(list.length, "item was left alone", "items were left alone")),
    ...list.slice(0, 100).map(([name, why]) => el("div", { className: "row" }, el("div", { className: "grow" }, el("b", {}, name), el("small", {}, why)))));
}
