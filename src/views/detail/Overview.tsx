import clsx from "clsx";
import { Ban, ChevronRight, Info } from "lucide-react";
import type { ReactNode } from "react";
import { RuleBadges } from "../../components/RuleBadges";
import { Alert, CopyButton, KV } from "../../components/ui";
import { useLang, useT } from "../../i18n";
import { fmtBytes, fmtDateTime, fmtDuration, fmtInt, fmtPercent, fmtTokens } from "../../lib/format";
import { kindLabel, placePath, promptGist } from "../../lib/prompts";
import { hitColor, isLive, modelLabel, purposeHint, tokensOf } from "../../lib/records";
import { showPrompt } from "../../lib/store";
import type { Detail, PromptHead, Summary } from "../../lib/types";

function Tile({ label, value, sub, color }: { label: string; value: string; sub?: string | null; color?: string }) {
  return (
    <div className="card min-w-0 px-3 py-2.5">
      <div className="truncate text-[11px] font-medium text-faint">{label}</div>
      <div className={clsx("tnum mt-1 truncate text-[19px] leading-tight font-semibold tracking-tight", color)}>{value}</div>
      {sub ? <div className="tnum mt-0.5 truncate text-[11.5px] text-muted">{sub}</div> : null}
    </div>
  );
}

function Card({ title, right, children }: { title: string; right?: string; children: ReactNode }) {
  return (
    <section className="card p-4">
      <div className="mb-3 flex items-center gap-2">
        <h3 className="text-[12.5px] font-semibold">{title}</h3>
        <div className="flex-1" />
        {right ? <span className="tnum text-[12px] text-muted">{right}</span> : null}
      </div>
      {children}
    </section>
  );
}

interface Share {
  label: string;
  color: string;
  value: number;
}

function Breakdown({ parts, format, extra }: { parts: Share[]; format: (n: number) => string; extra?: [string, string] | null }) {
  const total = parts.reduce((sum, p) => sum + p.value, 0);
  const line = (label: string, value: string, color?: string) => (
    <div key={label} className="flex items-center gap-2 text-[12px]">
      <span className={clsx("size-2 shrink-0 rounded-[3px]", color)} />
      <span className="text-muted">{label}</span>
      <span className="tnum ml-auto font-medium">{value}</span>
    </div>
  );
  return (
    <>
      <div className="flex h-2.5 w-full overflow-hidden rounded-full bg-panel-3">
        {parts.map((p) =>
          p.value > 0 ? (
            <div key={p.label} title={p.label} className={clsx("h-full", p.color)} style={{ width: `${(p.value / total) * 100}%` }} />
          ) : null,
        )}
      </div>
      <div className="mt-3 grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-4 gap-y-1.5">
        {parts.map((p) => line(p.label, format(p.value), p.color))}
        {extra ? line(...extra) : null}
      </div>
    </>
  );
}

function Id({ children }: { children: string }) {
  return (
    <span className="flex items-center gap-1">
      <span className="mono selectable truncate">{children}</span>
      <CopyButton text={children} />
    </span>
  );
}

function PromptsCard({ prompts }: { prompts: PromptHead[] }) {
  const t = useT();
  const lang = useLang();
  const chars = prompts.reduce((n, p) => n + p.chars, 0);
  return (
    <Card title={t("detail.tab.prompts")} right={t("conv.chars", { n: chars })}>
      <div className="-mx-2 -mb-1.5">
        {prompts.map((p) => (
          <button
            key={placePath(p.place)}
            type="button"
            onClick={() => showPrompt(p.place)}
            className="group flex h-7 w-full items-center gap-2 rounded-md px-2 text-left hover:bg-panel-2"
          >
            <span className="w-[150px] shrink-0 truncate font-medium">{kindLabel(p.kind, t)}</span>
            <span className="min-w-0 flex-1 truncate text-[12px] text-muted">{promptGist(p, t)}</span>
            <span className="tnum shrink-0 text-[11.5px] text-faint">{fmtInt(p.chars, lang)}</span>
            <ChevronRight size={14} className="shrink-0 text-faint group-hover:text-fg" />
          </button>
        ))}
      </div>
    </Card>
  );
}

