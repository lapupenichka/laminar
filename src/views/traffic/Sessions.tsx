import clsx from "clsx";
import { Layers, type LucideIcon, MessagesSquare, PanelLeftClose } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { IconButton, PaneTitle } from "../../components/ui";
import { type T, useLang, useT } from "../../i18n";
import { basename, fmtAgo, fmtPercent, fmtTokens } from "../../lib/format";
import { type Tokens, isLive, modelLabel, sessionKey, tokensOf } from "../../lib/records";
import { useApp } from "../../lib/store";
import type { Summary } from "../../lib/types";

interface Session {
  key: string;
  title: string;
  about: string;
  cwd: string | null;
  count: number;
  last: number;
  live: boolean;
  tokens: Tokens;
}

function describe(key: string, recs: Summary[], t: T): Session {
  const cwd = recs.find((r) => r.cwd)?.cwd ?? null;
  const folder = cwd && basename(cwd);
  let named: string | null = null;
  let model: string | null = null;
  for (const r of recs) {
    named = r.title ?? named;
    if (r.purpose === "chat") model = modelLabel(r) || model;
  }
  const title = named ?? folder ?? t("traffic.session", { id: recs[0].session_id?.slice(0, 8) ?? "?" });
  return {
    key,
    title: key === "other" ? t("traffic.otherRequests") : title,
    about: [named && folder, model].filter(Boolean).join(" · "),
    cwd,
    count: recs.length,
    last: recs[recs.length - 1].started_at,
    live: recs.some(isLive),
    tokens: tokensOf(recs),
  };
}

function listSessions(records: Map<number, Summary>, order: number[], t: T): Session[] {
  const groups = new Map<string, Summary[]>();
  for (const id of order) {
    const r = records.get(id)!;
    const key = sessionKey(r);
    const group = groups.get(key);
    if (group) group.push(r);
    else groups.set(key, [r]);
  }
  return [...groups].map(([key, recs]) => describe(key, recs, t)).sort((a, b) => b.last - a.last);
}

function Item({
  active,
  icon: Icon,
  title,
  hint,
  count,
  live,
  onClick,
  children,
}: {
  active: boolean;
  icon: LucideIcon;
  title: string;
  hint: string;
  count: number;
  live?: boolean;
  onClick: () => void;
  children?: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      title={hint}
      className={clsx(
        "flex w-full items-start gap-2 rounded-md px-2 py-1.5 text-left transition-colors",
        active ? "bg-panel-3" : "hover:bg-panel-2",
      )}
    >
      <Icon size={14} className={clsx("mt-[2px] shrink-0", active ? "text-accent" : "text-faint")} />
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1.5">
          <span className={clsx("truncate font-medium", active ? "text-fg" : "text-fg/90")}>{title}</span>
          {live ? <span className="size-1.5 shrink-0 animate-pulse-dot rounded-full bg-accent" /> : null}
          <span className="tnum ml-auto shrink-0 text-[11px] text-faint">{count}</span>
        </span>
        {children}
      </span>
    </button>
  );
}

export function Sessions({ onCollapse, onPick }: { onCollapse: () => void; onPick?: () => void }) {
  const t = useT();
  const lang = useLang();
  const records = useApp((s) => s.records);
  const order = useApp((s) => s.order);
  const active = useApp((s) => s.session);
  const sessions = useMemo(() => listSessions(records, order, t), [records, order, t]);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, []);
  const pick = (session: string | null) => {
    useApp.setState({ session });
    onPick?.();
  };
  const numbers = ({ last, tokens: { prompt, output, hit } }: Session) =>
    [
      fmtAgo(last, now, lang),
      prompt + output > 0 ? t("traffic.tokens", { n: fmtTokens(prompt + output) }) : null,
      hit != null ? t("traffic.cached", { n: fmtPercent(hit, 0) }) : null,
    ]
      .filter(Boolean)
      .join(" · ");

  return (
    <aside className="flex w-[240px] shrink-0 flex-col border-r border-line bg-panel/60">
      <PaneTitle
        className="h-10 border-b border-line pr-1.5 pl-3.5"
        right={<IconButton icon={PanelLeftClose} label={t("traffic.hideSessions")} onClick={onCollapse} />}
      >
        {t("traffic.sessions")}
      </PaneTitle>
      <div className="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-1.5">
        <Item
          active={active == null}
          icon={Layers}
          title={t("traffic.allSessions")}
          hint={t("traffic.allSessions")}
          count={order.length}
          onClick={() => pick(null)}
        />
        <div className="mx-2 my-1.5 h-px bg-line" />
        {sessions.map((s) => (
          <Item
            key={s.key}
            active={active === s.key}
            icon={MessagesSquare}
            title={s.title}
            hint={s.cwd ? `${s.title}\n${s.cwd}` : s.title}
            count={s.count}
            live={s.live}
            onClick={() => pick(s.key)}
          >
            {s.about ? <span className="block truncate text-[11.5px] text-muted">{s.about}</span> : null}
            <span className="tnum block truncate text-[11px] text-faint">{numbers(s)}</span>
          </Item>
        ))}
      </div>
    </aside>
  );
}
