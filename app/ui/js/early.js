// Runs before the first paint, so a dark app does not flash white and nothing half-made shows.
// look.js does the rest; main.js takes "starting" away once the page is complete.
{
  const theme = localStorage.getItem("theme") ?? "auto";
  const dark = theme === "auto" ? matchMedia("(prefers-color-scheme: dark)").matches : theme === "dark";
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  document.documentElement.classList.add("starting");
}
