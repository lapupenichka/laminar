import clsx from "clsx";
import { ArrowLeftRight, CheckCircle2, GitCompareArrows, Zap } from "lucide-react";
import { type ReactNode, useState } from "react";
import { ContextPicker, DiffView } from "../components/DiffView";
import { RecordPicker } from "../components/RecordPicker";
import { Badge, Empty, IconButton, Segmented, Spinner, Switch } from "../components/ui";
import { type T, useT } from "../i18n";
import { api } from "../lib/api";
import { type CompareSide, useApp } from "../lib/store";
import type { CacheBreak, DiffOptions, Part, Structure } from "../lib/types";
import { useLoaded } from "../lib/useLoaded";

function where({ section, index }: CacheBreak, t: T): string {
  const i = index ?? 0;
  switch (section) {
    case "model":
      return t("cmp.where.model");
    case "tools":
      return t("cmp.where.tool", { i });
    case "system":
      return t("cmp.where.system", { i });
    case "messages":
      return t("cmp.where.message", { i });
    default:
      return t("cmp.where.param", { key: section });
  }
}

function Row({ label, a, b, note, changed }: { label: string; a: ReactNode; b: ReactNode; note?: ReactNode; changed: boolean }) {
  const cell = "tnum mono selectable my-1.5 line-clamp-3 min-w-0 text-[12px] wrap-anywhere";
  return (
    <div className="contents">
      <div className="truncate py-1.5 text-muted" title={label}>
        {label}
      </div>
      <div className={clsx(cell, changed ? "text-del-fg" : "text-fg/80")}>{a}</div>
      <div className={clsx(cell, changed ? "text-ins-fg" : "text-fg/80")}>{b}</div>
      <div className="min-w-0 py-1.5 text-[12px] text-muted">{note}</div>
    </div>
  );
}

function StructureCard({ s }: { s: Structure }) {
  const t = useT();
  const { tools, system, messages, cache_break: broken } = s;
  const grew = messages.b - messages.a;
  const firstDiff = (i: number | null) => (i != null ? t("cmp.firstDiff", { i }) : t("cmp.same"));
  const toolNote = (["added", "removed", "changed"] as const)
    .filter((k) => tools[k].length)
    .map((k) => `${t(`cmp.${k}`)}: ${tools[k].join(", ")}`)
    .join(" · ");

  return (
    <section className="card shrink-0 overflow-hidden">
      <div
        className={clsx(
          "flex items-center gap-2.5 border-b px-4 py-2.5",
          broken ? "border-warn/25 bg-warn-soft text-warn" : "border-ok/25 bg-ok-soft text-ok",
        )}
      >
        {broken ? <Zap size={15} /> : <CheckCircle2 size={15} />}
        <span className="font-medium">{broken ? t("cmp.cacheBreak", { where: where(broken, t) }) : t("cmp.cacheOk")}</span>
        <span className="text-[12px] opacity-80">
          {t(broken ? "cmp.cacheBreakHint" : grew < 0 ? "cmp.cacheOkShorterHint" : "cmp.cacheOkHint")}
        </span>
      </div>
      <div className="grid grid-cols-[150px_fit-content(38%)_fit-content(38%)_minmax(140px,1fr)] gap-x-6 px-4 py-1.5">
        <div className="py-1 text-[11px] text-faint" />
        <div className="py-1 text-[11px] font-semibold text-faint">A</div>
        <div className="py-1 text-[11px] font-semibold text-faint">B</div>
        <div />
        <Row label={t("cmp.model")} a={s.model[0] ?? "–"} b={s.model[1] ?? "–"} changed={s.model[0] !== s.model[1]} />
        <Row
          label={t("cmp.tools")}
          a={tools.a}
          b={tools.b}
          changed={tools.first_diff != null}
          note={toolNote || firstDiff(tools.first_diff)}
        />
        <Row
          label={t("cmp.system")}
          a={system.a}
          b={system.b}
          changed={system.first_diff != null}
          note={firstDiff(system.first_diff)}
        />
        <Row
          label={t("cmp.messages")}
          a={messages.a}
          b={messages.b}
          changed={messages.first_diff != null}
          note={
            messages.first_diff != null || grew === 0
              ? firstDiff(messages.first_diff)
              : t(grew > 0 ? "cmp.appended" : "cmp.shorter", { n: Math.abs(grew) })
          }
        />
        {s.params.map((p) => (
          <Row key={p.key} label={p.key} a={p.a ?? "–"} b={p.b ?? "–"} changed />
        ))}
      </div>
    </section>
  );
}

