// Your files: browse, search, look at, rename, move and delete.
import { $, ago, bytes, button, confirm, count, el, go, icon, invoke, openBin, openItem, skeleton, step, toast } from "./dom.js";
import { fileIcon } from "./kinds.js";
import { android, bridge, BIN, shown } from "./device.js";
import { pickFolder } from "./picker.js";
import { thumbnail } from "./thumbs.js";
import * as pack from "./pack.js";

const ARCHIVE = /\.(zip|7z|tar|tgz|tar\.gz|tar\.bz2|tar\.xz)$/i;
const VIEWS = [["list", "List"], ["compact", "Compact"], ["grid", "Grid"]];

// Where you are. null is the first screen, with the kinds of files to choose from.
let place = null;
const trail = [];
let items = [];
const picked = new Map(); // path -> item
let selecting = false;
let shownCount = 0;
let ticket = 0;

const isMedia = (item) => !item.is_dir && ["picture", "video"].includes(fileIcon(item.name));
const searching = () => $("box").value.trim() !== "";
const parentOf = (path) => path.replace(/[\\/][^\\/]*$/, "");

// ---------- Which view ----------

const viewKey = () => (items.filter(isMedia).length > items.length / 2 ? "view-media" : "view-files");
const view = () => localStorage.getItem(viewKey()) ?? (viewKey() === "view-media" ? "grid" : "list");

$("views").append(...VIEWS.map(([name, text]) => el("button", {
  className: "icon-button", title: text, "aria-label": text, "data-view": name,
  onclick: () => {
    localStorage.setItem(viewKey(), name);
    draw();
  },
}, icon(name === "compact" ? "menu" : name))));

// ---------- Places ----------

const folderPlace = (path, title) => ({
  title,
  load: async () => {
    const listing = await invoke("list_dir", { path });
    return listing.entries;
  },
});

const kindPlace = (kind, title) => ({
  title,
  kind,
  load: async () => (await invoke("find", { text: "", kind, under: null, days: 0, limit: 600 })).sort((a, b) => b.modified - a.modified),
});

function enter(next) {
  trail.push(place);
  place = next;
  stopSelecting();
  step("files");
  refresh();
}

/** One step back inside this page. False when there is nothing left to go back to. */
export function back() {
  if (selecting) stopSelecting(), draw();
  else if (searching()) $("box").value = "", refresh();
  else if (place) place = trail.pop() ?? null, step("files"), refresh();
  else return false;
  return true;
}

export function reset() {
  place = null;
  trail.length = 0;
  $("box").value = "";
  stopSelecting();
  refresh();
}

async function home() {
  const folders = await invoke("quick_folders");
  const downloads = folders.find((f) => f.name === "Downloads");
  const tile = (name, text, onclick) => el("button", { onclick }, icon(name), el("span", {}, text));
  return el("div", { className: "tiles" },
    tile("picture", "Pictures", () => enter(kindPlace("Pictures", "Pictures"))),
    tile("video", "Videos", () => enter(kindPlace("Videos", "Videos"))),
    tile("document", "Documents", () => enter(kindPlace("Documents", "Documents"))),
    tile("music", "Music", () => enter(kindPlace("Music", "Music"))),
    downloads && tile("download", "Downloads", () => enter(folderPlace(downloads.path, "Downloads"))),
    tile("folder", "All folders", () => enter(folderPlace(null, android ? "Phone storage" : "Your folders"))),
    tile("archive", "Zip files", () => enter(kindPlace("Archives", "Zip files"))),
    tile("bin", android ? "Bin" : BIN, openBin));
}

// ---------- Loading and drawing ----------

/** Reads where you are, or what you searched for, and shows it. */
async function refresh() {
  const mine = ++ticket;
  const text = $("box").value.trim();
  $("files-title").textContent = text ? "Search" : place?.title ?? "Files";
  $("up").hidden = !place && !text;
  if (!text && !place) {
    items = [];
    stopSelecting();
    $("tools").hidden = true;
    const start = await home();
    if (mine === ticket) $("results").replaceChildren(start);
    return;
  }
  // A quick answer replaces the old list without a flash of grey rows.
  const wait = setTimeout(() => mine === ticket && $("results").replaceChildren(skeleton("Looking…", 5)), 250);
  let found;
  try {
    found = text ? await invoke("find", { text, kind: place?.kind ?? null, under: null, days: 0 }) : await place.load();
  } catch (error) {
    toast(String(error));
    found = [];
  } finally {
    clearTimeout(wait);
  }
  if (mine !== ticket) return; // already out of date
  // Hidden files, such as what Android has in its own trash, stay out of sight.
  items = found.filter((i) => !i.name.startsWith("."));
  for (const path of picked.keys()) if (!items.some((i) => i.path === path)) picked.delete(path);
  draw();
}

