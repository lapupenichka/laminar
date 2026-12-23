import clsx from "clsx";
import { Radio, Terminal } from "lucide-react";
import type { ReactNode } from "react";
import { useT } from "../i18n";
import { setFlags, setView, useApp } from "../lib/store";
import { ConnectSnippets } from "./ConnectSnippets";
import { RecordDot } from "./icons";
import { Alert, Button, Spinner } from "./ui";

function Step({ n, title, done, children }: { n: number; title: string; done?: boolean; children: ReactNode }) {
  return (
    <li className="flex gap-3.5">
      <span
        className={clsx(
          "tnum mt-px flex size-6 shrink-0 items-center justify-center rounded-full border text-[11.5px] font-semibold",
          done ? "border-accent/50 bg-accent-soft text-accent" : "border-line-strong text-muted",
        )}
      >
        {n}
      </span>
      <div className="min-w-0 flex-1 pb-1">
        <div className="font-medium">{title}</div>
        <div className="mt-2">{children}</div>
      </div>
    </li>
  );
}

export function Onboarding() {
  const t = useT();
  const status = useApp((s) => s.status);
  const capture = useApp((s) => s.flags.capture);

  return (
    <div className="flex min-h-0 flex-1 overflow-y-auto">
      <div className="m-auto w-full max-w-[640px] px-8 py-10">
        <div className="mb-7 flex items-center gap-3.5">
          <div className="relative flex size-11 items-center justify-center rounded-xl border border-line bg-panel text-accent">
            <Radio size={20} />
            {status.state === "running" ? (
              <span className="absolute -top-0.5 -right-0.5 size-2.5 animate-pulse-dot rounded-full bg-accent ring-2 ring-bg" />
            ) : null}
          </div>
          <div>
            <h1 className="text-[18px] font-semibold tracking-tight">{t("onboarding.title")}</h1>
            <p className="text-muted">{t("onboarding.subtitle")}</p>
          </div>
        </div>

        <ol className="card space-y-5 p-5">
          <Step n={1} title={t("onboarding.step1")} done={status.state === "running"}>
            {status.state === "running" ? (
              <div className="text-muted">
                {t("onboarding.listening")} <span className="mono text-fg">{status.listen}</span> →{" "}
                <span className="mono text-fg">{status.upstream}</span>
              </div>
            ) : status.state === "starting" ? (
              <div className="flex items-center gap-2 text-muted">
                <Spinner size={13} /> {t("title.proxyStarting")}
              </div>
            ) : (
              <Alert tone="danger" action={<Button onClick={() => setView("settings")}>{t("onboarding.changePort")}</Button>}>
                {status.error}
              </Alert>
            )}
          </Step>
          <Step n={2} title={t("onboarding.step2")}>
            <ConnectSnippets />
          </Step>
          <Step n={3} title={t("onboarding.step3")}>
            {capture ? (
              <div className="flex items-center gap-2 text-muted">
                <Terminal size={14} /> {t("onboarding.step3Body")}
              </div>
            ) : (
              <div className="flex items-center gap-3 text-warn">
                <span>{t("onboarding.paused")}</span>
                <Button size="xs" icon={RecordDot} onClick={() => void setFlags({ capture: true })}>
                  {t("onboarding.resume")}
                </Button>
              </div>
            )}
          </Step>
        </ol>
        <p className="mt-4 text-center text-[12px] text-faint">{t("onboarding.privacy")}</p>
      </div>
    </div>
  );
}
