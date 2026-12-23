import type { T } from "../i18n";
import type { DiffResult, DiffRow, Place, PromptHead, PromptKind, PromptView, SectionKey, SectionView } from "./types";

export function placePath(p: Place): string {
  switch (p.at) {
    case "system":
      return `system[${p.index}]`;
    case "message":
      return `messages[${p.index}]${p.block ? `.content[${p.block}]` : ""}`;
    case "reminder":
      return `messages[${p.index}].content[${p.block}]${p.nth ? ` (${p.nth + 1})` : ""}`;
  }
}

export function samePlace(a: Place, b: Place): boolean {
  return a.at === b.at && placePath(a) === placePath(b);
}

export function kindLabel(kind: PromptKind, t: T): string {
  return t(`prompts.kind.${kind}`);
}

export function partLabel(part: { title: string; key: SectionKey | null }, t: T): string {
  return part.key ? t(`section.${part.key}`) : part.title;
}

export function promptGist(p: PromptHead | PromptView, t: T): string {
  const parts = "parts" in p ? p.parts : p.sections.filter((s) => s.level === 1);
  if (p.kind === "message" && parts.length > 1) return parts.map((s) => partLabel(s, t)).join(" · ");
  if (parts.length === 1 && parts[0].key) return partLabel(parts[0], t);
  return p.title;
}

export interface SectionNode {
  index: number;
  s: SectionView;
  children: SectionNode[];
}

export function sectionTree(sections: SectionView[]): SectionNode[] {
  const roots: SectionNode[] = [];
  const open: SectionNode[] = [];
  sections.forEach((s, index) => {
    const node: SectionNode = { index, s, children: [] };
    while (open.length && open[open.length - 1].s.level >= s.level) open.pop();
    (open.length ? open[open.length - 1].children : roots).push(node);
    open.push(node);
  });
  return roots;
}

function lineAt(text: string, pos: number): number {
  let n = 1;
  for (let i = text.indexOf("\n"); i >= 0 && i < pos; i = text.indexOf("\n", i + 1)) n++;
  return n;
}

export function diffOf(diff: DiffResult, text: string, at: [number, number], next: string, nextAt: [number, number]): DiffRow[] {
  const lines = (s: string, [start, end]: [number, number]) => {
    const last = start + s.slice(start, end).trimEnd().length;
    return last > start ? [lineAt(s, start), lineAt(s, last - 1)] : [1, 0];
  };
  const [a0, a1] = lines(text, at);
  const [b0, b1] = lines(next, nextAt);
  return diff.rows.filter(
    (r) =>
      r.t === "line" &&
      (r.o != null ? r.o >= a0 && r.o <= a1 : r.n != null && r.n >= b0 && r.n <= b1),
  );
}