function Side({
  label,
  side,
  onChange,
}: {
  label: string;
  side: CompareSide | null;
  onChange: (s: CompareSide) => void;
}) {
  const t = useT();
  const part = side?.part ?? "forwarded";
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2">
      <span className="flex size-6 shrink-0 items-center justify-center rounded-md bg-panel-3 text-[11.5px] font-semibold text-muted">
        {label}
      </span>
      <RecordPicker value={side?.id ?? null} onChange={(id) => onChange({ id, part })} />
      <Segmented<Part>
        value={part}
        size="xs"
        disabled={!side}
        onChange={(p) => side && onChange({ ...side, part: p })}
        options={[
          { value: "request", label: t("cmp.part.request"), title: t("cmp.part.requestHint") },
          { value: "forwarded", label: t("cmp.part.forwarded"), title: t("cmp.part.forwardedHint") },
          { value: "response", label: t("cmp.part.response") },
        ]}
      />
    </div>
  );
}

export function CompareView() {
  const t = useT();
  const a = useApp((s) => s.compareA);
  const b = useApp((s) => s.compareB);
  const revA = useApp((s) => (a ? s.records.get(a.id)?.rev : undefined));
  const revB = useApp((s) => (b ? s.records.get(b.id)?.rev : undefined));
  const [opts, setOpts] = useState<DiffOptions>({ context: 3, expand_strings: true });
  const { value, error, loading } = useLoaded(
    () => (a && b ? api.compare([a.id, a.part], [b.id, b.part], opts) : null),
    [a, b, opts, revA, revB],
  );

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex shrink-0 items-center gap-3 border-b border-line px-4 py-2.5">
        <Side label="A" side={a} onChange={(s) => useApp.setState({ compareA: s })} />
        <IconButton
          icon={ArrowLeftRight}
          label={t("cmp.swap")}
          disabled={!a || !b}
          onClick={() => useApp.setState({ compareA: b, compareB: a })}
        />
        <Side label="B" side={b} onChange={(s) => useApp.setState({ compareB: s })} />
      </div>

      {!a || !b ? (
        <Empty icon={GitCompareArrows} title={t("cmp.emptyTitle")} body={t("cmp.emptyBody")} />
      ) : error ? (
        <Empty title={t("detail.loadFailed")} body={error} />
      ) : !value ? (
        <Empty title={<Spinner />} />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-3 p-4">
          {value.structure ? <StructureCard s={value.structure} /> : null}
          <div className={clsx("card flex min-h-0 flex-1 flex-col overflow-hidden", loading && "opacity-60")}>
            <DiffView
              result={value.diff}
              className="min-h-0 flex-1"
              toolbar={
                <div className="flex items-center gap-3">
                  {loading ? <Spinner size={12} /> : null}
                  <label className="flex items-center gap-2 text-[12px] text-muted" title={t("cmp.expandHint")}>
                    <Switch size="sm" checked={opts.expand_strings} onChange={(v) => setOpts({ ...opts, expand_strings: v })} />
                    {t("cmp.expand")}
                  </label>
                  <span className="text-[12px] text-muted">{t("cmp.context")}</span>
                  <ContextPicker value={opts.context} onChange={(context) => setOpts({ ...opts, context })} />
                </div>
              }
            />
          </div>
          {value.structure == null && (a.part === "response" || b.part === "response") ? (
            <div className="shrink-0 text-[12px] text-faint">
              <Badge>{t("cmp.part.response")}</Badge> {t("cmp.responseNote")}
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
}
