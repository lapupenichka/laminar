import { useState } from "react";

export function readStored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writeStored(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {}
}

export function useStored<V extends number | boolean>(key: string, initial: V): [V, (v: V) => void] {
  const [value, setValue] = useState<V>(() => {
    const saved = Number(readStored(key) ?? NaN);
    if (Number.isNaN(saved)) return initial;
    return (typeof initial === "boolean" ? saved !== 0 : saved) as V;
  });
  const set = (v: V) => {
    setValue(v);
    writeStored(key, String(Number(v)));
  };
  return [value, set];
}
