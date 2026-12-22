// Free up space: choose, check, done.
import { $, ago, bytes, button, confirm, count, el, failures, go, icon, invoke, menu, openBin, step, title, toast, waiting } from "./dom.js";
import { group } from "./groups.js";
import { CLEAN, fileIcon } from "./kinds.js";
import { android, bridge, BIN, DEVICE, shown } from "./device.js";
import { pickFolder } from "./picker.js";

const show = (...nodes) => $("clean-body").replaceChildren(...nodes.filter(Boolean));

export function choose() {
  step("clean");
  show(
    title("What should we clean?", "You see everything first. Nothing is removed until you say so."),
    menu(...[
      ["system", `My ${DEVICE}`, "Cache, leftovers, old downloads and big forgotten files", () => check("clean_check", { folder: null })],
      ["folder", "One folder", android ? "Choose it" : "Choose it, or drop it on the window", async () => {
        const folder = await pickFolder();
        if (folder) checkFolder(folder);
      }],
      bridge?.canClearCache?.() && ["app", "Cache of all apps", "Chrome, Facebook, games and the rest", () => import("../phone/appcache.js").then((phone) => phone.openCache(choose))],
      ["copy", "The same file saved twice", "Compares your own folders. Can take a few minutes.", () => check("copies_check", {})],
    ].filter(Boolean)));
}

const SECTIONS = [
  ["safe", "Safe to remove"],
  ["look", "Your files: look first"],
  ["dev", "For programmers"],
];

/** A folder dropped on the window while on this page. */
export const checkFolder = (folder) => check("clean_check", { folder }, folder);

async function check(command, args, place) {
  step("clean");
  const copies = command === "copies_check";
  show(waiting(copies ? "Comparing files…" : "Looking for junk…", copies && (() => invoke("copies_stop"))));
  let items, status;
  try {
    items = await invoke(command, args);
    status = await invoke("index_status");
  } catch (error) {
    toast(String(error));
    choose();
    return;
  }
  if (!items.length) {
    show(title("Nothing to clean"), button("Back", choose));
    return;
  }

  const chosen = new Set();
  const total = el("b");
  const start = button("Clean", () => ask(items.filter((i) => chosen.has(i.id))), { main: true, large: true, iconName: "broom" });
  const onchange = () => {
    const ticked = items.filter((i) => chosen.has(i.id));
    total.textContent = bytes(sum(ticked));
    start.disabled = ticked.length === 0;
  };
  const row = (item) => [
    icon(item.kind === "empty" ? "folder" : item.recycles ? fileIcon(item.name) : CLEAN[item.kind].icon),
    el("div", { className: "grow" }, el("b", {}, item.name),
      el("small", { title: item.place }, item.original ? `Copy: ${shown(item.place)}` : shown(item.place)),
      item.original ? el("small", { title: item.original }, `Newest, stays: ${shown(item.original)}`) : item.used ? el("small", {}, `Last used ${ago(item.used)}`) : null),
    item.size > 0 && el("span", { className: "size" }, bytes(item.size)),
  ];
  const nodes = [];
  for (const [section, text] of SECTIONS) {
    const kinds = Object.keys(CLEAN).filter((k) => CLEAN[k].section === section && items.some((i) => i.kind === k));
    if (!kinds.length) continue;
    const mine = items.filter((i) => kinds.includes(i.kind));
    nodes.push(el("div", { className: "section" }, el("h2", {}, text), el("span", { className: "dim" }, bytes(sum(mine)))));
    for (const kind of kinds) {
      const list = items.filter((i) => i.kind === kind);
      const size = sum(list);
      nodes.push(group({ iconName: CLEAN[kind].icon, title: CLEAN[kind].title, note: CLEAN[kind].note, size: size ? bytes(size) : String(list.length), items: list, ticked: list[0].ticked, chosen, onchange, row }));
    }
  }
  show(
    title(`${bytes(sum(items))} found`, place ?? (copies || status.complete ? null : `Still looking through your ${DEVICE}. Check again in 2 minutes for more.`)),
    ...nodes,
    el("div", { className: "foot" }, button("Back", choose), total, start));
  onchange();
}

const sum = (items) => items.reduce((n, i) => n + i.size, 0);

async function ask(items) {
  const bin = items.filter((i) => i.recycles);
  const gone = items.filter((i) => !i.recycles);
  const lines = [];
  if (gone.length) lines.push(["broom", `${bytes(sum(gone))} deleted for good`, gone.some((i) => CLEAN[i.kind].section === "dev") ? "Your tools must make these again." : "Apps make these again."]);
  if (bin.length) lines.push(["bin", `${bytes(sum(bin))} to the ${BIN}`, "You can get these back."]);
  if (!android && items.some((i) => i.kind === "browser" || i.kind === "apps")) lines.push(["globe", "Close your browser first", "Open apps are skipped."]);
  if (!(await confirm(`Clean ${bytes(sum(items))}?`, lines, "Clean"))) return;
  show(waiting("Cleaning…"));
  try {
    done(await invoke("clean_items", { ids: items.map((i) => i.id) }));
  } catch (error) {
    toast(String(error));
    choose();
  }
}

function done(report) {
  step("clean");
  const nothing = report.done === 0;
  show(el("div", { className: "result" },
    el("h1", {}, nothing ? "Nothing was removed" : `${bytes(report.freed + report.recycled)} cleaned`),
    el("div", { className: "stats" },
      el("div", { className: "stat" }, el("b", {}, bytes(report.freed)), "free now"),
      report.recycled > 0 && el("div", { className: "stat" }, el("b", {}, bytes(report.recycled)), `in the ${BIN}`),
      el("div", { className: "stat" }, el("b", {}, report.done.toLocaleString()), "removed")),
    report.recycled > 0 && el("p", { className: "dim" }, `Empty the ${BIN} to get that space too.`),
    failures(report.failed),
    el("div", { className: "buttons" },
      button("Finish", () => { choose(); go("home"); }, { main: true }),
      button("Clean more", choose),
      report.recycled > 0 && button(`Open ${BIN}`, openBin, { iconName: "bin" }))));
}
