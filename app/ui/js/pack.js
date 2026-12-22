// Zip, unzip and shrink.
import { android, BIN, shown } from "./device.js";
import { pickFiles, pickFolder } from "./picker.js";
import { $, ago, bytes, button, confirm, count, el, failures, fold, icon, invoke, listen, loading, menu, openBin, openItem, skeleton, step, title, toast, waiting } from "./dom.js";

const show = (...nodes) => $("zip-body").replaceChildren(...nodes.filter(Boolean));
let busy = false;
let tick = null;
let visit = 0;
let lastFound = null;
listen("pack-progress", ({ payload }) => tick?.(payload));

export const isArchive = (path) => /\.(zip|7z|rar|tar|tgz|tar\.gz|tar\.bz2|tar\.xz)$/i.test(path);

export function choose() {
  if (busy) return;
  step("zip");
  const old = el("div", {}, skeleton("Looking for old things…"));
  const then = async (picking, use) => {
    const picked = await picking;
    if (picked?.length) use(picked);
  };
  show(
    title("Zip and unzip"),
    menu(...[
      ["unzip", "Unzip a file", android ? "zip, 7z or tar" : "zip, 7z, rar or tar. You can also drop it on the window.", () => then(pickFiles(true), ([path]) => unzip(path))],
      ["folder", "Zip a folder", "Makes one smaller file", () => then(pickFolder(), (path) => zip([path]))],
      ["document", "Zip some files", "Choose several at once", () => then(pickFiles(false), zip)],
      !android && ["shrink", "Shrink a folder", "Takes less space and everything still opens as before", () => then(pickFolder(), shrink)],
      !android && ["undo", "Undo a shrink", "Puts a shrunk folder back to normal", () => then(pickFolder(), (path) => shrink(path, true))],
    ].filter(Boolean)),
    el("h2", {}, "Not touched for a long time"),
    old);
  // What was found last time shows at once; a fresh answer replaces it when it is ready.
  if (lastFound) draw(old, lastFound, true);
  listOld(old, ++visit);
}

async function listOld(box, ticket) {
  const [found, status] = await Promise.all([invoke("old_things"), invoke("index_status")]);
  if (ticket !== visit) return;
  // Redrawing would lose ticks the user has set meanwhile.
  if (box.querySelector("input:checked")) return;
  lastFound = found;
  draw(box, found, status.complete);
}

function draw(box, found, complete) {
  const unfinished = !complete && loading("Still looking. Come back in a few minutes for more.");
  if (!found.length) {
    box.replaceChildren(unfinished || el("p", { className: "empty" }, "Nothing old and big enough to be worth zipping."));
    return;
  }
  const chosen = new Set();
  const total = el("b");
  const start = button("Zip the ticked ones", () => run("Zipping…", "zip_old", { ids: [...chosen] }, zipped), { main: true, iconName: "archive" });
  const update = () => {
    const saves = found.filter((f) => chosen.has(f.id)).reduce((n, f) => n + f.saves, 0);
    total.textContent = chosen.size ? `saves about ${bytes(saves)}` : "";
    start.disabled = chosen.size === 0;
  };
  box.replaceChildren(...[
    unfinished,
    ...fold("old", found.map((f) => {
      const tickBox = el("input", { type: "checkbox", "aria-label": f.name });
      tickBox.onchange = () => { tickBox.checked ? chosen.add(f.id) : chosen.delete(f.id); update(); };
      return el("div", { className: "row" }, tickBox,
        icon(f.kind === "documents" ? "document" : f.kind === "project" ? "code" : "folder"),
        el("div", { className: "grow" }, el("b", { title: f.name }, f.name), el("small", { title: f.place }, shown(f.place)), el("small", {}, `Last changed ${ago(f.used)}`)),
        el("div", { className: "size" }, bytes(f.size), el("small", {}, `saves ${bytes(f.saves)}`)),
        !android && f.kind !== "documents" && button("Shrink", () => shrink(f.place)));
    })),
    el("div", { className: "foot" }, start, total)].filter(Boolean));
  update();
}

