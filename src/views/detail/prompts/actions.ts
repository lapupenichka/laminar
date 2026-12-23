import { create } from "zustand";
import type { T } from "../../../i18n";
import { api } from "../../../lib/api";
import { adoptAnswer } from "../../../lib/draft";
import { samePlace } from "../../../lib/prompts";
import { ask, copyWithToast, toast, toastError } from "../../../lib/toast";
import type { Place, PromptChange, RewriteRule } from "../../../lib/types";
import { unfold } from "./folds";
import { type Unit, textsOf, unitName, warningFor } from "./unit";

export async function change(u: Unit, what: PromptChange, t: T): Promise<boolean> {
  try {
    const out = await api.editPrompt({ id: u.id, place: u.p.place, section: u.section, change: what });
    adoptAnswer(out);
    if (out.error) {
      toast(t("rules.saveFailed", { error: out.error }), "error");
      return true;
    }
    const preset = out.config.presets.find((p) => p.id === out.preset_id)?.name || t("rules.untitled");
    if (!out.added) toast(t("prompts.restoredText"), "success");
    else toast(t(out.added.action === "Remove" ? "prompts.removedIn" : "prompts.savedIn", { preset }), "success");
    for (const [mark, value] of out.fixed) toast(t("prompts.fixed", { mark, value }), "info", 12_000);
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

export async function remove(u: Unit, t: T) {
  const body = u.section == null ? warningFor(u.p.kind, t) : null;
  if (body) {
    const ok = await ask({ title: t("prompts.removeTitle", { name: unitName(u, t) }), body, confirm: t("prompts.remove"), danger: true });
    if (!ok) return;
  }
  await change(u, { do: "remove" }, t);
}

export function askAgent(u: Unit, t: T) {
  const part = `${u.id}:${u.n + 1}${u.section == null ? "" : `.${u.section + 1}`}`;
  void copyWithToast(t("prompts.askText", { part, name: unitName(u, t) }), t("prompts.askCopied"), 4000);
}

export interface Editing {
  id: number;
  place: Place;
  section: number | null;
  text: string;
  whole: boolean;
  start: { text: string; whole: boolean };
  removed: boolean;
}

export const useEditing = create<{ now: Editing | null }>(() => ({ now: null }));

export function useEditedSection(id: number, place: Place): number | null | undefined {
  return useEditing(({ now }) => (now?.id === id && samePlace(now.place, place) ? now.section : undefined));
}

const SHORT = 200;

export async function startEditing(u: Unit, rules: RewriteRule[], t: T) {
  if (!(await stopEditing(t))) return;
  const { state, before, after, rules: own } = textsOf(u);
  const removed = state === "removed";
  const raw = removed ? before : after;
  const text = u.section == null ? raw : raw.trimEnd();
  const whole = text.length <= SHORT || own.some((i) => rules[i]?.action === "Set");
  unfold(u.p.place, u.section);
  useEditing.setState({ now: { id: u.id, place: u.p.place, section: u.section, text, whole, start: { text, whole }, removed } });
}

export async function stopEditing(t: T): Promise<boolean> {
  const { now } = useEditing.getState();
  if (now && now.text !== now.start.text) {
    const ok = await ask({ title: t("prompts.discardTitle"), body: t("prompts.discardBody"), confirm: t("prompts.discard"), danger: true });
    if (!ok) return false;
  }
  useEditing.setState({ now: null });
  return true;
}
