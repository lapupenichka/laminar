import clsx from "clsx";
import { Bot, Download, GitCompareArrows, Sparkles, WandSparkles } from "lucide-react";
import { type ReactNode, useEffect, useRef } from "react";
import { Menu, type MenuItem } from "../../components/Popover";
import { Badge, Button, Empty, IconButton } from "../../components/ui";
import { useLang, useT } from "../../i18n";
import { api } from "../../lib/api";
import { basename, fmtClock, fmtDuration } from "../../lib/format";
import { isLive, modelLabel, pathOf, purposeHint, purposeLabel, stateTone, statusText } from "../../lib/records";
import { type DetailTab, compareWithPrevious, useApp } from "../../lib/store";
import { copyWithToast, toast, toastError } from "../../lib/toast";
import type { Detail, ExportPart, Summary } from "../../lib/types";
import { useDetail } from "../../lib/useDetail";
import { RequestTab, ResponseTab } from "./BodyTabs";
import { ChangesTab } from "./ChangesTab";
import { ConversationTab } from "./ConversationTab";
import { HeadersTab } from "./HeadersTab";
import { Overview } from "./Overview";
import { PromptsTab } from "./prompts/PromptsTab";

function ExportMenu({ s }: { s: Summary }) {
  const t = useT();
  const save = (part: ExportPart) => () => {
    api.exportRecord(s.id, part).then((path) => path && toast(t("detail.exported", { path }), "success"), toastError);
  };
  const items: MenuItem[] = [
    { label: t("detail.export.request"), onSelect: save("request") },
    { label: t("detail.export.response"), disabled: isLive(s) || s.resp_bytes === 0, onSelect: save("response") },
    { label: t("detail.export.bundle"), hint: "JSON", onSelect: save("bundle") },
  ];
  if (s.rewritten) items.splice(1, 0, { label: t("detail.export.forwarded"), onSelect: save("forwarded") });
  return (
    <Menu
      items={items}
      trigger={(p) => (
        <Button icon={Download} {...p}>
          {t("detail.export")}
        </Button>
      )}
    />
  );
}

function Header({ s }: { s: Summary }) {
  const t = useT();
  const lang = useLang();
  const purpose = purposeLabel(s, t);
  const compare = () => {
    if (!compareWithPrevious(s)) toast(t("detail.noPrevious"));
  };
  const facts: [ReactNode, string][] = [[fmtClock(s.started_at), "tnum shrink-0"]];
  if (s.duration_ms != null) facts.push([fmtDuration(s.duration_ms, lang), "tnum shrink-0"]);
  if (s.cwd) facts.push([<span title={s.cwd}>{basename(s.cwd)}</span>, "truncate"]);

  return (
    <div className="shrink-0 border-b border-line px-4 pt-3 pb-2.5">
      <div className="flex h-7 items-center gap-2">
        <span className="mono tnum text-[12px] text-faint">#{s.id}</span>
        <span className="truncate text-[15px] font-semibold tracking-tight" title={s.model ?? undefined}>
          {modelLabel(s) || (s.kind === "other" ? pathOf(s) : s.kind)}
        </span>
        {purpose ? (
          <Badge tone="info" title={purposeHint(s, t) ?? undefined}>
            {purpose}
          </Badge>
        ) : null}
        <Badge tone={stateTone(s)} className={clsx(isLive(s) && "animate-pulse-dot")}>
          {statusText(s, t)}
        </Badge>
        {s.rewritten ? (
          <Badge tone="accent" icon={WandSparkles}>
            {t("detail.modified")}
          </Badge>
        ) : null}
        {s.ultracode ? (
          <Badge tone="violet" icon={Sparkles}>
            Ultracode
          </Badge>
        ) : null}
        <div className="flex-1" />
        <IconButton
          icon={Bot}
          label={t("detail.ask")}
          onClick={() => void copyWithToast(t("detail.askText", { id: s.id }), t("detail.askCopied"), 4000)}
        />
        {s.kind !== "other" ? (
          <Button icon={GitCompareArrows} variant="ghost" title={t("detail.compareWithPrevious")} onClick={compare}>
            <span className="@max-[620px]:hidden">{t("detail.compareWithPrevious")}</span>
          </Button>
        ) : null}
        <ExportMenu s={s} />
      </div>
      <div className="mt-0.5 flex min-w-0 items-center gap-1.5 text-[12px] text-muted">
        <span className="mono truncate text-[11.5px]">
          {s.method} {pathOf(s)}
        </span>
        {facts.map(([fact, className], i) => (
          <span key={i} className="contents">
            <span className="text-faint">·</span>
            <span className={className}>{fact}</span>
          </span>
        ))}
      </div>
    </div>
  );
}

