// The private cache of other apps, on a phone. Sizes come from Android; CacheHelper.kt presses "Clear cache" in Settings.
import { bridge } from "../js/device.js";
import { $, bytes, button, confirm, count, el, fold, go, invoke, step, title, toast, waiting } from "../js/dom.js";

// Smaller ones would only make it take longer.
const SMALL = 5e6;
let page = null;
let before = null;
// What was chosen when the helper still had to be switched on.
let waitingFor = null;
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
  waitingFor = null;
  draw();
}

async function draw() {
  step("clean");
  if (!bridge.canSeeSizes()) {
    show(title("Allow one thing first", "So TidyNest can see how much cache each app has."),
      el("ol", {}, el("li", {}, "Tap ", el("b", {}, "Allow"), "."), el("li", {}, "Switch TidyNest on."), el("li", {}, "Press Back.")),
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
  show(title(`${bytes(sum(apps))} of cache`, "Your files and sign-ins stay."),
    el("details", {}, el("summary", {}, `Choose apps (${apps.length})`),
      el("label", { className: "row select-all" }, all, el("div", { className: "grow" }, el("b", {}, "Select all"))),
      ...rows),
    el("div", { className: "foot" }, button("Back", leave), total, start));
  update();
}

/** Asks for the helper, saying what is different when the phone switched it off by itself. */
async function askForHelper() {
  const stuck = bridge.helperSwitchedOn();
  const lost = !stuck && localStorage.getItem("helper-was-on");
  const question = stuck ? "Switch the helper off and on" : lost ? "Your phone switched the helper off" : "Switch on the helper";
  const lines = [
    stuck ? ["refresh", "It is on, but not running", "Turning it off and on starts it again."]
      : lost ? ["stay", "Phones do this to save battery", "It happens when TidyNest is closed from the recent apps."]
        : ["check", "It taps “Clear cache” for you", "Only in Settings, and only when you ask."],
    ["settings", "On the next screen", "Tap TidyNest, switch on “Use TidyNest”, then press Back."],
  ];
  return confirm(question, lines, "Open Settings");
}

/** Right after coming back, Android may need a moment to start the helper. */
async function helperReady() {
  for (let tries = 0; tries < 12 && !bridge.helperOn() && bridge.helperSwitchedOn(); tries++) await new Promise((done) => setTimeout(done, 200));
  return bridge.helperOn();
}

async function clear(apps) {
  if (!(await helperReady())) {
    if (await askForHelper()) {
      waitingFor = apps;
      bridge.askHelper();
    }
    return;
  }
  waitingFor = null;
  localStorage.setItem("helper-was-on", "1");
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
    kept.length > 0 && el("p", { className: "lead" }, `Android keeps ${bytes(sum(kept))} of ${count(kept.length, "app", "apps")}. That is normal, and there is nothing you need to do.`),
    missed.length > 0 && el("p", { className: "lead" }, `${count(missed.length, "app was", "apps were")} not cleared. Open one to clear it by hand.`),
    ...fold("cacheleft", missed.map((a) => el("div", { className: "row" }, el("div", { className: "grow" }, el("b", {}, a.name)), el("span", { className: "size" }, bytes(a.cache)),
      button("Open", () => bridge.appPage(a.id))))),
    el("div", { className: "buttons" }, button("Finish", () => { leave(); go("home"); }, { main: true }), button("Clean more", leave))));
}

// Back from Settings: something was allowed, or the clearing is over.
document.addEventListener("visibilitychange", async () => {
  if (document.hidden || !page?.isConnected || $("clean").hidden) return;
  // Back from switching the helper on: carry on with what was asked, without a second tap.
  if (waitingFor) {
    const apps = waitingFor;
    waitingFor = null;
    if (await helperReady()) clear(apps);
    return;
  }
  if (before ? !bridge.clearing() : !page.querySelector("input, .result")) draw();
});
