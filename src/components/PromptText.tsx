import clsx from "clsx";
import { Fragment, type ReactNode, useMemo, useState } from "react";
import { useT } from "../i18n";
import type { DiffRow } from "../lib/types";

const LIMIT = 6000;

function clip(text: string): string {
  if (text.length <= LIMIT * 1.25) return text;
  const line = text.lastIndexOf("\n", LIMIT);
  return text.slice(0, line > LIMIT / 2 ? line : LIMIT);
}

function marked(text: string, q: string): ReactNode {
  if (!q) return text;
  const low = text.toLowerCase();
  const out: ReactNode[] = [];
  let done = 0;
  for (let i = low.indexOf(q); i >= 0; i = low.indexOf(q, i + q.length)) {
    out.push(text.slice(done, i), <mark key={i}>{text.slice(i, i + q.length)}</mark>);
    done = i + q.length;
  }
  out.push(text.slice(done));
  return out;
}

export function PromptText({ text, q = "", className }: { text: string; q?: string; className?: string }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const body = text.replace(/^\n+|\s+$/g, "");
  const start = clip(body);
  const cut = start.length < body.length;
  const shown = open || q ? body : start;
  const pieces = useMemo(() => shown.split(/^(#{1,6}[ \t].*)$/m), [shown]);
  return (
    <div className={className}>
      <div className="selectable text-[12.5px] leading-[1.6] break-words whitespace-pre-wrap">
        {pieces.map((p, i) =>
          i % 2 ? (
            <span key={i} className="font-semibold">
              {marked(p, q)}
            </span>
          ) : (
            <Fragment key={i}>{marked(p, q)}</Fragment>
          ),
        )}
        {cut && !open && !q ? "…" : null}
      </div>
      {cut && !q ? (
        <button type="button" onClick={() => setOpen(!open)} className="mt-1.5 text-[12px] font-medium text-accent hover:underline">
          {open ? t("conv.showLess") : t("conv.showAll", { n: body.length })}
        </button>
      ) : null}
    </div>
  );
}

const CONTEXT = 3;

function withContext(rows: DiffRow[]): DiffRow[] {
  const near = new Array<boolean>(rows.length).fill(false);
  rows.forEach((r, i) => {
    if (r.t !== "line" || r.k === "=") return;
    for (let j = Math.max(0, i - CONTEXT); j <= Math.min(rows.length - 1, i + CONTEXT); j++) near[j] = true;
  });
  const out: DiffRow[] = [];
  let skipped = 0;
  rows.forEach((r, i) => {
    if (near[i]) {
      if (skipped) out.push({ t: "skip", count: skipped });
      skipped = 0;
      out.push(r);
    } else {
      skipped += r.t === "skip" ? r.count : 1;
    }
  });
  if (skipped) out.push({ t: "skip", count: skipped });
  return out;
}

function changedPart(a: string, b: string): [number, number] | null {
  const max = Math.min(a.length, b.length);
  const word = /[\p{L}\p{N}_]/u;
  let start = 0;
  while (start < max && a[start] === b[start]) start++;
  while (start > 0 && word.test(a[start - 1])) start--;
  let end = 0;
  while (end < max - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  while (end > 0 && word.test(a[a.length - end])) end--;
  return start + end >= max * 0.3 ? [start, end] : null;
}

function edited(rows: DiffRow[]): Map<number, [number, number]> {
  const out = new Map<number, [number, number]>();
  const kind = (i: number) => {
    const r = rows[i];
    return r?.t === "line" ? r.k : null;
  };
  for (let i = 0; i < rows.length; i++) {
    if (kind(i) !== "-") continue;
    let mid = i;
    while (kind(mid) === "-") mid++;
    let end = mid;
    while (kind(end) === "+") end++;
    for (let k = 0; i + k < mid && mid + k < end; k++) {
      const part = changedPart((rows[i + k] as { s: string }).s, (rows[mid + k] as { s: string }).s);
      if (!part) continue;
      out.set(i + k, part);
      out.set(mid + k, part);
    }
    i = end - 1;
  }
  return out;
}

export function InlineDiff({ rows }: { rows: DiffRow[] }) {
  const t = useT();
  const shown = useMemo(() => withContext(rows), [rows]);
  const edits = useMemo(() => edited(shown), [shown]);
  const line = (s: string, k: string, i: number) => {
    const e = edits.get(i);
    if (!e || e[0] + e[1] >= s.length) return s || " ";
    return (
      <>
        {s.slice(0, e[0])}
        <span className={clsx("rounded-[2px]", k === "+" ? "bg-ins-strong" : "bg-del-strong")}>{s.slice(e[0], s.length - e[1])}</span>
        {s.slice(s.length - e[1])}
      </>
    );
  };
  return (
    <div className="selectable overflow-hidden rounded-md border border-line text-[12.5px] leading-[1.6]">
      {shown.map((r, i) =>
        r.t === "skip" ? (
          <div key={i} className="bg-sunken px-3 py-0.5 text-[11px] text-faint select-none">
            ⋯ {t("diff.skipped", { n: r.count })}
          </div>
        ) : (
          <div key={i} className={clsx("flex", r.k === "+" ? "bg-ins" : r.k === "-" ? "bg-del" : "")}>
            <span
              className={clsx(
                "w-6 shrink-0 text-center select-none",
                r.k === "+" ? "text-ins-fg" : r.k === "-" ? "text-del-fg" : "text-faint",
              )}
            >
              {r.k === "=" ? "" : r.k === "-" ? "−" : "+"}
            </span>
            <span
              className={clsx(
                "min-w-0 flex-1 pr-3 break-words whitespace-pre-wrap",
                r.k === "+" ? "text-ins-fg" : r.k === "-" ? "text-del-fg" : "text-muted",
              )}
            >
              {line(r.s, r.k, i)}
            </span>
          </div>
        ),
      )}
    </div>
  );
}
