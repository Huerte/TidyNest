// Makes the pictures in the docs: the Windows window with the phone app in front of it, with made-up data.
// With an output folder it also draws the plain screens, to check a UI change.
// Needs only Node 22+ and Microsoft Edge:   node tools/screenshots.mjs [output folder]
import { spawn } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const out = process.argv[2] ?? join(root, "docs", "images");
mkdirSync(out, { recursive: true });

const GB = 2 ** 30, MB = 2 ** 20;
const day = 86400, now = Math.floor(Date.now() / 1000);
const home = "C:\\Users\\Ana";
const item = (id, kind, name, place, size, days, more = {}) => ({
  id, kind, name, place, size, used: days ? now - days * day : 0, original: "",
  ticked: ["temp", "browser", "apps", "crashes"].includes(kind), recycles: ["copies", "large", "installers", "unfinished"].includes(kind), ...more,
});
const slice = (kind, size, files, biggest = []) => ({ kind, bytes: size * GB, files, biggest });
const move = (id, name, folder, reason, is_dir = false) => ({ id, name, folder, reason, is_dir, status: "move" });
const answers = {
  dashboard: {
    space: { free: 61 * GB, total: 476 * GB },
    history: {
      freed: 12.6 * GB, saved: 3.4 * GB, recycled: 4.1 * GB, cleaned_items: 58, tidied_items: 1284,
      kinds: { temp: 3.2 * GB, browser: 5.9 * GB, apps: 1.7 * GB, projects: 1.8 * GB, large: 4.1 * GB },
      recent: [
        { when: now - 600, action: "clean", items: 9, freed: 2.4 * GB, recycled: 0 },
        { when: now - day, action: "tidy", items: 212, freed: 0, recycled: 0 },
        { when: now - 9 * day, action: "clean", items: 14, freed: 3.1 * GB, recycled: 4.1 * GB },
      ],
    },
  },
  space_map: [slice("Pictures", 58, 21400), slice("Videos", 122, 310, [
    { name: "Beach trip.mp4", path: `${home}\\Videos\\Beach trip.mp4`, size: 6.2 * GB },
    { name: "Graduation day.mp4", path: `${home}\\Videos\\Graduation day.mp4`, size: 4.8 * GB }]),
    slice("Music", 14, 2900), slice("Documents", 19, 8800), slice("Archives", 12, 160), slice("Apps", 9, 71), slice("Other", 26, 50100), slice("System", 155, 0)],
  old_things: [
    { id: 0, kind: "project", name: "school-website", place: `${home}\\Documents\\Code\\school-website`, size: 1.8 * GB, saves: 960 * MB, used: now - 420 * day },
    { id: 1, kind: "folder", name: "Thesis drafts", place: `${home}\\Documents\\Thesis drafts`, size: 640 * MB, saves: 210 * MB, used: now - 300 * day },
    { id: 2, kind: "documents", name: "Old documents in Downloads", place: `${home}\\Downloads`, size: 190 * MB, saves: 46 * MB, used: now - 500 * day }],
  can_undo: true,
  quick_folders: ["Downloads", "Desktop", "Documents"].map((name) => ({ name, path: `${home}\\${name}` })),
  index_status: { items: 684210, scanning: false, scanned: 684210, complete: true },
  preview: { items: [
    move(0, "Screenshot 2026-03-01.png", "Pictures/Screenshots/2026", "Screenshot"), move(1, "Screenshot 2026-03-04.png", "Pictures/Screenshots/2026", "Screenshot"),
    move(2, "IMG_20260214.jpg", "Pictures/Camera/2026", "Camera or phone photo"), move(3, "Electric bill invoice.pdf", "Documents/Receipts and Invoices", "Name says it is a receipt or bill"),
    move(4, "Biology module 3.docx", "Documents/School", "Name looks like schoolwork"), move(5, "song.mp3", "Music", "Sorted by file type"),
    move(6, "my-website", "Projects", "Website folder, moved as one piece", true),
    { id: 7, name: "data.xyz", folder: "Other", reason: "Unknown kind of file", status: "review" },
    { id: 8, name: "Chrome.lnk", folder: "", reason: "Shortcut", status: "keep" }] },
  clean_check: [
    item(0, "browser", "Google Chrome", `${home}\\AppData\\Local\\Google\\Chrome`, 1.9 * GB), item(1, "temp", "Temporary files left by apps", `${home}\\AppData\\Local\\Temp`, 860 * MB),
    item(2, "apps", "Discord", `${home}\\AppData\\Roaming\\discord`, 420 * MB), item(3, "large", "Old game backup.zip", `${home}\\Documents\\Old game backup.zip`, 7.4 * GB, 420),
    item(4, "installers", "PhotoEditorSetup.exe", `${home}\\Downloads\\PhotoEditorSetup.exe`, 310 * MB, 200), item(5, "projects", "shop: node_modules", "D:\\Code\\shop\\node_modules", 640 * MB, 150)],
  find: ["Beach photos 2026", "beach sunset.jpg", "Beach trip.mp4", "beach-house receipt.pdf"].map((name, i) => ({
    name, path: `${home}\\${["Pictures", "Pictures", "Videos", "Documents"][i]}\\${name}`, size: [0, 3.4 * MB, 6.2 * GB, 210000][i], modified: now - [1, 1, 40, 90][i] * day, is_dir: i === 0 })),
};

