import { shown } from "../js/device.js";
// The phone's bin: what TidyNest removed and can still put back.
import { fileIcon } from "../js/kinds.js";
import { $, bytes, button, confirm, el, fold, icon, invoke, toast } from "../js/dom.js";

export async function showBin() {
  const items = await invoke("bin_list");
  const total = items.reduce((n, i) => n + i.size, 0);
  const empty = button("Empty the bin", async () => {
    if (!(await confirm("Delete these for good?", [["bin", `${bytes(total)} will be freed`, "This cannot be undone."]], "Delete"))) return;
    toast(`${bytes(await invoke("bin_empty"))} freed`);
    showBin();
  }, { main: true, iconName: "bin" });
  $("bin-body").replaceChildren(
    ...(items.length
      ? [el("p", { className: "lead" }, `${bytes(total)}. It still takes space until you empty it.`),
        ...fold("bin", items.slice(0, 200).map((i) => el("div", { className: "row" }, icon(i.folder ? "folder" : fileIcon(i.name)),
          el("div", { className: "grow" }, el("b", {}, i.name), el("small", {}, `From ${shown(i.from.replace(/\/[^/]*$/, ""))}`)),
          el("span", { className: "size" }, bytes(i.size)),
          button("Restore", () => invoke("bin_restore", { id: i.id }).then(showBin, (e) => toast(String(e))))))),
        el("div", { className: "buttons" }, empty)]
      : [el("p", { className: "lead" }, "The bin is empty.")]));
}
