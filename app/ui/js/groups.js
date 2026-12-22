// A card with a tick box for the whole group; opens to show and tick single items.
import { el, icon } from "./dom.js";

/** `chosen` is the Set of ticked ids, shared by all groups on the page. `row(item)` returns the content of one line. */
export function group({ iconName, title, note, size, items, ticked, chosen, onchange, row }) {
  let list = null;
  const all = ticked === null ? null : el("input", { type: "checkbox", "aria-label": title });
  const update = () => {
    if (!all) return;
    const n = items.filter((i) => chosen.has(i.id)).length;
    all.checked = n === items.length;
    all.indeterminate = n > 0 && n < items.length;
    onchange();
  };
  if (all) {
    if (ticked) items.forEach((i) => chosen.add(i.id));
    all.onchange = () => {
      const on = all.checked;
      items.forEach((i) => (on ? chosen.add(i.id) : chosen.delete(i.id)));
      list?.querySelectorAll("input").forEach((box) => (box.checked = on));
      update();
    };
  }
  const card = el("div", { className: "group" });
  const toggle = el("button", { className: "open", "aria-expanded": "false" },
    icon(iconName),
    el("span", { className: "grow" }, el("b", {}, title), el("small", {}, note)),
    size && el("span", { className: "size" }, size),
    el("span", { className: "turn" }, icon("down")));
  toggle.onclick = () => {
    const open = card.classList.toggle("opened");
    toggle.setAttribute("aria-expanded", open);
    if (!open) { list.remove(); list = null; return; }
    // Built only when opened: a group can hold thousands of items.
    list = el("div", { className: "list" });
    // A few at a time: thousands of rows at once would stall a slow device.
    let shown = 0;
    const more = el("button", { className: "button more" }, "Show more");
    more.onclick = () => {
      more.remove();
      list.append(...items.slice(shown, shown + 100).map((item) => {
        if (!all) return el("div", { className: "row" }, ...row(item));
        const box = el("input", { type: "checkbox", checked: chosen.has(item.id) });
        box.onchange = () => { box.checked ? chosen.add(item.id) : chosen.delete(item.id); update(); };
        return el("label", { className: "row" }, box, ...row(item));
      }));
      shown += 100;
      if (shown < items.length) list.append(more);
    };
    more.onclick();
    card.append(list);
  };
  card.append(el("div", { className: "group-head" }, all, toggle));
  update();
  return card;
}