const sd = "/storage/emulated/0";
const phoneAnswers = {
  ...answers,
  dashboard: {
    space: { free: 8.6 * GB, total: 48.8 * GB },
    history: { freed: 620 * MB, saved: 340 * MB, recycled: 1.1 * GB, cleaned_items: 21, tidied_items: 96, kinds: { apps: 620 * MB, installers: 1.1 * GB },
      recent: [{ when: now - 600, action: "clean", items: 9, freed: 620 * MB, recycled: 0 }, { when: now - day, action: "tidy", items: 96, freed: 0, recycled: 0 }] },
  },
  space_map: [slice("Pictures", 6.4, 3100), slice("Videos", 11.5, 120), slice("Music", 1.8, 410), slice("Documents", 0.9, 620), slice("Apps", 1.3, 14), slice("Other", 2.2, 900), slice("System", 16.1, 0)],
  old_things: [
    { id: 0, kind: "folder", name: "School 2024", place: `${sd}/Documents/School 2024`, size: 410 * MB, saves: 150 * MB, used: now - 500 * day },
    { id: 1, kind: "documents", name: "Old documents in Download", place: `${sd}/Download`, size: 96 * MB, saves: 30 * MB, used: now - 420 * day }],
  quick_folders: [["Downloads", "Download"], ["Camera", "DCIM"], ["Documents", "Documents"]].map(([name, folder]) => ({ name, path: `${sd}/${folder}` })),
  index_status: { items: 21540, scanning: false, scanned: 21540, complete: true },
  clean_check: [
    item(0, "apps", "Messaging app", `${sd}/Android/media`, 320 * MB), item(1, "temp", "Picture thumbnails", `${sd}/DCIM/.thumbnails`, 180 * MB),
    item(2, "installers", "game.apk", `${sd}/Download/game.apk`, 410 * MB, 200), item(3, "large", "Old recording.mp4", `${sd}/Movies/Old recording.mp4`, 1.4 * GB, 420)],
  find: [["Beach photos", "Pictures", 0], ["beach sunset.jpg", "DCIM/Camera", 3.4 * MB], ["Beach trip.mp4", "Movies", 1.2 * GB], ["beach-house receipt.pdf", "Download", 210000]]
    .map(([name, folder, size], i) => ({ name, path: `${sd}/${folder}/${name}`, size, modified: now - [1, 1, 40, 90][i] * day, is_dir: i === 0 })),
};

// Pictures waiting to be put together, served to the page that does it.
const taken = new Map();
let scene = "";
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml" };
const server = createServer((req, res) => {
  if (req.url === "/scene") return res.writeHead(200, { "content-type": "text/html; charset=utf-8" }).end(scene);
  if (taken.has(req.url)) return res.writeHead(200, { "content-type": "image/png" }).end(taken.get(req.url));
  const path = req.url === "/" ? "/index.html" : new URL(req.url, "http://x").pathname;
  try {
    const body = readFileSync(join(root, "app", "ui", path));
    res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" }).end(body);
  } catch { res.writeHead(404).end(); }
}).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));

