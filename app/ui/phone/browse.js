// Choosing folders and files on a phone. Windows has its own window for this.
import { $, button, el, icon, invoke, skeleton, toast } from "../js/dom.js";
import { fileIcon } from "../js/kinds.js";

const ARCHIVE = /\.(zip|7z|tar|tgz|tar\.gz)$/i;

export function browse(mode) {
  const box = $("picker");
  const chosen = new Set();
  return new Promise((resolve) => {
    const finish = (value) => {
      box.onclose = null;
      box.close();
      resolve(value);
    };
    const cancelled = () => resolve(mode === "folder" ? null : []);
    // Shown at once, so the tap is answered even before the folder is read.
    box.replaceChildren(skeleton("Opening the folder…", 5));
    async function show(path) {
      let listing;
      try {
        listing = await invoke("list_dir", { path });
      } catch (error) {
        toast(String(error));
        return finish(mode === "folder" ? null : []);
      }
      const use = button(mode === "folder" ? "Use this folder" : "Use ticked", () => finish(mode === "folder" ? listing.path : [...chosen]), { main: true });
      use.disabled = mode === "folder" ? !listing.parent : chosen.size === 0;
      const rows = listing.entries
        .filter((e) => e.is_dir || (mode === "files" ? true : mode === "archive" && ARCHIVE.test(e.name)))
        .slice(0, 500)
        .map((e) => {
          if (e.is_dir) return el("button", { className: "row", onclick: () => show(e.path) }, icon("folder"), el("span", { className: "grow" }, e.name), icon("next"));
          if (mode === "archive") return el("button", { className: "row", onclick: () => finish([e.path]) }, icon("archive"), el("span", { className: "grow" }, e.name));
          const tick = el("input", { type: "checkbox", checked: chosen.has(e.path) });
          tick.onchange = () => {
            tick.checked ? chosen.add(e.path) : chosen.delete(e.path);
            use.disabled = chosen.size === 0;
          };
          return el("label", { className: "row" }, tick, icon(fileIcon(e.name)), el("span", { className: "grow" }, e.name));
        });
      box.replaceChildren(
        el("h2", {}, listing.parent ? listing.path.split("/").pop() : "Phone storage"),
        el("div", { className: "list" },
          listing.parent && el("button", { className: "row", "data-up": "", onclick: () => show(listing.parent) }, icon("back"), el("span", { className: "grow" }, "Back")),
          ...rows,
          !rows.length && el("p", { className: "empty" }, "Nothing to choose here.")),
        el("div", { className: "buttons" }, button("Cancel", () => finish(mode === "folder" ? null : [])), mode !== "archive" && use));
    }
    box.onclose = cancelled;
    box.showModal();
    show(null);
  });
}
