// Text size and colours, remembered on this PC.
import { android, bridge } from "./device.js";
import { $ } from "./dom.js";

const system = matchMedia("(prefers-color-scheme: dark)");
const read = (key, fallback) => localStorage.getItem(key) ?? fallback;

function apply() {
  document.documentElement.style.fontSize = `${read("size", "16")}px`;
  const theme = read("theme", "auto");
  const colours = theme === "auto" ? (system.matches ? "dark" : "light") : theme;
  document.documentElement.dataset.theme = colours;
  bridge?.bars(colours === "dark", theme);
  // The Windows title bar follows too, or a light app sits under a dark bar. null means "as Windows is".
  if (!android) window.__TAURI__.window?.getCurrentWindow().setTheme(theme === "auto" ? null : theme);
}

for (const [box, key, fallback] of [["text-size", "size", "16"], ["theme", "theme", "auto"]]) {
  for (const input of $(box).querySelectorAll("input")) {
    input.checked = input.value === read(key, fallback);
    input.onchange = () => { localStorage.setItem(key, input.value); apply(); };
  }
}
system.addEventListener("change", apply);
apply();