const profile = mkdtempSync(join(tmpdir(), "tidynest-shots-"));
const edge = spawn(`${process.env["ProgramFiles(x86)"]}\\Microsoft\\Edge\\Application\\msedge.exe`, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "about:blank"]);
const port = await new Promise((resolve) => edge.stderr.on("data", (d) => { const m = /127\.0\.0\.1:(\d+)/.exec(d); if (m) resolve(m[1]); }));
const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((p) => p.type === "page");
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
const waiting = new Map();
const problems = [];
let id = 0;
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) waiting.get(m.id)?.(m.result);
  else if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
};
const send = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const run = (expression) => send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
const click = (selector, text) => run(`[...document.querySelectorAll(${JSON.stringify(selector)})].find((b) => b.textContent.includes(${JSON.stringify(text)})).click()`);
const capture = async () => Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64");
const save = async (name) => writeFileSync(join(out, `${name}.png`), await capture());
const address = () => `http://127.0.0.1:${server.address().port}`;
const desktopAgent = (await send("Browser.getVersion")).userAgent;
const phoneAgent = "Mozilla/5.0 (Linux; Android 13; Pixel) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130 Mobile Safari/537.36";
let mock;

/** Waits for main.js to finish. A fixed pause is too short on a busy or slow computer. */
const ready = async () => {
  for (let i = 0; i < 300; i++) {
    const done = await run(`!window.__old && document.readyState === "complete" && !!window.__TAURI__ && !document.documentElement.classList.contains("starting")`);
    if (done.result?.value === true) return sleep(300);
    await sleep(100);
  }
  throw new Error("The page never finished loading.");
};

const open = async ({ theme = "dark", size = "16", width = 1040, height = 680, scale = 1.5, phone = false } = {}) => {
  await send("Emulation.setUserAgentOverride", { userAgent: phone ? phoneAgent : desktopAgent });
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
  if (mock) await send("Page.removeScriptToEvaluateOnNewDocument", { identifier: mock });
  mock = (await send("Page.addScriptToEvaluateOnNewDocument", { source: `
    const answers = ${JSON.stringify(phone ? phoneAnswers : answers)};
    window.__TAURI__ = { core: { invoke: async (name) => answers[name] ?? null }, event: { listen: async () => {} }, app: { getVersion: async () => "1.0.0" } };
    if (${phone}) window.Android = { hasAccess: () => true, bars() {}, canClearCache: () => true, open: () => "", link() {}, askAccess() {} };` })).identifier;
  await send("Emulation.setScrollbarsHidden", { hidden: true });
  await send("Page.navigate", { url: `${address()}/` });
  await ready();
  await run(`window.__old = true; localStorage.setItem("theme", "${theme}"); localStorage.setItem("size", "${size}"); location.reload()`);
  await ready();
};

/** How each picture's screen is reached, on either device. */
const SCREENS = {
  home: async () => {},
  tidy: async () => { await click("#home .tiles button", "Sort a folder"); await sleep(200); await click("#tidy .menu button", "Downloads"); },
  clean: async (phone) => { await click("nav button", "Clean"); await sleep(200); await click("#clean .menu button", "Junk files"); },
  files: async () => click("nav button", "Files"),
  find: async () => { await click("nav button", "Files"); await run(`box.value = "beach"; box.oninput()`); await sleep(300); },
  zip: async () => run(`document.querySelector('[data-go="zip"]').click()`),
  settings: async () => run(`document.querySelector('[data-go="settings"]').click()`),
};

/** Takes the same screen on the PC and on the phone. */
async function pair(name, theme) {
  for (const phone of [false, true]) {
    await open(phone ? { theme, phone, width: 360, height: 752, scale: 2 } : { theme });
    await SCREENS[name](phone);
    await sleep(400);
    taken.set(`/${phone ? "phone" : "pc"}.png`, await capture());
  }
}

const logo = () => `data:image/svg+xml;base64,${readFileSync(join(root, "app", "ui", "logo.svg")).toString("base64")}`;

