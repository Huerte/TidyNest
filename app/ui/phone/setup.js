// Everything a phone adds to the page. The Windows build leaves this folder out.
import { $, back, here, invoke, openBin } from "../js/dom.js";
import { bridge } from "../js/device.js";
import { showBin } from "./bin.js";

const add = (where, place, html) => document.querySelector(where).insertAdjacentHTML(place, html);
add("#home", "afterbegin", `<div class="corner">
    <button data-link="coffee" aria-label="Buy me a coffee"><i data-icon="coffee"></i></button>
    <button data-go="settings" aria-label="Menu"><i data-icon="menu"></i></button>
  </div>`);
add("#settings .menu", "afterbegin", `<button id="show-bin"><i data-icon="bin"></i><span class="grow"><b>Bin</b><small>Put back what you removed</small></span><i data-icon="next"></i></button>`);
add("#settings", "afterend", `<main id="bin" hidden><h1>Bin</h1><div id="bin-body"></div></main>`);
add("#drop", "beforebegin", `<div id="access" hidden>
  <img src="logo.svg" alt="">
  <h1>Allow TidyNest to see your files</h1>
  <p>It needs this to find, tidy, zip and clean. Nothing leaves your phone.</p>
  <ol>
    <li>Tap <b>Allow access</b> below.</li>
    <li>Switch on <b>Allow access to manage all files</b>.</li>
    <li>Press Back to return here.</li>
  </ol>
  <button id="allow" class="button main large">Allow access</button>
</div>
<dialog id="picker"></dialog>`);

// The page stays hidden until main.js is done, so it never shows without its looks.
await new Promise((done) => {
  const sheet = Object.assign(document.createElement("link"), { rel: "stylesheet", href: "phone/phone.css", onload: done, onerror: done });
  document.head.append(sheet);
});

/** Called by main.js once the shared page is wired up. */
export function run({ start, working, inside, on, inner }) {
  $("bin").addEventListener("enter", showBin);
  document.documentElement.classList.add("phone");
  for (const node of document.querySelectorAll("[data-device]")) node.textContent = node.dataset.device;
  for (const node of document.querySelectorAll(".desktop")) node.remove();
  $("show-bin").onclick = openBin;
  // The phone's back button, asked by MainActivity.kt: one step at a time.
  // Close what is on top, then leave a page's inner screen, then go to the page before.
  window.goBack = () => {
    const dialog = document.querySelector("dialog[open]");
    if (dialog) {
      const up = dialog.querySelector("[data-up]");
      up ? up.click() : dialog.close();
      return true;
    }
    const page = here();
    if (inner[page]?.()) return true;
    if (page === "home") return false;
    if (start[page] && !working(page) && $(`${page}-body`).firstChild && !inside(page, ".menu")) start[page]();
    else back();
    return true;
  };

  // Nothing can be listed until Android is told to allow it.
  const allowed = () => !bridge || bridge.hasAccess();
  if (!allowed()) {
    $("access").hidden = false;
    $("allow").onclick = () => bridge.askAccess();
  }
  let looked = Date.now();
  document.addEventListener("visibilitychange", async () => {
    if (document.hidden || !allowed()) return;
    const justAllowed = !$("access").hidden;
    $("access").hidden = true;
    // No watcher on a phone: look again when coming back after a while.
    if (justAllowed || Date.now() - looked > 10 * 60_000) {
      looked = Date.now();
      await invoke("rescan");
      // Home was drawn before there was anything to see.
      if (on("home")) $("home").dispatchEvent(new Event("enter"));
    }
  });
}