function TimingCard({ s, total }: { s: Summary; total: number }) {
  const t = useT();
  const lang = useLang();
  const { ttft_ms: ttft, usage } = s;
  const answered = s.ttfb_ms ?? total;
  const started = ttft ?? answered;
  const receiving = total - started;
  const output = usage?.output_tokens ?? 0;
  const parts: Share[] = [{ label: t("overview.waiting"), color: "bg-faint", value: answered }];
  if (ttft != null) parts.push({ label: t("overview.toFirstToken"), color: "bg-info", value: started - answered });
  parts.push({ label: t(ttft != null ? "overview.generating" : "overview.body"), color: "bg-accent", value: receiving });
  return (
    <Card title={t("overview.timing")}>
      <Breakdown
        parts={parts}
        format={(ms) => fmtDuration(ms, lang)}
        extra={ttft != null && output > 0 && receiving > 0 ? [t("overview.speed"), `${Math.round((output / receiving) * 1000)} tok/s`] : null}
      />
    </Card>
  );
}

function TokensCard({ s }: { s: Summary }) {
  const t = useT();
  const lang = useLang();
  const { prompt, input, cacheRead, cacheWrite, output } = tokensOf([s]);
  return (
    <Card title={t("overview.tokens")} right={fmtInt(prompt + output, lang)}>
      <Breakdown
        parts={[
          { label: t("overview.cacheRead"), color: "bg-ok", value: cacheRead },
          { label: t("overview.cacheWrite"), color: "bg-violet", value: cacheWrite },
          { label: t("overview.uncached"), color: "bg-info", value: input },
          { label: t("overview.output"), color: "bg-accent", value: output },
        ]}
        format={(n) => fmtInt(n, lang)}
      />
    </Card>
  );
}

function RequestCard({ s }: { s: Summary }) {
  const t = useT();
  const lang = useLang();
  const model = modelLabel(s);
  const chat = s.kind !== "other";
  return (
    <Card title={t("overview.request")}>
      <KV
        rows={[
          [
            t("overview.model"),
            <span className="selectable">
              {model || "–"}
              {s.model && s.model !== model ? <span className="mono block text-[11.5px] text-muted">{s.model}</span> : null}
            </span>,
          ],
          [t("overview.started"), fmtDateTime(s.started_at, lang)],
          [t("overview.messages"), chat ? fmtInt(s.n_messages, lang) : null],
          [t("overview.tools"), chat ? fmtInt(s.n_tools, lang) : null],
          [t("overview.size"), s.rewritten ? `${fmtBytes(s.req_bytes)} → ${fmtBytes(s.fwd_bytes)}` : fmtBytes(s.req_bytes)],
          [t("overview.cwd"), s.cwd ? <span className="mono selectable wrap-anywhere">{s.cwd}</span> : null],
          [t("overview.session"), s.session_id ? <Id>{s.session_id}</Id> : null],
          [t("overview.client"), s.client ? <span className="selectable wrap-anywhere">{s.client}</span> : null],
        ]}
      />
    </Card>
  );
}

function ResponseCard({ s, d }: { s: Summary; d: Detail | null }) {
  const t = useT();
  const lang = useLang();
  const requestId = d?.response_headers.find(([k]) => k.toLowerCase() === "request-id")?.[1];
  const partial = s.resp_truncated ? ` (${t("overview.partial")})` : "";
  return (
    <Card title={t("overview.response")}>
      <KV
        rows={[
          [t("overview.status"), s.status ?? t(`state.${s.state}`)],
          [t("overview.stopReason"), s.stop_reason ?? "–"],
          [t("overview.size"), isLive(s) ? "…" : `${fmtBytes(s.resp_bytes)}${partial}`],
          [t("overview.events"), d?.response_events ? fmtInt(d.response_events, lang) : null],
          [t("overview.requestId"), requestId ? <Id>{requestId}</Id> : null],
        ]}
      />
      {s.response_preview ? (
        <div className="selectable mt-3 line-clamp-4 rounded-lg bg-sunken px-3 py-2 text-[12px] text-muted">{s.response_preview}</div>
      ) : null}
    </Card>
  );
}

