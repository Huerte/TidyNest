// Small pictures of photos and videos, asked for only when they come into view.
import { android, bridge } from "./device.js";
import { el } from "./dom.js";
import { fileIcon } from "./kinds.js";

const made = new Map(); // path and size -> data, so going back is instant
const queue = [];
const wanted = new WeakMap();
let busy = null;
let tickets = 0;

const fill = (face, src) => face.replaceChildren(el("img", { src, alt: "", onerror: (e) => e.target.remove() }));

/** One at a time, newest wishes first: what is on the screen now matters most. */
function next() {
  if (busy) return;
  const job = queue.pop();
  if (!job) return;
  if (!job.face.isConnected) return next();
  busy = { ...job, ticket: ++tickets };
  bridge.thumbnail(job.path, job.size, busy.ticket);
}

window.thumbDone = (ticket, data) => {
  if (busy?.ticket !== ticket) return;
  if (data) {
    made.set(`${busy.size}:${busy.path}`, data);
    if (made.size > 300) made.delete(made.keys().next().value);
    fill(busy.face, data);
  }
  busy = null;
  next();
};

const seen = new IntersectionObserver((entries) => {
  for (const { isIntersecting, target } of entries) {
    if (!isIntersecting) continue;
    seen.unobserve(target);
    queue.push({ face: target, ...wanted.get(target) });
  }
  next();
}, { rootMargin: "200px" });

/** Puts a picture of `item` into `face`, which keeps its icon when there is none to show. */
export function thumbnail(face, item, size) {
  const kind = item.is_dir ? "folder" : fileIcon(item.name);
  if (kind !== "picture" && kind !== "video") return;
  if (!android) {
    // A PC draws pictures itself; videos keep their icon.
    const address = window.__TAURI__.core.convertFileSrc;
    if (kind === "picture" && address) face.replaceChildren(el("img", { src: address(item.path), alt: "", loading: "lazy", onerror: (e) => e.target.remove() }));
    return;
  }
  if (!bridge?.thumbnail) return;
  const have = made.get(`${size}:${item.path}`);
  if (have) return fill(face, have);
  wanted.set(face, { path: item.path, size });
  seen.observe(face);
}
