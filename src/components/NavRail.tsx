import clsx from "clsx";
import { Activity, Bot, GitCompareArrows, ScrollText, Settings, WandSparkles } from "lucide-react";
import { useT } from "../i18n";
import { useRulesDirty } from "../lib/draft";
import { shortcut } from "../lib/platform";
import { type View, setView, useApp } from "../lib/store";

export const NAV: { view: View; icon: typeof Activity; key: `nav.${View}` }[] = [
  { view: "traffic", icon: Activity, key: "nav.traffic" },
  { view: "compare", icon: GitCompareArrows, key: "nav.compare" },
  { view: "rules", icon: WandSparkles, key: "nav.rules" },
  { view: "agents", icon: Bot, key: "nav.agents" },
  { view: "log", icon: ScrollText, key: "nav.log" },
  { view: "settings", icon: Settings, key: "nav.settings" },
];

export function NavRail() {
  const t = useT();
  const view = useApp((s) => s.view);
  const ruleErrors = useApp((s) => s.ruleErrors.length);
  const failed = useApp((s) => s.status.state === "failed");
  const rulesDirty = useRulesDirty();

  return (
    <nav className="flex w-[68px] shrink-0 flex-col items-center gap-1 border-r border-line bg-panel py-1.5">
      {NAV.map((n, i) => {
        const active = view === n.view;
        const Icon = n.icon;
        const alert = (n.view === "rules" && ruleErrors > 0) || (n.view === "settings" && failed);
        const unsaved = n.view === "rules" && rulesDirty && !alert;
        return (
          <button
            key={n.view}
            type="button"
            title={`${t(n.key)} (${shortcut(String(i + 1))})${unsaved ? ` · ${t("rules.unsaved")}` : ""}`}
            aria-current={active ? "page" : undefined}
            onClick={() => setView(n.view)}
            className={clsx(
              "relative flex h-12 w-[60px] flex-col items-center justify-center gap-0.5 rounded-lg transition-colors",
              n.view === "settings" && "mt-auto",
              active ? "bg-accent-soft text-accent" : "text-muted hover:bg-panel-2 hover:text-fg",
            )}
          >
            <Icon size={18} strokeWidth={2} />
            <span className="max-w-full truncate text-[10px] leading-[14px] font-medium">{t(n.key)}</span>
            {alert || unsaved ? (
              <span className={clsx("absolute top-1 right-3 size-2 rounded-full ring-2 ring-panel", alert ? "bg-danger" : "bg-warn")} />
            ) : null}
          </button>
        );
      })}
    </nav>
  );
}
