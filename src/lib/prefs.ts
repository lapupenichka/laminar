import { getCurrentWindow } from "@tauri-apps/api/window";
import { create } from "zustand";
import { inTauri } from "./api";
import { readStored, writeStored } from "./stored";

export type ThemePref = "system" | "dark" | "light";
export type Lang = "en" | "ru";

const THEME_KEY = "laminar.theme";
const LANG_KEY = "laminar.lang";

const systemIsLight = window.matchMedia("(prefers-color-scheme: light)");

function initialLang(): Lang {
  const saved = readStored(LANG_KEY);
  if (saved === "en" || saved === "ru") return saved;
  return navigator.language.toLowerCase().startsWith("ru") ? "ru" : "en";
}

function initialTheme(): ThemePref {
  const saved = readStored(THEME_KEY);
  return saved === "dark" || saved === "light" ? saved : "system";
}

export const usePrefs = create<{ theme: ThemePref; lang: Lang }>(() => ({ theme: initialTheme(), lang: initialLang() }));

function applyTheme(pref: ThemePref) {
  const theme = pref !== "system" ? pref : systemIsLight.matches ? "light" : "dark";
  document.documentElement.setAttribute("data-theme", theme);
  if (inTauri) getCurrentWindow().setTheme(pref === "system" ? null : pref).catch(() => {});
}

export function setTheme(theme: ThemePref) {
  writeStored(THEME_KEY, theme);
  usePrefs.setState({ theme });
  applyTheme(theme);
}

export function setLang(lang: Lang) {
  writeStored(LANG_KEY, lang);
  document.documentElement.setAttribute("lang", lang);
  usePrefs.setState({ lang });
}

export function initPrefs() {
  const { theme, lang } = usePrefs.getState();
  document.documentElement.setAttribute("lang", lang);
  applyTheme(theme);
  systemIsLight.addEventListener("change", () => applyTheme(usePrefs.getState().theme));
}
