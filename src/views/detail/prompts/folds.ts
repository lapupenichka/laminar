import { create } from "zustand";
import { placePath } from "../../../lib/prompts";
import type { Place } from "../../../lib/types";

const useFolds = create<Record<string, boolean>>(() => ({}));

function keyFor(place: Place, section: number | null): string {
  return section == null ? placePath(place) : `${placePath(place)}/${section}`;
}

export function unfold(place: Place, section: number | null) {
  useFolds.setState({ [keyFor(place, section)]: true });
}

export function useFold(place: Place, section: number | null, initial: boolean): [open: boolean, toggle: () => void] {
  const key = keyFor(place, section);
  const open = useFolds((s) => s[key] ?? initial);
  return [open, () => useFolds.setState({ [key]: !open })];
}
