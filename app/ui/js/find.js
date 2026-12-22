// Find a file: results appear while typing.
import { $, ago, button, bytes, el, icon, invoke, openItem } from "./dom.js";
import { fileIcon } from "./kinds.js";
import { android, shown } from "./device.js";

const KINDS = [["Pictures", "picture", "Pictures"], ["Videos", "video", "Videos"], ["Music", "music", "Music"], ["Documents", "document", "Documents"], ["Installers", "app", "Apps"], ["Archives", "archive", "Zip files"]];
let kind = null;
let hits = [];
let selected = 0;

$("kinds").append(...KINDS.map(([value, name, text]) => el("button", {
  "aria-pressed": "false",
  onclick: (e) => {
    kind = kind === value ? null : value;
    for (const b of $("kinds").children) b.setAttribute("aria-pressed", String(b === e.currentTarget && kind !== null));
    search();
  },
}, icon(name), text)));

function select(i) {
  const rows = $("results").children;
  if (!hits.length) return;
  rows[selected]?.classList.remove("on");
  selected = Math.max(0, Math.min(i, hits.length - 1));
  rows[selected].classList.add("on");
  rows[selected].scrollIntoView({ block: "nearest" });
}

let busy = false;
let again = false;

/** One search at a time: typing faster than a slow device can search only asks for the newest text. */
async function search() {
  if (busy) {
    again = true;
    return;
  }
  busy = true;
  try {
    do {
      again = false;
      await searchOnce();
    } while (again);
  } finally {
    busy = false;
  }
}

async function searchOnce() {
  const text = $("box").value.trim();
  const found = text || kind
    ? await invoke("find", { text, kind, under: $("where").value || null, days: Number($("when").value) })
    : [];
  if (again) return; // already out of date
  hits = found;
  $("results").replaceChildren(...hits.map((hit, i) => el("div", { className: "row", onclick: () => (android ? openItem(hit.path, false) : select(i)), ondblclick: () => openItem(hit.path, false) },
    icon(fileIcon(hit.name, hit.is_dir)),
    el("div", { className: "grow" }, el("b", { title: hit.name }, hit.name), el("small", { title: hit.path }, shown(hit.path))),
    el("small", {}, hit.is_dir ? ago(hit.modified) : `${bytes(hit.size)} · ${ago(hit.modified)}`),
    !android && button("Open", () => openItem(hit.path, false), { iconName: "open" }),
    !android && button("Folder", () => openItem(hit.path, true), { iconName: "folder" }))));
  if (!hits.length) {
    $("results").append(el("p", { className: "empty" }, text || kind ? "Nothing found. Try fewer letters." : "Type a name, or choose a kind above."));
  }
  selected = 0;
  // The highlight is for the arrow keys; a phone has none.
  if (!android && (text || kind)) select(0);
}

$("box").oninput = $("where").onchange = $("when").onchange = search;
$("box").onkeydown = (e) => {
  if (e.key === "ArrowDown") { e.preventDefault(); select(selected + 1); }
  else if (e.key === "ArrowUp") { e.preventDefault(); select(selected - 1); }
  else if (e.key === "Enter" && hits[selected]) openItem(hits[selected].path, e.ctrlKey);
};

let scanning = false;
let looked = 0;
async function status() {
  if ($("find").hidden) return;
  const s = await invoke("index_status");
  if (scanning && !s.scanning) search();
  scanning = s.scanning;
  $("status").textContent = s.scanning && !s.complete ? `Looking… ${s.scanned.toLocaleString()} files` : `${s.items.toLocaleString()} files ready`;
  $("rescan").disabled = s.scanning;
  // The arrow turns while files are being read.
  $("rescan").classList.toggle("turning", s.scanning);
}
setInterval(status, 1000);
$("rescan").onclick = () => invoke("rescan");
// On a phone, selecting the box would pop the keyboard up over everything.
$("find").addEventListener("enter", () => {
  // Nothing watches for new files on a phone, so look again, in the background.
  if (android && Date.now() - looked > 20_000) {
    looked = Date.now();
    invoke("rescan");
  }
  status();
  search();
  if (!android) $("box").select();
});
