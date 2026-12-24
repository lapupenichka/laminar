import { AlertTriangle, Info, RotateCw, X } from "lucide-react";
import { type ReactNode, useEffect } from "react";
import { FileDrop } from "./components/FileDrop";
import { NavRail, NAV } from "./components/NavRail";
import { ConfirmHost, Toasts } from "./components/Overlays";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { Button, Spinner } from "./components/ui";
import { useT } from "./i18n";
import { api } from "./lib/api";
import { hasMod, keyOf } from "./lib/platform";
import { type View, boot, dismissNotices, setView, useApp } from "./lib/store";
import { AgentsView } from "./views/AgentsView";
import { CompareView } from "./views/CompareView";
import { LogView } from "./views/LogView";
import { RulesView } from "./views/rules/RulesView";
import { SettingsView } from "./views/SettingsView";
import { TrafficView } from "./views/traffic/TrafficView";

const PAGES: Record<View, () => ReactNode> = {
  traffic: TrafficView,
  compare: CompareView,
  rules: RulesView,
  agents: AgentsView,
  log: LogView,
  settings: SettingsView,
};

function Notices() {
  const t = useT();
  const notices = useApp((s) => s.notices);
  if (!notices.length) return null;
  return (
    <div className="shrink-0 border-b border-warn/25 bg-warn-soft px-4 py-2.5">
      <div className="flex items-start gap-2.5 text-warn">
        <Info size={15} className="mt-px shrink-0" />
        <div className="selectable min-w-0 flex-1 space-y-1 text-[12.5px]">
          {notices.map((n, i) => (
            <div key={i}>{n}</div>
          ))}
        </div>
        <button
          type="button"
          aria-label={t("common.dismiss")}
          title={t("common.dismiss")}
          onClick={() => void dismissNotices()}
          className="shrink-0 rounded p-0.5 hover:bg-warn/15"
        >
          <X size={14} />
        </button>
      </div>
    </div>
  );
}

function Splash() {
  const t = useT();
  const phase = useApp((s) => s.phase);
  const error = useApp((s) => s.bootError);
  if (phase === "loading") {
    return (
      <div className="flex h-full items-center justify-center gap-2.5 text-muted">
        <Spinner /> {t("app.loading")}
      </div>
    );
  }
  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="card max-w-md p-6 text-center">
        <AlertTriangle size={22} className="mx-auto text-warn" />
        <div className="mt-3 text-[15px] font-semibold">{error === "no-tauri" ? t("app.noTauri") : t("app.bootFailed")}</div>
        <div className="selectable mt-1.5 text-muted">{error === "no-tauri" ? t("app.noTauriBody") : error}</div>
        {error !== "no-tauri" ? (
          <Button className="mt-4" variant="primary" icon={RotateCw} onClick={() => void boot()}>
            {t("app.retry")}
          </Button>
        ) : null}
      </div>
    </div>
  );
}

export function App() {
  const t = useT();
  const phase = useApp((s) => s.phase);
  const Page = PAGES[useApp((s) => s.view)];

  useEffect(() => {
    if (phase === "ready") void api.setEditsName(t("prompts.presetName"));
  }, [phase, t]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!hasMod(e) || e.altKey || e.shiftKey) return;
      const n = Number(/^Digit(\d)$/.exec(e.code)?.[1]);
      const view = keyOf(e) === "," ? "settings" : NAV[n - 1]?.view;
      if (!view) return;
      e.preventDefault();
      setView(view);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="flex h-full flex-col">
      <TitleBar />
      {phase !== "ready" ? (
        <div className="min-h-0 flex-1">
          <Splash />
        </div>
      ) : (
        <div className="flex min-h-0 flex-1">
          <NavRail />
          <main className="flex min-w-0 flex-1 flex-col bg-bg">
            <Notices />
            <Page />
          </main>
        </div>
      )}
      <StatusBar />
      <Toasts />
      <ConfirmHost />
      {phase === "ready" ? <FileDrop /> : null}
    </div>
  );
}
