import type { T } from "../../../i18n";
import { kindLabel, partLabel } from "../../../lib/prompts";
import type { PromptKind, PromptState, PromptView } from "../../../lib/types";

export interface Unit {
  id: number;
  n: number;
  p: PromptView;
  section: number | null;
}

interface Texts {
  state: PromptState;
  before: string;
  after: string;
  rules: number[];
}

export function textsOf({ p, section }: Unit): Texts {
  const next = p.state === "removed" ? "" : (p.next ?? p.text);
  if (section == null) return { state: p.state, before: p.text, after: next, rules: p.rules };
  const s = p.sections[section];
  return { state: s.state, before: p.text.slice(...s.at), after: next.slice(...s.next_at), rules: s.rules };
}

export function unitName({ p, section }: Unit, t: T): string {
  if (section == null) return kindLabel(p.kind, t);
  const s = p.sections[section];
  return s.key || p.text.startsWith("#", s.at[0]) ? partLabel(s, t) : t("section.intro");
}

export function warningFor(kind: PromptKind, t: T): string | null {
  return kind === "billing" ? t("prompts.billingWarning") : kind === "identity" ? t("prompts.identityWarning") : null;
}
