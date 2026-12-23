// The dashboard: what fills the PC, and what the user has cleaned so far.
import { $, ago, bytes, button, count, el, fold, go, icon, invoke, loading, openItem, skeleton } from "./dom.js";
import { CLEAN, FILES, label } from "./kinds.js";
import { undoLast } from "./tidy.js";
import { android, BIN, DEVICE, shown } from "./device.js";

let open = null;
let retry;
const openClean = () => go("clean");

function tip(node, text) {
  const show = () => {
    const box = node.getBoundingClientRect();
    $("tip").textContent = text;
    $("tip").hidden = false;
    const width = $("tip").offsetWidth;
    $("tip").style.left = `${Math.max(8, Math.min(innerWidth - width - 8, box.left + box.width / 2 - width / 2))}px`;
    $("tip").style.top = `${box.top - $("tip").offsetHeight - 8}px`;
  };
  const hide = () => ($("tip").hidden = true);
  Object.assign(node, { onmouseenter: show, onmouseleave: hide, onfocus: show, onblur: hide });
  node.setAttribute("aria-label", text);
  return node;
}

function showBiggest(slice) {
  open = open === slice.kind ? null : slice.kind;
  for (const node of document.querySelectorAll("[data-kind]")) node.classList.toggle("on", node.dataset.kind === open);
  const box = $("biggest");
  box.hidden = open === null;
  if (open !== null) $("uses").open = true;
  if (open === null) return;
  if (slice.kind === "System") {
    box.replaceChildren(el("p", { className: "dim" }, android ? "Android, your apps and their data. Remove apps in the phone's settings." : "Windows, your apps and their data. Do not delete these by hand."),
      el("div", { className: "buttons" }, button("Free up space", openClean, { iconName: "broom" })));
    return;
  }
  box.replaceChildren(
    el("h3", {}, `Biggest: ${label(slice.kind)}`),
    ...fold(`biggest-${slice.kind}`, slice.biggest.map((f) => el("div", { className: "row" },
      icon(FILES[slice.kind].icon),
      el("div", { className: "grow" }, el("b", {}, f.name), el("small", {}, shown(f.path))),
      el("span", { className: "size" }, bytes(f.size)),
      button("Show", () => openItem(f.path, true), { iconName: "folder" })))));
}

async function drawMap(space) {
  const low = space.free < space.total * 0.1;
  $("pc-free").replaceChildren(
    `${bytes(space.free)} free of ${bytes(space.total)}. `,
    low ? el("span", { className: "warn" }, "Your drive is almost full.") : "");
  const [slices, index] = await Promise.all([invoke("space_map"), invoke("index_status")]);
  // While files are being read the numbers are not final, so look again shortly.
  // One waiting timer at most, however often Home is opened.
  clearTimeout(retry);
  $("reading").replaceChildren(...(!slices ? [loading(`First look through your ${DEVICE}. This takes a few minutes.`)] : index.scanning ? [loading("Reading your files. The numbers will change.")] : []));
  if (!slices || index.scanning) {
    const again = () => {
      if ($("home").hidden) return;
      // Do not redraw under someone who is reading a list of big files.
      if (open !== null) retry = setTimeout(again, 4000);
      else invoke("dashboard").then((d) => d.space && drawMap(d.space));
    };
    retry = setTimeout(again, 4000);
  }
  const map = $("map");
  map.classList.toggle("wait", !slices);
  if (!slices) {
    $("tiles").replaceChildren(skeleton("Looking through your files…"));
    return;
  }
  // Fixed order, so a colour always means the same thing.
  const parts = Object.keys(FILES).map((k) => slices.find((s) => s.kind === k)).filter((s) => s?.bytes > 0);
  const share = (n) => `${Math.max(1, Math.round((n / space.total) * 100))}%`;
  // Redrawn each time Home is opened: what was open stays open.
  const was = open;
  open = null;
  $("biggest").hidden = true;
  map.replaceChildren(...parts.map((s) => {
    const node = tip(el("button", { "data-kind": s.kind, onclick: () => showBiggest(s) }), `${label(s.kind)}: ${bytes(s.bytes)}, ${share(s.bytes)}`);
    node.style.flex = `${s.bytes} 0 0`;
    node.style.background = `var(${FILES[s.kind].color})`;
    return node;
  }));
  const free = tip(el("button", { className: "free", onclick: openClean }), `Free: ${bytes(space.free)}, ${share(space.free)}`);
  free.style.flex = `${space.free} 0 0`;
  map.append(free);
  // Only the three biggest are listed at first, so what you can do is not pushed off the screen.
  const listed = [...parts].sort((a, b) => b.bytes - a.bytes);
  const tiles = listed.map((s) => {
    const mark = el("span", { className: "mark" });
    mark.style.background = `var(${FILES[s.kind].color})`;
    return el("button", { "data-kind": s.kind, onclick: () => showBiggest(s) },
      mark, el("span", { className: "grow" }, label(s.kind)), el("b", {}, bytes(s.bytes)));
  });
  $("tiles").replaceChildren(...fold("tiles", tiles));
  const reopen = parts.find((s) => s.kind === was);
  if (reopen) showBiggest(reopen);
}

