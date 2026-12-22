// The private cache of other apps, on a phone. Sizes come from Android; CacheHelper.kt presses "Clear cache" in Settings.
import { bridge } from "../js/device.js";
import { $, bytes, button, confirm, count, el, fold, go, invoke, step, title, toast, waiting } from "../js/dom.js";

// Smaller ones would only make it take longer.
const SMALL = 5e6;
let page = null;
let before = null;
let leave;

const sum = (apps) => apps.reduce((n, a) => n + a.cache, 0);
const read = () => new Promise((resolve) => {
  window.cacheSizes = resolve;
  bridge.cacheSizes();
});

function show(...nodes) {
  page = el("div", {}, ...nodes);
  $("clean-body").replaceChildren(page);
}

export function openCache(back) {
  leave = back;
  before = null;
  draw();
}

async function draw() {
  step("clean");
  if (!bridge.canSeeSizes()) {
    show(title("See how big each app's cache is", "Android keeps these sizes private until you allow it."),
      el("ol", {}, el("li", {}, "Tap ", el("b", {}, "Allow"), " below."), el("li", {}, "Choose TidyNest and switch it on."), el("li", {}, "Press Back to return here.")),
      el("div", { className: "buttons" }, button("Back", leave), button("Allow", () => bridge.askSizes(), { main: true })));
    return;
  }
  show(waiting("Measuring each app…"));
  const here = page;
  const all = await read();
  if (page !== here) return; // moved on meanwhile
  if (before) return result(all);
  list(all.filter((a) => a.cache >= SMALL).sort((a, b) => b.cache - a.cache));
}

function list(apps) {
  if (!apps.length) {
    show(title("Hardly any cache", "No app keeps more than 5 MB."), button("Back", leave));
    return;
  }
  const chosen = new Set(apps.map((a) => a.id));
  const total = el("b");
  const picked = () => apps.filter((a) => chosen.has(a.id));
  const start = button("Clear", () => clear(picked()), { main: true, iconName: "broom" });
  const all = el("input", { type: "checkbox" });
  const update = () => {
    total.textContent = bytes(sum(picked()));
    start.disabled = !chosen.size;
    all.checked = chosen.size === apps.length;
    all.indeterminate = chosen.size > 0 && !all.checked;
  };
  all.onchange = () => {
    apps.forEach((a) => (all.checked ? chosen.add(a.id) : chosen.delete(a.id)));
    for (const row of rows) row.querySelector("input").checked = all.checked;
    update();
  };
  const rows = apps.map((a) => {
    const box = el("input", { type: "checkbox", checked: true, "aria-label": a.name });
    box.onchange = () => { box.checked ? chosen.add(a.id) : chosen.delete(a.id); update(); };
    return el("label", { className: "row" }, box, el("div", { className: "grow" }, el("b", {}, a.name)), el("span", { className: "size" }, bytes(a.cache)));
  });
  show(title(`${bytes(sum(apps))} of cache`, `In ${count(apps.length, "app", "apps")}. Your files and sign-ins stay. Apps make some of it again when you use them.`),
    el("label", { className: "row select-all" }, all, el("div", { className: "grow" }, el("b", {}, "Select all"))),
    ...fold("appcache", rows, 6),
    el("div", { className: "foot" }, button("Back", leave), total, start));
  update();
}

async function clear(apps) {
  if (!bridge.helperOn()) {
    const lines = [
      ["check", "It presses “Clear cache” for you", "Android lets only a person do that, app by app in Settings."],
      ["settings", "How to switch it on", "Tap Continue, find TidyNest (often under Downloaded apps), switch it on, then come back."],
      ["stay", "What it can do", "Android will warn that it can see your screen and press buttons. TidyNest uses it only in Settings, only for this. You can switch it off afterwards."],
    ];
    if (await confirm("Switch on the cache helper?", lines, "Continue")) bridge.askHelper();
    return;
  }
  before = { asked: new Set(apps.map((a) => a.id)), bytes: sum(apps) };
  show(waiting("Clearing…"));
  if (!bridge.clearCaches(JSON.stringify(apps.map((a) => a.id)))) {
    before = null;
    toast("That did not start. Try again.");
    draw();
  }
}

/** What really went, measured again: never what was merely pressed. */
function result(all) {
  const left = all.filter((a) => before.asked.has(a.id) && a.cache >= SMALL).sort((a, b) => b.cache - a.cache);
  const freed = Math.max(0, before.bytes - sum(all.filter((a) => before.asked.has(a.id))));
  before = null;
  // Pressed but still there: Android keeps that part, and pressing by hand would not change it.
  const pressed = new Set(JSON.parse(bridge.clearedApps()));
  // Home counts it with everything else that was cleaned.
  if (freed > 0) invoke("cache_cleared", { items: pressed.size, freed }).catch((error) => toast(String(error)));
  const missed = left.filter((a) => !pressed.has(a.id));
  const kept = left.filter((a) => pressed.has(a.id));
  show(el("div", { className: "result" },
    el("h1", {}, freed ? `${bytes(freed)} freed` : "Nothing was cleared"),
    kept.length > 0 && el("p", { className: "lead" }, `Android keeps ${bytes(sum(kept))} for ${kept.map((a) => a.name).join(", ")}. You don't need to do anything.`),
    missed.length > 0 && el("p", { className: "lead" }, "These were not cleared. Open one to clear it by hand."),
    ...fold("cacheleft", missed.map((a) => el("div", { className: "row" }, el("div", { className: "grow" }, el("b", {}, a.name)), el("span", { className: "size" }, bytes(a.cache)),
      button("Open", () => bridge.appPage(a.id))))),
    el("div", { className: "buttons" }, button("Finish", () => { leave(); go("home"); }, { main: true }), button("Clean more", leave))));
}

// Back from Settings: something was allowed, or the clearing is over.
document.addEventListener("visibilitychange", () => {
  if (document.hidden || !page?.isConnected || $("clean").hidden) return;
  if (before ? !bridge.clearing() : !page.querySelector("input, .result")) draw();
});
