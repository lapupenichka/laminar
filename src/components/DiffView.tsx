import { useVirtualizer } from "@tanstack/react-virtual";
import clsx from "clsx";
import { ChevronDown, ChevronUp, Equal } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";
import { keyOf } from "../lib/platform";
import type { DiffResult } from "../lib/types";
import { Empty, IconButton, Segmented } from "./ui";

const ROW = 20;

export function ContextPicker({ value, onChange }: { value: number | null; onChange: (lines: number | null) => void }) {
  const t = useT();
  const ALL = -1;
  return (
    <Segmented
      value={value ?? ALL}
      onChange={(n) => onChange(n === ALL ? null : n)}
      size="xs"
      options={[
        { value: 3, label: "3" },
        { value: 12, label: "12" },
        { value: ALL, label: t("diff.all") },
      ]}
    />
  );
}

export function DiffView({
  result,
  className,
  toolbar,
}: {
  result: DiffResult;
  className: string;
  toolbar?: ReactNode;
}) {
  const t = useT();
  const scroller = useRef<HTMLDivElement>(null);
  const rows = result.rows;

  const { hunks, longest } = useMemo(() => {
    const hunks: number[] = [];
    let longest = 0;
    let inChange = false;
    rows.forEach((r, i) => {
      if (r.t === "line") {
        if (r.s.length > longest) longest = r.s.length;
        const changed = r.k !== "=";
        if (changed && !inChange) hunks.push(i);
        inChange = changed;
      } else {
        inChange = false;
      }
    });
    return { hunks, longest };
  }, [rows]);

  const v = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW,
    overscan: 40,
  });

  const [cur, setCur] = useState(-1);
  useEffect(() => setCur(-1), [result]);

  const go = (dir: 1 | -1) => {
    if (!hunks.length) return;
    const next = cur < 0 ? (dir === 1 ? 0 : hunks.length - 1) : (cur + dir + hunks.length) % hunks.length;
    setCur(next);
    v.scrollToIndex(hunks[next], { align: "center" });
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const dir = ({ n: 1, j: 1, p: -1, k: -1 } as const)[keyOf(e)];
    if (!dir) return;
    e.preventDefault();
    go(dir);
  };

  return (
    <div className={clsx("flex min-h-0 flex-col", className)}>
      <div className="flex h-9 shrink-0 items-center gap-3 border-b border-line px-3 text-[12px]">
        {result.identical ? (
          <span className="text-muted">{t("diff.identical")}</span>
        ) : (
          <span className="tnum">
            <span className="text-ins-fg">+{result.added}</span> <span className="text-del-fg">−{result.removed}</span>
          </span>
        )}
        {result.timed_out ? <span className="text-warn">{t("diff.timedOut")}</span> : null}
        {result.truncated ? <span className="text-warn">{t("diff.truncated")}</span> : null}
        <div className="flex-1" />
        {toolbar}
        {hunks.length ? (
          <div className="flex items-center gap-1">
            <span className="tnum text-faint">
              {cur >= 0 ? `${cur + 1}/` : ""}
              {t("diff.changes", { n: hunks.length })}
            </span>
            <IconButton icon={ChevronUp} label={`${t("diff.prev")} (p)`} onClick={() => go(-1)} />
            <IconButton icon={ChevronDown} label={`${t("diff.next")} (n)`} onClick={() => go(1)} />
          </div>
        ) : null}
      </div>
      {result.identical && rows.length === 0 ? (
        <Empty icon={Equal} title={t("diff.identical")} body={t("diff.identicalBody")} />
      ) : (
        <div ref={scroller} tabIndex={0} onKeyDown={onKey} className="selectable min-h-0 flex-1 overflow-auto outline-none">
          <div
            className="mono relative"
            style={{ height: v.getTotalSize(), minWidth: `calc(${Math.min(longest, 20000)}ch + 120px)` }}
          >
            {v.getVirtualItems().map((it) => {
              const r = rows[it.index];
              const style = { transform: `translateY(${it.start}px)`, height: ROW };
              if (r.t === "skip") {
                return (
                  <div
                    key={it.key}
                    style={style}
                    className="absolute inset-x-0 top-0 flex items-center bg-sunken pl-[104px] text-[11px] text-faint select-none"
                  >
                    ⋯ {t("diff.skipped", { n: r.count })}
                  </div>
                );
              }
              const bg = r.k === "+" ? "bg-ins" : r.k === "-" ? "bg-del" : "";
              const fg = r.k === "+" ? "text-ins-fg" : r.k === "-" ? "text-del-fg" : "";
              return (
                <div key={it.key} style={style} className={clsx("absolute inset-x-0 top-0 flex leading-5", bg)}>
                  <span className="tnum w-11 shrink-0 pr-2 text-right text-faint select-none">{r.o ?? ""}</span>
                  <span className="tnum w-11 shrink-0 pr-2 text-right text-faint select-none">{r.n ?? ""}</span>
                  <span className={clsx("w-4 shrink-0 text-center select-none", fg)}>{r.k === "=" ? "" : r.k === "-" ? "−" : "+"}</span>
                  <span className={clsx("pr-4 whitespace-pre", r.k === "=" ? "text-fg/85" : fg)}>{r.s || " "}</span>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