/** A window at the back and a phone in front, at the lower right. */
async function compose(file, theme, { width, height, pc, phone, extra = "" }) {
  const dark = theme === "dark";
  const c = dark
    ? { back: "radial-gradient(ellipse at 15% 100%, #12325f 0, #0c0f16 62%)", bar: "#2b2b2b", ink: "#f2f2f2", soft: "#a9b4c7", mute: "#7d889b", edge: "#2c3548", status: "#202020" }
    : { back: "radial-gradient(ellipse at 15% 100%, #c9dcf7 0, #eef2f8 62%)", bar: "#f3f3f3", ink: "#14171d", soft: "#424b5c", mute: "#667085", edge: "#c3cbd8", status: "#ffffff" };
  const at = (box) => `left:${box.x}px;top:${box.y}px;width:${box.w}px`;
  scene = `<!doctype html><meta charset="utf-8"><style>
    body { margin: 0; width: ${width}px; height: ${height}px; overflow: hidden; position: relative; background: ${c.back}; color: ${c.ink}; font-family: "Segoe UI Variable Display", "Segoe UI", sans-serif; }
    .pc, .phone { position: absolute; box-shadow: 0 24px 60px #0007; }
    .pc { border-radius: 10px; overflow: hidden; border: 1px solid ${c.edge}; }
    .bar { display: flex; align-items: center; justify-content: space-between; height: 34px; padding: 0 0 0 12px; background: ${c.bar}; font-size: 13px; }
    .bar span { font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets"; font-size: 10px; letter-spacing: 34px; }
    img { display: block; width: 100%; }
    .phone { border: 7px solid ${c.edge}; border-radius: 30px; overflow: hidden; background: ${c.status}; }
    .status { display: flex; justify-content: space-between; align-items: center; padding: 0 16px; height: 24px; font: 600 11px Roboto, "Segoe UI", sans-serif; }
    .battery { width: 19px; height: 9px; border-radius: 2px; background: ${c.ink}; }
    .title { position: absolute; }
  </style>
  <div class="pc" style="${at(pc)}"><div class="bar">TidyNest<span>&#xE921;&#xE922;&#xE8BB;</span></div><img src="/pc.png"></div>
  <div class="phone" style="${at(phone)}"><div class="status">9:41<i class="battery"></i></div><img src="/phone.png"></div>
  ${extra.replaceAll("{soft}", c.soft).replaceAll("{mute}", c.mute)}`;
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1.5, mobile: false });
  await send("Page.navigate", { url: `${address()}/scene` });
  await sleep(600);
  await save(file);
}

const feature = { width: 1280, height: 760, pc: { x: 36, y: 40, w: 980 }, phone: { x: 990, y: 172, w: 248 } };
const hero = {
  width: 1280, height: 480, pc: { x: 612, y: 38, w: 580 }, phone: { x: 1052, y: 118, w: 190 },
  extra: `<img src="${logo()}" style="position:absolute;left:60px;top:126px;width:128px">
    <div class="title" style="left:214px;top:114px">
      <div style="font-size:82px;font-weight:700;line-height:1.1">Tidy<span style="color:#4f96f5">Nest</span></div>
      <div style="font-size:26px;line-height:1.4;color:{soft};margin-top:8px">A tidy PC and phone,<br>without knowing computers.</div>
      <div style="font-size:19px;color:{mute};margin-top:18px">Windows &nbsp;·&nbsp; Android phone</div>
    </div>`,
};

await send("Runtime.enable");
await send("Page.enable");

await pair("home", "dark");
await compose("hero", "dark", hero);
await compose("home", "dark", feature);
for (const name of ["tidy", "files", "find", "clean", "zip", "settings"]) {
  await pair(name, "dark");
  await compose(name, "dark", feature);
}
await pair("home", "light");
await compose("home-light", "light", feature);

if (process.argv[2]) {
  // Extra looks for checking: the biggest text, in a small window and on a phone.
  await open({ size: "21", width: 640, height: 760 }); await save("check-large-text");
  await open({ size: "21", phone: true, width: 360, height: 752, scale: 2 }); await save("check-large-text-phone");
}
await send("Browser.close");
server.close();
await new Promise((r) => (edge.exitCode === null ? edge.once("exit", r) : r()));
try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); } catch { /* Edge may hold it a moment longer */ }
if (problems.length) { console.error(problems.join("\n")); process.exitCode = 1; }