function DetailSkeleton() {
  return (
    <div className="space-y-3 p-5">
      <div className="skeleton h-4 w-1/3" />
      <div className="skeleton h-3 w-2/3" />
      <div className="skeleton h-3 w-1/2" />
      <div className="skeleton h-24 w-full" />
    </div>
  );
}

function tabsFor(s: Summary): DetailTab[] {
  const tabs: DetailTab[] = ["overview"];
  if (s.kind !== "other") tabs.push("prompts", "conversation");
  tabs.push("request", "response", "headers");
  if (s.rewritten) tabs.push("changes");
  return tabs;
}

function tabContent(tab: DetailTab, s: Summary, d: Detail): ReactNode {
  switch (tab) {
    case "overview":
      return <Overview s={s} d={d} />;
    case "prompts":
      return <PromptsTab id={s.id} />;
    case "conversation":
      return <ConversationTab s={s} d={d} />;
    case "request":
      return <RequestTab d={d} />;
    case "response":
      return <ResponseTab d={d} />;
    case "headers":
      return <HeadersTab d={d} />;
    case "changes":
      return <ChangesTab s={s} />;
  }
}

export function RequestDetail({ id }: { id: number }) {
  const t = useT();
  const s = useApp((st) => st.records.get(id));
  const wanted = useApp((st) => st.detailTab);
  const { value: d, loading, error } = useDetail(id, s?.rev);

  const strip = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = strip.current;
    if (!el) return;
    const watch = new ResizeObserver(() => el.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
    watch.observe(el);
    return () => watch.disconnect();
  }, [wanted, id]);

  if (!s) return <Empty title={t("detail.gone")} />;

  const tabs = tabsFor(s);
  const tab = tabs.includes(wanted) ? wanted : "overview";

  let content;
  if (d) content = tabContent(tab, s, d);
  else if (tab === "overview") content = <Overview s={s} d={null} />;
  else if (error) content = <Empty title={t("detail.loadFailed")} body={error} />;
  else content = loading ? <DetailSkeleton /> : <Empty title={t("detail.gone")} />;

  return (
    <div className="@container flex min-h-0 flex-1 flex-col">
      <Header s={s} />
      <div className="shrink-0 border-b border-line">
        <div
          ref={strip}
          role="tablist"
          onWheel={(e) => void (e.currentTarget.scrollLeft += e.deltaX || e.deltaY)}
          className="no-scrollbar -mb-px flex h-9 overflow-x-auto px-2"
        >
          {tabs.map((x) => (
            <button
              key={x}
              type="button"
              role="tab"
              aria-selected={tab === x}
              onClick={() => useApp.setState({ detailTab: x })}
              className={clsx(
                "relative h-9 shrink-0 px-2 text-[12.5px] font-medium whitespace-nowrap transition-colors",
                tab === x ? "text-fg" : "text-muted hover:text-fg",
              )}
            >
              {t(`detail.tab.${x}`)}
              {tab === x ? <span className="absolute inset-x-2 bottom-0 h-0.5 rounded-full bg-accent" /> : null}
            </button>
          ))}
        </div>
      </div>
      <div key={id} className="flex min-h-0 flex-1 flex-col">
        {content}
      </div>
    </div>
  );
}
