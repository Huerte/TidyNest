import "./look.js";
import * as files from "./files.js";
import "./home.js";
import * as clean from "./clean.js";
import * as tidy from "./tidy.js";
import * as pack from "./pack.js";
import { $, back, button, go, here, icon, invoke, listen, openBin, openLink } from "./dom.js";
import { android, bridge } from "./device.js";

// Adds its own parts to the page first, so they are wired up below like the rest.
const phone = android ? await import("../phone/setup.js") : null;

for (const slot of document.querySelectorAll("i[data-icon]")) slot.append(icon(slot.dataset.icon));
// Pages that lead through several screens. Each keeps the one you left it on.
const start = { tidy: tidy.choose, clean: clean.choose, zip: pack.choose };
const inside = (page, what) => $(`${page}-body`).querySelector(what);
const working = (page) => inside(page, ".spinner:not(.small)");

for (const b of document.querySelectorAll("[data-go]")) {
  b.addEventListener("click", () => {
    const page = b.dataset.go;
    // Tapping the tab you are already on starts it over.
    const again = here() === page && b.closest("nav");
    go(page);
    if (page === "files" && again) files.reset();
    if (!start[page] || working(page)) return;
    // The list of old things was still being made: ask again.
    if (again || !$(`${page}-body`).firstChild || (page === "zip" && inside(page, ".menu ~ div > .loading"))) start[page]();
  });
}

for (const b of document.querySelectorAll("[data-link]")) b.addEventListener("click", () => openLink(b.dataset.link));
window.__TAURI__.app?.getVersion().then((version) => ($("version").textContent = version));

if (!android) listen("focus-search", () => {
  go("files");
  $("box").select();
});
const on = (page) => !$(page).hidden;
listen("tauri://drag-enter", ({ payload }) => {
  const paths = payload?.paths ?? [];
  $("drop-text").textContent = paths.length === 1 && pack.isArchive(paths[0]) ? "Drop to unzip" : on("zip") ? "Drop to zip" : on("clean") ? "Drop to clean" : "Drop to tidy";
  $("drop").hidden = false;
});
listen("tauri://drag-leave", () => ($("drop").hidden = true));
listen("tauri://drag-drop", ({ payload }) => {
  $("drop").hidden = true;
  const { paths } = payload;
  if (!paths.length) return;
  if (paths.length === 1 && pack.isArchive(paths[0])) {
    go("zip");
    return pack.unzip(paths[0]);
  }
  if (on("zip")) return pack.zip(paths);
  if (on("clean")) return clean.checkFolder(paths[0]);
  go("tidy");
  tidy.check(paths[0]);
});

clean.choose();
go("home");

phone?.run({ start, working, inside, on, inner: { files: files.back } });
document.documentElement.classList.remove("starting");
