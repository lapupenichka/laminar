import { useVirtualizer } from "@tanstack/react-virtual";
import clsx from "clsx";
import { ArrowDownToLine } from "lucide-react";
import { useDeferredValue, useLayoutEffect, useMemo, useRef, useState } from "react";
import { CopyButton, Empty, SearchField, Segmented } from "../components/ui";
import { useT } from "../i18n";
import { fmtClock } from "../lib/format";
import { openRecord, useApp } from "../lib/store";
import type { LogEntry, LogLevel } from "../lib/types";

const FILTERS: Record<string, LogLevel[]> = { all: ["info", "warn", "error"], problems: ["warn", "error"], errors: ["error"] };

const COLORS: Record<LogLevel, string> = { info: "text-faint", warn: "text-warn", error: "text-danger" };

const ROW = 26;

const asText = (l: LogEntry) => `${new Date(l.ts).toISOString()} ${l.level.toUpperCase().padEnd(5)} ${l.message}`;

export function LogView() {
  const t = useT();
  const logs = useApp((s) => s.logs);
  const records = useApp((s) => s.records);
  const [filter, setFilter] = useState("all");
  const [query, setQuery] = useState("");
  const q = useDeferredValue(query.trim().toLowerCase());
  const [follow, setFollow] = useState(true);
  const scroller = useRef<HTMLDivElement>(null);

  const shown = useMemo(
    () => logs.filter((l) => FILTERS[filter].includes(l.level) && l.message.toLowerCase().includes(q)),
    [logs, filter, q],
  );

  const v = useVirtualizer({
    count: shown.length,
    getScrollElement: () => scroller.current,
    estimateSize: () => ROW,
    overscan: 20,
  });

  useLayoutEffect(() => {
    if (follow && shown.length) v.scrollToIndex(shown.length - 1, { align: "end" });
  }, [shown.length, follow, v]);

  const option = (value: string, label: string) => {
    const n = value === "all" ? 0 : logs.filter((l) => FILTERS[value].includes(l.level)).length;
    return { value, label: n ? `${label} · ${n}` : label };
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-3 border-b border-line px-4 py-2.5">
        <h2 className="text-[14px] font-semibold">{t("log.title")}</h2>
        <Segmented
          value={filter}
          onChange={setFilter}
          size="xs"
          options={[option("all", t("log.all")), option("problems", t("log.problems")), option("errors", t("log.errors"))]}
        />
        <SearchField size="sm" className="w-[280px]" placeholder={t("log.search")} value={query} onChange={setQuery} />
        <div className="flex-1" />
        <span className="tnum text-[11.5px] text-faint">{shown.length}</span>
        <CopyButton text={() => shown.map(asText).join("\n")} label={t("log.copy")} />
      </div>
      {shown.length === 0 ? (
        <Empty title={logs.length ? t("log.noMatch") : t("log.empty")} />
      ) : (
        <div className="relative min-h-0 flex-1">
          <div
            ref={scroller}
            className="selectable h-full overflow-y-auto"
            onScroll={({ currentTarget: el }) => setFollow(el.scrollHeight - el.scrollTop - el.clientHeight < ROW)}
          >
            <div style={{ height: v.getTotalSize() }} className="relative">
              {v.getVirtualItems().map((it) => {
                const l = shown[it.index];
                return (
                  <div
                    key={l.seq}
                    style={{ transform: `translateY(${it.start}px)`, height: ROW }}
                    className={clsx(
                      "mono absolute inset-x-0 top-0 flex items-center gap-3 px-4 text-[12px] hover:bg-panel-2/60",
                      l.level === "error" && "bg-danger-soft/50",
                    )}
                  >
                    <span className="tnum shrink-0 text-faint">{fmtClock(l.ts)}</span>
                    <span className={clsx("w-11 shrink-0 text-[10.5px] font-semibold uppercase", COLORS[l.level])}>{l.level}</span>
                    <span className="min-w-0 flex-1 truncate" title={l.message}>
                      {l.message}
                    </span>
                    {l.request_id != null && records.has(l.request_id) ? (
                      <button
                        type="button"
                        onClick={() => openRecord(l.request_id!, "overview")}
                        className="shrink-0 rounded px-1.5 text-[11px] text-accent hover:bg-accent-soft"
                      >
                        {t("log.open")} →
                      </button>
                    ) : null}
                  </div>
                );
              })}
            </div>
          </div>
          {!follow ? (
            <button
              type="button"
              onClick={() => setFollow(true)}
              className="animate-pop absolute right-5 bottom-4 inline-flex items-center gap-1.5 rounded-full border border-line-strong bg-panel px-3 py-1.5 text-[12px] font-medium shadow-pop hover:bg-panel-2"
            >
              <ArrowDownToLine size={13} /> {t("log.latest")}
            </button>
          ) : null}
        </div>
      )}
    </div>
  );
}