/** Shows progress while one job runs, then hands the answer to `then`. */
async function run(heading, command, args, then) {
  busy = true;
  step("zip");
  // The ring turns until the size is known, then fills up.
  const ring = el("div", { className: "spinner" });
  const note = el("p", { className: "dim" }, "Please wait a moment.");
  tick = ({ done, total }) => {
    if (!total) return;
    const percent = Math.floor((done / total) * 100);
    ring.classList.add("filling");
    ring.style.setProperty("--done", `${percent}%`);
    note.textContent = `${percent}% done`;
  };
  show(waiting(heading, () => invoke("pack_stop"), { ring, note }));
  try {
    const answer = await invoke(command, args);
    busy = false;
    then(answer);
  } catch (error) {
    busy = false;
    toast(String(error));
    choose();
  } finally {
    tick = null;
  }
}

const done = (heading, ...nodes) => {
  step("zip");
  show(el("div", { className: "result" }, el("h1", {}, heading), ...nodes.filter(Boolean)));
};
const back = () => button("Back", choose);

export function zip(paths) {
  if (!busy) run("Zipping…", "zip_paths", { paths }, zipped);
}

export function unzip(path) {
  if (busy) return;
  run("Unzipping…", "unzip_file", { path }, (out) => done(
    `Unzipped ${count(out.files, "file", "files")}`,
    el("p", { className: "lead" }, `${bytes(out.bytes)} into ${shown(out.folder)}`),
    failures(out.skipped),
    el("div", { className: "buttons" }, !android && button("Open folder", () => openItem(out.folder, false), { main: true, iconName: "folder" }), back())));
}

function zipped({ zips, skipped }) {
  const original = zips.reduce((n, z) => n + z.original, 0);
  const saved = Math.max(0, original - zips.reduce((n, z) => n + z.packed, 0));
  const remove = async () => {
    const lines = [["bin", `The originals go to the ${BIN}`, `The zip stays. Empty the ${BIN} to get the space.`]];
    if (!(await confirm("Remove the originals?", lines, `Move to ${BIN}`))) return;
    run("Checking and removing…", "remove_originals", {}, (failed) => done(
      failed.length ? "Some originals stayed" : "Originals removed",
      !failed.length && el("p", { className: "lead" }, `Emptying the ${BIN} frees ${bytes(original)}. The zips use ${bytes(original - saved)}.`),
      failures(failed),
      el("div", { className: "buttons" }, button(`Open ${BIN}`, openBin, { iconName: "bin" }), back())));
  };
  done(
    saved > 0 ? `${bytes(saved)} smaller` : "Zipped",
    el("p", { className: "lead" }, "Your originals are still there."),
    ...zips.map((z) => el("div", { className: "row" }, icon("archive"),
      el("div", { className: "grow" }, el("b", {}, z.archive.split(/[\\/]/).pop()), el("small", {}, `${count(z.files, "file", "files")}: ${bytes(z.original)} is now ${bytes(z.packed)}`)),
      !android && button("Show", () => openItem(z.archive, true)))),
    failures(skipped),
    el("div", { className: "buttons" },
      !skipped.length && zips.length > 0 && button("Remove the originals", remove, { main: true, iconName: "bin" }),
      back()));
}

async function shrink(path, undo = false) {
  if (busy) return;
  if (!undo) {
    const lines = [["check", "Everything still opens as before", "Windows unpacks files by itself."], ["clock", "It can take several minutes", "Files you change later go back to full size."]];
    if (!(await confirm("Shrink this folder?", lines, "Shrink"))) return;
  }
  run(undo ? "Putting back…" : "Shrinking…", "shrink_folder", { path, undo }, ({ before, after }) => {
    const change = Math.abs(before - after);
    done(
      undo ? "Back to normal" : change ? `${bytes(change)} saved` : "Nothing to gain here",
      el("p", { className: "lead" }, `${path} used ${bytes(before)} on disk and now uses ${bytes(after)}.`),
      !undo && !change && el("p", {}, "Its files are already compressed, or this drive cannot compress them."),
      el("div", { className: "buttons" },
        button("Open folder", () => openItem(path, false), { iconName: "folder" }),
        !undo && change > 0 && button("Undo", () => shrink(path, true), { iconName: "undo" }),
        back()));
  });
}
