import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { watchConfig } from "./lib/draft";
import { initPrefs } from "./lib/prefs";
import { boot } from "./lib/store";
import "./styles.css";

initPrefs();
watchConfig();
void boot();

window.addEventListener("contextmenu", (e) => {
  const text = (e.target as Element).closest("input, textarea, .selectable, .cm-editor");
  if (!text && !import.meta.env.DEV) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
