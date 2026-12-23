import clsx from "clsx";
import { ChevronsUpDown } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n";
import { fmtClock } from "../lib/format";
import { matches, recordLabel } from "../lib/records";
import { useApp } from "../lib/store";
import type { Summary } from "../lib/types";
import { Popover } from "./Popover";
import { SearchField } from "./ui";

const LIMIT = 300;

export function RecordPicker({
  value,
  onChange,
  filter,
  placeholder,
}: {
  value: number | null;
  onChange: (id: number) => void;
  filter?: (r: Summary) => boolean;
  placeholder?: string;
}) {
  const t = useT();
  const picked = useApp((s) => (value != null ? s.records.get(value) : undefined));
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      <button
        ref={button}
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={clsx("field flex min-w-0 flex-1 items-center gap-2 text-left hover:border-line-strong", open && "border-accent/60")}
      >
        {picked ? (
          <>
            <span className="mono tnum shrink-0 text-[11.5px] text-faint">#{picked.id}</span>
            <span className="shrink-0 font-medium">{recordLabel(picked, t)}</span>
            <span className="min-w-0 flex-1 truncate text-muted">{picked.preview}</span>
          </>
        ) : (
          <span className="flex-1 truncate text-faint">
            {value != null ? t("picker.gone", { id: value }) : (placeholder ?? t("picker.pick"))}
          </span>
        )}
        <ChevronsUpDown size={14} className="shrink-0 text-faint" />
      </button>
      {open ? (
        <Popover anchor={button} minWidth={420} height={420} className="flex flex-col overflow-hidden" onClose={() => setOpen(false)}>
          <Choices
            value={value}
            filter={filter}
            onChoose={(id) => {
              setOpen(false);
              onChange(id);
            }}
          />
        </Popover>
      ) : null}
    </>
  );
}

function Choices({ value, filter, onChoose }: { value: number | null; filter?: (r: Summary) => boolean; onChoose: (id: number) => void }) {
  const t = useT();
  const records = useApp((s) => s.records);
  const order = useApp((s) => s.order);
  const [query, setQuery] = useState("");
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);

  const found = useMemo(() => {
    const q = query.trim().toLowerCase();
    const out: Summary[] = [];
    for (let i = order.length - 1; i >= 0 && out.length < LIMIT; i--) {
      const r = records.get(order[i])!;
      if ((!filter || filter(r)) && matches(r, q, t)) out.push(r);
    }
    return out;
  }, [records, order, query, filter, t]);

  useEffect(() => {
    list.current?.children[at]?.scrollIntoView({ block: "nearest" });
  }, [at]);

  return (
    <>
      <div className="border-b border-line p-2">
        <SearchField
          autoFocus
          placeholder={t("picker.search")}
          value={query}
          onChange={(v) => {
            setQuery(v);
            setAt(0);
          }}
          onKeyDown={(e) => {
            const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
            if (step) {
              e.preventDefault();
              setAt(Math.max(0, Math.min(found.length - 1, at + step)));
            } else if (e.key === "Enter" && found[at]) {
              e.preventDefault();
              onChoose(found[at].id);
            }
          }}
        />
      </div>
      {found.length === 0 ? <div className="px-3 py-5 text-center text-muted">{t("picker.none")}</div> : null}
      <div ref={list} className="min-h-0 flex-1 overflow-y-auto p-1">
        {found.map((r, i) => (
          <button
            key={r.id}
            type="button"
            onMouseEnter={() => setAt(i)}
            onClick={() => onChoose(r.id)}
            className={clsx(
              "flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left",
              i === at && "bg-panel-3",
              r.id === value && "text-accent",
            )}
          >
            <span className="mono tnum w-10 shrink-0 text-[11.5px] text-faint">#{r.id}</span>
            <span className="shrink-0 font-medium">{recordLabel(r, t)}</span>
            <span className="min-w-0 flex-1 truncate text-[12px] text-muted">{r.preview}</span>
            <span className="tnum shrink-0 text-[11px] text-faint">{fmtClock(r.started_at)}</span>
          </button>
        ))}
      </div>
    </>
  );
}
