import { create } from "zustand";
import { type T, translate } from "../i18n";
import { api, errorText, inTauri, onEngineEvent } from "./api";
import { type Draft, mergeDrafts, same } from "./merge";
import { usePrefs } from "./prefs";
import { useApp } from "./store";
import { toast } from "./toast";
import type { Config, Preset, RewriteRule, RuleError, SaveOutcome } from "./types";

export type { Draft } from "./merge";

export type Selection = { kind: "preset"; id: number } | { kind: "overrides" } | null;

export const useDraft = create<{ draft: Draft | null; sel: Selection }>(() => ({ draft: null, sel: null }));

export function newRule(): RewriteRule {
  return { enabled: true, name: "", scope: "AllText", is_regex: false, find: "", replace: "" };
}

export function fromConfig(c: Config): Draft {
  return { presets: c.presets, default_preset: c.default_preset, overrides: c.overrides, next_id: c.next_id };
}

function sameDraft(a: Draft, b: Draft): boolean {
  return same({ ...a, next_id: 0 }, { ...b, next_id: 0 });
}

export function useRulesDirty(): boolean {
  const draft = useDraft((s) => s.draft);
  const config = useApp((s) => s.config);
  return draft != null && !sameDraft(draft, fromConfig(config));
}

export function editDraft(change: (d: Draft) => void) {
  const draft = structuredClone(useDraft.getState().draft ?? fromConfig(useApp.getState().config));
  change(draft);
  useDraft.setState({ draft });
}

export function editPreset(id: number, change: (p: Preset) => void) {
  editDraft((d) => {
    const preset = d.presets.find((p) => p.id === id);
    if (preset) change(preset);
  });
}

function adopt(rev: number, config: Config, ruleErrors: RuleError[], base: Draft) {
  if (rev <= useApp.getState().configRev) return;
  useApp.setState({ configRev: rev, config, ruleErrors });
  const { draft, sel } = useDraft.getState();
  if (!draft) return;
  const moved = new Map<number, number>();
  const theirs = fromConfig(config);
  const next = mergeDrafts(base, draft, theirs, moved);
  const id = sel?.kind === "preset" ? moved.get(sel.id) : undefined;
  useDraft.setState({
    draft: sameDraft(next, theirs) ? null : next,
    sel: id != null ? { kind: "preset", id } : sel,
  });
}

export function adoptAnswer(out: SaveOutcome, base?: Draft) {
  adopt(out.rev, out.config, out.rule_errors, base ?? fromConfig(useApp.getState().config));
}

export async function saveConfig(edit: (c: Config) => Config): Promise<string | null> {
  for (;;) {
    const { config, configRev } = useApp.getState();
    const sent = edit(config);
    const out = await api.saveConfig(configRev, sent);
    adoptAnswer(out, out.saved ? fromConfig(sent) : undefined);
    if (out.saved) return out.error;
  }
}

export async function saveDraft(t: T) {
  if (!useDraft.getState().draft) return;
  let error: string | null;
  try {
    error = await saveConfig((c) => ({ ...c, ...useDraft.getState().draft }));
  } catch (e) {
    error = errorText(e);
  }
  const broken = useApp.getState().ruleErrors.length;
  if (error) toast(t("rules.saveFailed", { error }), "error");
  else if (broken) toast(t("rules.savedWithErrors", { n: broken }), "error");
  else toast(t("rules.saved"), "success");
}

export function watchConfig() {
  if (!inTauri) return;
  void onEngineEvent((e) => {
    if (e.type !== "config") return;
    adopt(e.rev, e.config, e.rule_errors, fromConfig(useApp.getState().config));
    toast(translate(usePrefs.getState().lang, "toast.changedBy", { by: e.by }));
  });
}