function draw() {
  const mode = view();
  $("tools").hidden = !items.length;
  for (const b of $("views").children) b.setAttribute("aria-pressed", String(b.dataset.view === mode));
  $("select").textContent = selecting ? "Cancel" : "Select";
  const list = el("div", { className: `items ${mode}` });
  $("results").replaceChildren(list);
  if (!items.length) {
    list.replaceWith(el("p", { className: "empty" }, searching() ? "Nothing found. Try fewer letters." : "Nothing here."));
  }
  // A few at a time: thousands at once would stall a slow device.
  const more = el("button", { className: "button more" }, "Show more");
  const wanted = Math.max(shownCount, 90);
  shownCount = 0;
  more.onclick = () => {
    more.remove();
    const next = items.slice(shownCount, shownCount + 90);
    list.append(...next.map((item) => row(item, mode)));
    shownCount += next.length;
    if (shownCount < items.length) list.after(more);
  };
  do more.onclick(); while (shownCount < Math.min(wanted, items.length));
  drawPicked();
}

function meta(item) {
  const where = !place?.kind && !searching() ? "" : shown(parentOf(item.path));
  const size = item.is_dir ? "Folder" : bytes(item.size);
  return [size, ago(item.modified), where].filter(Boolean).join(" · ");
}

function row(item, mode) {
  const face = el("span", { className: "face" }, icon(fileIcon(item.name, item.is_dir)));
  if (mode !== "compact") thumbnail(face, item, mode === "grid" ? 256 : 128);
  const box = el("div", { className: `item${picked.has(item.path) ? " picked" : ""}` });
  const main = el("button", { className: "hit", title: item.name }, face,
    el("span", { className: "grow" }, el("b", {}, item.name),
      mode === "list" ? el("small", {}, meta(item)) : null),
    mode === "compact" && !item.is_dir ? el("small", {}, bytes(item.size)) : null);
  main.onclick = (e) => {
    if (selecting || e.ctrlKey) return toggle(item);
    if (item.is_dir) return enter(folderPlace(item.path, item.name));
    sheet(item);
  };
  if (!android && !item.is_dir) main.ondblclick = () => ($("sheet").close(), openItem(item.path, false));
  // Holding a finger on something starts selecting; on a PC the right button shows what can be done.
  main.oncontextmenu = (e) => {
    e.preventDefault();
    if (android) toggle(item);
    else sheet(item);
  };
  if (selecting) main.setAttribute("aria-pressed", String(picked.has(item.path)));
  // In the grid a tap on a file already shows everything, so only folders need the dots there.
  box.append(main, ...(selecting || (mode === "grid" && !item.is_dir) ? [] : [el("button", { className: "icon-button dots", "aria-label": `More for ${item.name}`, onclick: () => sheet(item) }, icon("other"))]));
  return box;
}

// ---------- Selecting several ----------

function stopSelecting() {
  selecting = false;
  picked.clear();
  $("picked").hidden = true;
}

function toggle(item) {
  selecting = true;
  picked.has(item.path) ? picked.delete(item.path) : picked.set(item.path, item);
  draw();
}

function drawPicked() {
  $("picked").hidden = !selecting;
  if (!selecting) return;
  const chosen = [...picked.values()];
  const move = button("Move", () => moveAway(chosen));
  const remove = button("Delete", () => remove_(chosen), { main: true, iconName: "bin" });
  move.disabled = remove.disabled = !chosen.length;
  $("picked").replaceChildren(el("b", {}, count(chosen.length, "selected", "selected")), move, remove);
}

$("select").onclick = () => {
  if (selecting) stopSelecting();
  else selecting = true;
  draw();
};

// ---------- One thing: what can be done with it ----------

