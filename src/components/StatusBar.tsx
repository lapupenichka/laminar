import clsx from "clsx";
import { useMemo } from "react";
import { useT } from "../i18n";
import { fmtBytes, fmtPercent, fmtTokens } from "../lib/format";
import { tokensOf } from "../lib/records";
import { useApp } from "../lib/store";

export function StatusBar() {
  const t = useT();
  const records = useApp((s) => s.records);
  const stats = useApp((s) => s.stats);
  const capture = useApp((s) => s.flags.capture);
  const version = useApp((s) => s.version);

  const { prompt, output, hit } = useMemo(() => tokensOf(records.values()), [records]);

  return (
    <footer className="flex h-6 shrink-0 items-center gap-4 border-t border-line bg-panel px-3 text-[11px] text-muted">
      <span className="flex items-center gap-1.5">
        <span className={clsx("size-1.5 rounded-full", capture ? "animate-pulse-dot bg-danger" : "bg-faint")} />
        {capture ? t("status.capturing") : t("status.paused")}
      </span>
      <span className="tnum">{t("status.requests", { n: stats.count })}</span>
      <span className="tnum" title={t("status.memoryHint", { raw: fmtBytes(stats.raw_bytes) })}>
        {fmtBytes(stats.mem_bytes)} / {fmtBytes(stats.budget_bytes)}
        {stats.mem_bytes > stats.budget_bytes * 0.9 ? <span className="ml-1 text-warn">●</span> : null}
      </span>
      <div className="flex-1" />
      {prompt + output > 0 ? (
        <span className="tnum flex items-center gap-3" title={t("status.tokensHint")}>
          <span>
            {t("status.in")} <span className="text-fg">{fmtTokens(prompt)}</span>
          </span>
          <span>
            {t("status.out")} <span className="text-fg">{fmtTokens(output)}</span>
          </span>
          {hit != null ? (
            <span>
              {t("status.cache")} <span className="text-ok">{fmtPercent(hit)}</span>
            </span>
          ) : null}
        </span>
      ) : null}
      <span className="text-faint">v{version}</span>
    </footer>
  );
}
