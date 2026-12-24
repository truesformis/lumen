// Apply the saved appearance before React mounts to avoid a theme flash.
// Kept in a module (not an inline script) so the webview can run with a
// strict Content Security Policy.
try {
  const preference = localStorage.getItem("lumen.theme") || "system";
  const systemDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
  const theme =
    preference === "light" || preference === "dark"
      ? preference
      : systemDark
        ? "dark"
        : "light";
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.colorScheme = theme;
  if (!("__TAURI_INTERNALS__" in window)) {
    document.documentElement.classList.add("browser-preview");
  }
} catch {
  document.documentElement.dataset.theme = "dark";
}