function sheet(item) {
  const box = $("sheet");
  const media = isMedia(item);
  const face = el("div", { className: media ? "preview" : "preview plain" }, icon(fileIcon(item.name, item.is_dir)));
  if (media) thumbnail(face, item, 720);
  const close = () => box.close();
  const action = (name, text, onclick) => el("button", { onclick }, icon(name), el("span", { className: "grow" }, text));
  const open = () => {
    close();
    if (item.is_dir) return enter(folderPlace(item.path, item.name));
    if (ARCHIVE.test(item.name)) {
      go("zip");
      return pack.unzip(item.path);
    }
    openItem(item.path, false);
  };
  box.replaceChildren(
    face,
    el("h2", {}, item.name),
    el("p", { className: "dim" }, [item.is_dir ? "Folder" : bytes(item.size), item.modified ? `changed ${ago(item.modified)}` : ""].filter(Boolean).join(", ")),
    el("p", { className: "dim where" }, shown(parentOf(item.path))),
    el("div", { className: "menu" },
      action("open", !item.is_dir && ARCHIVE.test(item.name) ? "Unzip" : "Open", open),
      android && !item.is_dir && action("share", "Share", () => {
        const why = bridge?.share(item.path);
        if (why) toast(why);
        else close();
      }),
      !android && action("folder", "Show in folder", () => openItem(item.path, true)),
      action("rename", "Rename", () => rename(item)),
      action("move", "Move", () => (close(), moveAway([item]))),
      action("bin", "Delete", () => (close(), remove_([item])))),
    el("div", { className: "buttons" }, button("Close", close)));
  if (!box.open) box.showModal();
}

function rename(item) {
  const box = $("sheet");
  const input = el("input", { type: "text", value: item.name, "aria-label": "New name", autocomplete: "off", spellcheck: false });
  const save = async (e) => {
    e.preventDefault();
    const name = input.value.trim().replace(/\.+$/, "");
    if (name === item.name) return box.close();
    try {
      await invoke("rename_item", { path: item.path, name });
    } catch (error) {
      return toast(String(error));
    }
    box.close();
    const path = item.path.slice(0, item.path.length - item.name.length) + name;
    Object.assign(item, { name, path });
    changed();
  };
  box.replaceChildren(
    el("h2", {}, "Rename"),
    el("form", { onsubmit: save }, input,
      el("div", { className: "buttons" }, el("button", { type: "button", className: "button", onclick: () => box.close() }, "Cancel"), el("button", { className: "button main" }, "Save"))));
  input.focus();
  // Only the name is picked out, so the ending that says what kind of file it is stays.
  const dot = item.is_dir ? -1 : item.name.lastIndexOf(".");
  input.setSelectionRange(0, dot > 0 ? dot : item.name.length);
}

async function moveAway(chosen) {
  const folder = await pickFolder();
  if (folder) act("move_items", chosen, { folder }, "moved");
}

async function remove_(chosen) {
  const one = chosen.length === 1;
  const question = one ? `Delete “${chosen[0].name}”?` : `Delete ${chosen.length} items?`;
  const lines = [["bin", `${one ? "It goes" : "They go"} to the ${BIN}`, "You can put it back from there."]];
  if (await confirm(question, lines, "Delete")) act("delete_items", chosen, {}, `moved to the ${BIN}`);
}

async function act(command, chosen, more, done) {
  let failed;
  try {
    failed = await invoke(command, { paths: chosen.map((i) => i.path), ...more });
  } catch (error) {
    return toast(String(error));
  }
  const left = new Set(failed.map(([name]) => name));
  const gone = new Set(chosen.filter((i) => !left.has(i.name)).map((i) => i.path));
  toast(failed.length ? `${failed[0][0]}: ${failed[0][1]}` : `${count(gone.size, "item", "items")} ${done}`);
  items = items.filter((i) => !gone.has(i.path));
  stopSelecting();
  changed();
}

/** Shows the change at once, and lets the search catch up in the background. */
function changed() {
  draw();
  if (android) invoke("rescan");
}

// ---------- Search box ----------

let typing;
$("box").oninput = () => {
  clearTimeout(typing);
  typing = setTimeout(refresh, 150);
};
$("box").onkeydown = (e) => {
  if (e.key !== "Enter" || !items[0]) return;
  if (android) sheet(items[0]);
  else openItem(items[0].path, e.ctrlKey);
};
$("up").onclick = back;

let scanning = false;
let looked = 0;
async function status() {
  if ($("files").hidden) return;
  const s = await invoke("index_status");
  if (scanning && !s.scanning && !selecting && !document.querySelector("dialog[open]") && (searching() || place?.kind)) refresh();
  scanning = s.scanning;
  $("status").textContent = s.scanning && !s.complete ? `Still looking… ${s.scanned.toLocaleString()} files` : "";
}
setInterval(status, 1000);

$("files").addEventListener("enter", () => {
  // Nothing watches for new files on a phone, so look again, in the background.
  if (android && Date.now() - looked > 20_000) {
    looked = Date.now();
    invoke("rescan");
  }
  status();
  refresh();
});
