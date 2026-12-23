import clsx from "clsx";
import { Ban, Sparkles, WandSparkles } from "lucide-react";
import { Badge, Spinner } from "../../components/ui";
import { useLang, useT } from "../../i18n";
import { fmtClock, fmtDuration, fmtPercent, fmtTokens } from "../../lib/format";
import {
  hitColor,
  isFailure,
  isLive,
  isService,
  modelLabel,
  purposeHint,
  purposeLabel,
  recordLabel,
  stateTone,
  statusText,
  tokensOf,
} from "../../lib/records";
import type { Summary } from "../../lib/types";

export function rowHeight(r: Summary): number {
  return isService(r) ? 30 : 56;
}

const DOTS = { neutral: "bg-faint", accent: "bg-accent", warn: "bg-warn", danger: "bg-danger", ok: "bg-ok" };

function Lead({ r }: { r: Summary }) {
  return (
    <>
      <span className={clsx("size-2 shrink-0 rounded-full", DOTS[stateTone(r)], isLive(r) && "animate-pulse-dot")} />
      <span className="mono tnum shrink-0 text-[11px] text-faint">#{r.id}</span>
    </>
  );
}

function CacheHit({ r }: { r: Summary }) {
  const t = useT();
  const { prompt, cacheRead, cacheWrite, hit } = tokensOf([r]);
  if (hit == null || cacheRead + cacheWrite === 0) return null;
  return (
    <span
      title={t("traffic.cacheChip", { read: fmtTokens(cacheRead), write: fmtTokens(cacheWrite), total: fmtTokens(prompt) })}
      className={clsx("tnum shrink-0 text-[11px]", hitColor(hit))}
    >
      {fmtPercent(hit)}
    </span>
  );
}

function Outcome({ r }: { r: Summary }) {
  const t = useT();
  const lang = useLang();
  return (
    <>
      {r.rewritten ? (
        <span title={t("traffic.modifiedHint", { rules: r.applied_rules.join(", ") })} className="shrink-0 text-accent">
          <WandSparkles size={12} />
        </span>
      ) : null}
      {r.ultracode ? (
        <span title="Ultracode" className="shrink-0 text-violet">
          <Sparkles size={12} />
        </span>
      ) : null}
      <span className="flex-1" />
      <CacheHit r={r} />
      {isFailure(r) ? <Badge tone="danger">{statusText(r, t)}</Badge> : null}
      {r.state === "cancelled" ? (
        <span title={t("state.cancelled")} className="shrink-0 text-warn">
          <Ban size={12} />
        </span>
      ) : null}
      {isLive(r) ? (
        <Spinner size={12} className="shrink-0 text-accent" />
      ) : (
        <span className="tnum min-w-[42px] shrink-0 text-right text-[11.5px] text-muted">{fmtDuration(r.duration_ms, lang)}</span>
      )}
    </>
  );
}

function Turn({ r }: { r: Summary }) {
  const t = useT();
  const purpose = purposeLabel(r, t);
  return (
    <>
      <span className="flex min-w-0 items-center gap-2">
        <Lead r={r} />
        <span className="max-w-[55%] shrink-0 truncate font-medium" title={r.model ?? undefined}>
          {modelLabel(r) || r.kind}
        </span>
        {purpose ? (
          <Badge tone="info" title={purposeHint(r, t) ?? undefined}>
            {purpose}
          </Badge>
        ) : null}
        {r.n_messages ? <span className="tnum min-w-0 truncate text-[11px] text-faint">{t("traffic.msgs", { n: r.n_messages })}</span> : null}
        <Outcome r={r} />
      </span>
      <span className="flex min-w-0 items-center gap-2 pl-4">
        <span className={clsx("min-w-0 flex-1 truncate text-[12px]", r.preview ? "text-muted" : "text-faint italic")}>
          {r.preview || t("traffic.noPreview")}
        </span>
        <span className="tnum shrink-0 text-[11px] text-faint">{fmtClock(r.started_at)}</span>
      </span>
    </>
  );
}

function Service({ r }: { r: Summary }) {
  const t = useT();
  const purpose = purposeLabel(r, t);
  const more = r.title ?? (r.purpose === "suggestion" && !r.response_preview.startsWith("[") ? r.response_preview : "");
  return (
    <>
      <Lead r={r} />
      <span className={clsx("shrink-0 text-muted", !purpose && "mono max-w-[70%] truncate text-[11.5px]")}>{purpose ?? recordLabel(r, t)}</span>
      <span className="min-w-0 truncate text-faint">{more || modelLabel(r)}</span>
      <Outcome r={r} />
    </>
  );
}

export function Row({ r, selected, onClick }: { r: Summary; selected: boolean; onClick: () => void }) {
  const t = useT();
  const service = isService(r);
  return (
    <button
      type="button"
      onClick={onClick}
      title={service ? (purposeHint(r, t) ?? undefined) : undefined}
      className={clsx(
        "relative flex h-full w-full border-b border-line/60 px-3.5 text-left transition-colors",
        selected ? "bg-panel-3" : service ? "bg-sunken/50 hover:bg-panel-2/70" : "hover:bg-panel-2/70",
        service ? "items-center gap-2 text-[12px]" : "flex-col justify-center gap-0.5",
      )}
    >
      {selected ? <span className="absolute inset-y-0 left-0 w-[3px] bg-accent" /> : null}
      {service ? <Service r={r} /> : <Turn r={r} />}
    </button>
  );
}
