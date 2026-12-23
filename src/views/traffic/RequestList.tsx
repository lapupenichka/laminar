import { useVirtualizer } from "@tanstack/react-virtual";
import { SearchX, Trash2 } from "lucide-react";
import {
  type KeyboardEvent as ReactKeyboardEvent,
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Empty, IconButton, Kbd, SearchField, Segmented } from "../../components/ui";
import { useT } from "../../i18n";
import { api } from "../../lib/api";
import { hasMod, keyOf, shortcut } from "../../lib/platform";
import { isFailure, isService, matches, sessionKey } from "../../lib/records";
import { select, useApp } from "../../lib/store";
import { ask, toastError } from "../../lib/toast";
import type { Summary } from "../../lib/types";
import { Row, rowHeight } from "./Row";

const FILTERS = {
  all: () => true,
  chat: (r: Summary) => !isService(r),
  errors: (r: Summary) => isFailure(r) || r.state === "cancelled",
  modified: (r: Summary) => r.rewritten,
};
type Filter = keyof typeof FILTERS;

export function RequestList({ width }: { width: number }) {
  const t = useT();
  const records = useApp((s) => s.records);
  const order = useApp((s) => s.order);
  const session = useApp((s) => s.session);
  const selectedId = useApp((s) => s.selectedId);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const q = useDeferredValue(query.trim().toLowerCase());
  const search = useRef<HTMLInputElement>(null);
  const scroller = useRef<HTMLDivElement>(null);

  const ids = useMemo(() => {
    const wanted = (id: number) => {
      const r = records.get(id)!;
      return (!session || sessionKey(r) === session) && FILTERS[filter](r) && matches(r, q, t);
    };
    return order.filter(wanted).reverse();
  }, [records, order, session, filter, q, t]);

  const v = useVirtualizer({
    count: ids.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => rowHeight(records.get(ids[i])!),
    overscan: 12,
    getItemKey: useCallback((i: number) => ids[i], [ids]),
  });

  useEffect(() => {
    const at = selectedId == null ? -1 : ids.indexOf(selectedId);
    if (at > 0) v.scrollToIndex(at, { align: "center" });
  }, []);

  const prevTop = useRef<number | undefined>(undefined);
  useLayoutEffect(() => {
    const el = scroller.current;
    const before = prevTop.current;
    prevTop.current = ids[0];
    if (!el || before == null || el.scrollTop <= 0) return;
    let added = 0;
    for (const id of ids.slice(0, Math.max(0, ids.indexOf(before)))) added += rowHeight(records.get(id)!);
    if (added) el.scrollTop += added;
  }, [ids, records]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!hasMod(e) || keyOf(e) !== "k") return;
      e.preventDefault();
      search.current?.select();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const move = (delta: number) => {
    if (!ids.length) return;
    const at = selectedId == null ? -1 : ids.indexOf(selectedId);
    const next = at < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, at + delta));
    select(ids[next]);
    v.scrollToIndex(next);
  };

  const onListKey = (e: ReactKeyboardEvent) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const steps: Record<string, number> = { ArrowDown: 1, j: 1, ArrowUp: -1, k: -1, Home: -ids.length, End: ids.length };
    const delta = steps[keyOf(e)];
    if (!delta) return;
    e.preventDefault();
    move(delta);
  };

  const clear = async () => {
    const ok = await ask({
      title: t("traffic.clearTitle"),
      body: t("traffic.clearBody", { n: order.length }),
      confirm: t("traffic.clear"),
      danger: true,
    });
    if (ok) api.clear().catch(toastError);
  };

  return (
    <section style={{ width }} className="flex min-w-[300px] flex-col border-r border-line">
      <div className="flex shrink-0 flex-col gap-2 border-b border-line px-3 py-2.5">
        <SearchField
          ref={search}
          placeholder={t("traffic.search")}
          value={query}
          onChange={setQuery}
          hint={<Kbd>{shortcut("K")}</Kbd>}
          onKeyDown={(e) => {
            if (e.key !== "ArrowDown") return;
            e.preventDefault();
            scroller.current?.focus();
            move(1);
          }}
        />
        <div className="flex items-center gap-2">
          <Segmented<Filter>
            value={filter}
            onChange={setFilter}
            size="xs"
            options={[
              { value: "all", label: t("traffic.filter.all") },
              { value: "chat", label: t("traffic.filter.chat") },
              { value: "errors", label: t("traffic.filter.errors") },
              { value: "modified", label: t("traffic.filter.modified") },
            ]}
          />
          <div className="flex-1" />
          <span className="tnum text-[11px] text-faint">{ids.length}</span>
          <IconButton icon={Trash2} label={t("traffic.clear")} tone="danger" onClick={clear} />
        </div>
      </div>
      {ids.length === 0 ? (
        <Empty icon={SearchX} title={t("traffic.noMatch")} />
      ) : (
        <div ref={scroller} tabIndex={0} onKeyDown={onListKey} className="min-h-0 flex-1 overflow-y-auto outline-none">
          <div style={{ height: v.getTotalSize() }} className="relative">
            {v.getVirtualItems().map((it) => {
              const r = records.get(ids[it.index])!;
              return (
                <div key={r.id} style={{ transform: `translateY(${it.start}px)`, height: it.size }} className="absolute inset-x-0 top-0">
                  <Row r={r} selected={r.id === selectedId} onClick={() => select(r.id)} />
                </div>
              );
            })}
          </div>
        </div>
      )}
    </section>
  );
}
