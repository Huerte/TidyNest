// Tidy a folder: choose, check, done.
import { $, button, count, el, failures, go, icon, invoke, menu, openItem, step, title, toast, waiting } from "./dom.js";
import { group } from "./groups.js";
import { fileIcon, folderIcon } from "./kinds.js";
import { android } from "./device.js";
import { pickFolder } from "./picker.js";

const show = (...nodes) => $("tidy-body").replaceChildren(...nodes.filter(Boolean));

export async function choose() {
  step("tidy");
  const folders = await invoke("quick_folders");
  const names = { Downloads: "download", Desktop: "system", Documents: "document", Camera: "picture" };
  show(
    title("Which folder is messy?", "You see the plan first, and you can undo it."),
    menu(
      ...folders.map((f) => [names[f.name], f.name, f.path, () => check(f.path)]),
      ["folder", "Another folder", android ? "Choose it" : "Choose it, or drop it on the window", async () => {
        const path = await pickFolder();
        if (path) check(path);
      }]));
}

function finish() {
  choose();
  go("home");
}

export async function check(path) {
  step("tidy");
  show(waiting("Looking…"));
  let plan;
  try {
    plan = await invoke("preview", { path });
  } catch (error) {
    show(title("Not this folder", String(error)), button("Choose another", choose, { main: true }));
    return;
  }
  const moves = new Map();
  for (const item of plan.items.filter((i) => i.status === "move")) {
    if (!moves.has(item.folder)) moves.set(item.folder, []);
    moves.get(item.folder).push(item);
  }
  const unsure = plan.items.filter((i) => i.status === "review");
  const kept = plan.items.filter((i) => i.status === "keep");
  if (!moves.size && !unsure.length) {
    show(title("Already tidy"), button("Choose another", choose));
    return;
  }

  const chosen = new Set();
  const total = el("b");
  const start = button("Tidy up", () => run(chosen, path), { main: true, large: true, iconName: "check" });
  const onchange = () => {
    total.textContent = count(chosen.size, "item", "items");
    start.disabled = chosen.size === 0;
  };
  const row = (item) => [icon(fileIcon(item.name, item.is_dir)), el("div", { className: "grow" }, el("b", {}, item.name), el("small", {}, item.reason))];
  const examples = (items) => items.slice(0, 3).map((i) => i.name).join(", ");
  show(
    title("Look good?", path),
    ...[...moves.keys()].sort().map((folder) => {
      const items = moves.get(folder);
      return group({ iconName: folderIcon(folder), title: folder.replaceAll("/", " › "), note: examples(items), size: String(items.length), items, ticked: true, chosen, onchange, row });
    }),
    unsure.length > 0 && group({ iconName: "question", title: "Not sure", note: "Tick to move to Other", size: String(unsure.length), items: unsure, ticked: false, chosen, onchange,
      row: (i) => [icon(fileIcon(i.name, i.is_dir)), el("div", { className: "grow" }, el("b", {}, i.name), el("small", {}, `${i.reason} → ${i.folder}`))] }),
    kept.length > 0 && group({ iconName: "stay", title: "Stays put", note: examples(kept), size: String(kept.length), items: kept, ticked: null, chosen, onchange, row }),
    el("div", { className: "foot" }, button("Back", choose), total, start));
  onchange();
}

async function run(chosen, path) {
  show(waiting("Tidying…"));
  try {
    const report = await invoke("organize_items", { ids: [...chosen] });
    step("tidy");
    show(el("div", { className: "result" },
      el("h1", {}, `${count(report.done, "item", "items")} tidied`),
      failures(report.failed),
      el("div", { className: "buttons" },
        button("Finish", finish, { main: true }),
        !android && button("Open folder", () => openItem(path, false), { iconName: "folder" }),
        button("Undo", undoLast, { iconName: "undo" }))));
  } catch (error) {
    toast(String(error));
    choose();
  }
}

export async function undoLast() {
  go("tidy");
  step("tidy");
  show(waiting("Putting back…"));
  try {
    const report = await invoke("undo");
    show(el("div", { className: "result" }, el("h1", {}, `${count(report.done, "item", "items")} put back`), failures(report.failed), el("div", { className: "buttons" }, button("Finish", finish, { main: true }))));
  } catch (error) {
    toast(String(error));
    choose();
  }
}
