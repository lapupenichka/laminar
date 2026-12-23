import { useCallback } from "react";
import { fmtInt } from "../lib/format";
import { type Lang, usePrefs } from "../lib/prefs";
import { en } from "./en";
import { ru } from "./ru";

export type Entry = string | ({ other: string } & Partial<Record<Intl.LDMLPluralRule, string>>);
export type Key = keyof typeof en;
type Vars = Record<string, string | number>;

const dicts: Record<Lang, Record<Key, Entry>> = { en, ru };
const plurals: Record<Lang, Intl.PluralRules> = { en: new Intl.PluralRules("en"), ru: new Intl.PluralRules("ru") };

export function translate(lang: Lang, key: Key, vars: Vars = {}): string {
  const entry = dicts[lang][key];
  const text = typeof entry === "string" ? entry : (entry[plurals[lang].select(Number(vars.n))] ?? entry.other);
  return text.replace(/\{(\w+)\}/g, (mark, name: string) => {
    const v = vars[name] ?? mark;
    return name === "n" && typeof v === "number" ? fmtInt(v, lang) : String(v);
  });
}

export type T = (key: Key, vars?: Vars) => string;

export function useT(): T {
  const lang = useLang();
  return useCallback((key, vars) => translate(lang, key, vars), [lang]);
}

export function useLang(): Lang {
  return usePrefs((s) => s.lang);
}