const DID = {
  tidy: (e) => ["sort", `Tidied ${count(e.items, "item", "items")}`],
  undo: (e) => ["undo", `Put back ${count(e.items, "item", "items")}`],
  empty: (e) => ["bin", `Emptied the bin: ${bytes(e.freed)}`],
  clean: (e) => ["broom", `Cleaned ${bytes(e.freed + e.recycled)}`],
  zip: (e) => ["archive", `Zipped ${count(e.items, "file", "files")}, ${bytes(e.saved)} smaller`],
  shrink: (e) => ["shrink", `Shrank a folder by ${bytes(e.saved)}`],
  unshrink: () => ["undo", "Put a shrunk folder back"],
};

async function drawYou(h) {
  // What really came free. Things in the bin still take space, so they are not in it.
  const total = h.freed + h.saved;
  $("freed").hidden = !total;
  $("freed").replaceChildren("You freed ", el("b", {}, bytes(total)), " with TidyNest.");
  if (!h.recent.length) {
    $("you").replaceChildren(el("p", { className: "dim" }, "Nothing yet. What you clean, zip and tidy is counted here."));
    return;
  }
  const stat = (value, text) => el("div", { className: "stat" }, el("b", {}, value), text);
  const kinds = Object.entries(h.kinds).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
  const most = kinds[0]?.[1] ?? 1;
  const canUndo = await invoke("can_undo");
  $("you").replaceChildren(
    el("div", { className: "stats" },
      stat(bytes(h.freed), "deleted for good"),
      stat(bytes(h.recycled), `sent to ${BIN}`),
      stat(bytes(h.saved), "saved by zip and shrink"),
      stat(h.tidied_items.toLocaleString(), "files tidied")),
    el("div", { className: "split" },
      kinds.length > 0 && el("div", {}, el("h3", {}, "What you cleaned"), ...fold("cleaned", kinds.map(([kind, n]) => {
        const fill = el("div", { className: "fill" });
        fill.style.width = `${(n / most) * 100}%`;
        return el("div", { className: "hbar" }, el("span", {}, CLEAN[kind].title), el("div", { className: "track" }, fill), el("span", {}, bytes(n)));
      }))),
      el("div", {}, el("h3", {}, "Lately"), ...fold("lately", h.recent.map((e, i) => {
        const [name, text] = DID[e.action](e);
        return el("div", { className: "row" }, icon(name), el("div", { className: "grow" }, el("b", {}, text), el("small", {}, ago(e.when))),
          i === h.recent.findIndex((x) => x.action === "tidy") && canUndo && button("Undo", undoLast));
      })))));
}

$("home").addEventListener("enter", async () => {
  const d = await invoke("dashboard");
  drawYou(d.history);
  if (d.space) drawMap(d.space);
});