const LIMIT = "anthropic-ratelimit-";

function LimitsCard({ limits }: { limits: [string, string][] }) {
  const t = useT();
  return (
    <Card title={t("overview.rateLimits")}>
      <div className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1">
        {limits.map(([k, v]) => (
          <div key={k} className="contents">
            <span className="mono text-[11.5px] text-muted">{k.slice(LIMIT.length)}</span>
            <span className="mono selectable text-[11.5px] break-all">{v}</span>
          </div>
        ))}
      </div>
    </Card>
  );
}

function Notices({ s }: { s: Summary }) {
  const t = useT();
  const about = purposeHint(s, t);
  const bound = s.status === 400 && /bound to a different conversation/i.test(s.error ?? "");
  return (
    <>
      {about ? (
        <Alert tone="info" icon={Info}>
          {about}
        </Alert>
      ) : null}
      {s.error ? (
        <Alert tone="danger">
          {s.error}
          {bound ? <div className="mt-1.5 text-fg">{t("overview.boundThinking")}</div> : null}
        </Alert>
      ) : null}
      {s.state === "cancelled" ? (
        <Alert tone="warn" icon={Ban}>
          {t("overview.cancelled")}
        </Alert>
      ) : null}
      {s.rewrite_warning ? (
        <Alert tone="warn">
          {t("overview.rewriteWarning")}: {s.rewrite_warning}
        </Alert>
      ) : null}
      {s.resp_truncated ? (
        <Alert tone="info" icon={Info}>
          {t("overview.truncated")}
        </Alert>
      ) : null}
    </>
  );
}

export function Overview({ s, d }: { s: Summary; d: Detail | null }) {
  const t = useT();
  const lang = useLang();
  const { prompt, cacheRead, output, hit } = tokensOf([s]);
  const total = s.duration_ms;
  const limits = d?.response_headers.filter(([k]) => k.toLowerCase().startsWith(LIMIT)) ?? [];

  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[980px] space-y-3 p-4">
        <Notices s={s} />
        <div className="grid grid-cols-2 gap-3 @min-[600px]:grid-cols-4">
          <Tile
            label={t("overview.duration")}
            value={isLive(s) && total == null ? "…" : fmtDuration(total, lang)}
            sub={s.ttfb_ms != null ? `${t("overview.ttfbShort")} ${fmtDuration(s.ttfb_ms, lang)}` : null}
          />
          <Tile
            label={t("overview.ttft")}
            value={fmtDuration(s.ttft_ms, lang)}
            sub={t(s.stream ? "overview.streamed" : "overview.notStreamed")}
          />
          <Tile
            label={t("overview.tokensInOut")}
            value={s.usage ? `${fmtTokens(prompt)} / ${fmtTokens(output)}` : "–"}
            sub={s.stop_reason}
          />
          <Tile
            label={t("overview.cacheHit")}
            value={hit == null ? "–" : fmtPercent(hit)}
            color={hit == null ? undefined : hitColor(hit)}
            sub={hit == null ? null : t("overview.cacheOf", { read: fmtTokens(cacheRead), total: fmtTokens(prompt) })}
          />
        </div>
        {d?.prompts.length ? <PromptsCard prompts={d.prompts} /> : null}
        {total ? <TimingCard s={s} total={total} /> : null}
        {prompt + output > 0 ? <TokensCard s={s} /> : null}
        <div className="grid gap-3 xl:grid-cols-2">
          <RequestCard s={s} />
          <ResponseCard s={s} d={d} />
        </div>
        {s.preset || s.ultracode ? (
          <Card title={t("overview.rewrite")}>
            <KV
              rows={[
                [t("overview.preset"), s.preset ?? "–"],
                [t("overview.applied"), s.applied_rules.length ? <RuleBadges rules={s.applied_rules} /> : t("overview.nothingApplied")],
              ]}
            />
          </Card>
        ) : null}
        {limits.length ? <LimitsCard limits={limits} /> : null}
      </div>
    </div>
  );
}
