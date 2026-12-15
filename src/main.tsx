import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { initI18n, reloadOnLanguageChange } from "./i18n";
import "./styles.css";

// The webview's own right-click menu (Back, Reload, Print...) does not belong in the app:
// only text fields keep it, for cut, copy and paste. The app's own menus open on their own.
document.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement | null;
  if (!t?.closest("input, textarea, [contenteditable='true']")) e.preventDefault();
});

initI18n().then(() => {
  reloadOnLanguageChange();
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
});
