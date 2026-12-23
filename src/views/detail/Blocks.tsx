import clsx from "clsx";
import {
  Bell,
  Brain,
  ChevronRight,
  CornerDownRight,
  FileText,
  Image as ImageIcon,
  type LucideIcon,
  Wrench,
} from "lucide-react";
import { type ReactNode, useMemo, useState } from "react";
import { Badge } from "../../components/ui";
import { useT } from "../../i18n";
import { type Block, type ToolDef, splitReminders } from "../../lib/conversation";
import { fmtBytes } from "../../lib/format";
import { showPrompt } from "../../lib/store";
import type { Place } from "../../lib/types";

export function Clip({ text, limit, className }: { text: string; limit: number; className?: string }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const cut = text.length > limit;
  return (
    <div className={className}>
      <div className="selectable break-words whitespace-pre-wrap">{cut && !open ? `${text.slice(0, limit)}…` : text}</div>
      {cut ? (
        <button type="button" onClick={() => setOpen(!open)} className="mt-1.5 text-[12px] font-medium text-accent hover:underline">
          {open ? t("conv.showLess") : t("conv.showAll", { n: text.length })}
        </button>
      ) : null}
    </div>
  );
}

function Json({ value, limit = 6000 }: { value: unknown; limit?: number }) {
  const text = useMemo(() => JSON.stringify(value, null, 2) ?? "null", [value]);
  return <Clip text={text} limit={limit} className="mono rounded-md bg-sunken px-3 py-2 text-[11.5px] leading-relaxed" />;
}

export function Disclosure({
  label,
  meta,
  icon: Icon,
  children,
  tone = "neutral",
  defaultOpen = false,
}: {
  label: ReactNode;
  meta?: ReactNode;
  icon?: LucideIcon;
  children: ReactNode;
  tone?: "neutral" | "violet";
  defaultOpen?: boolean;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <div className={clsx("rounded-lg border", tone === "violet" ? "border-violet/25 bg-violet-soft/40" : "border-line bg-sunken/60")}>
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="flex w-full items-center gap-2 px-2.5 py-1.5 text-left text-[12px] text-muted hover:text-fg"
      >
        <ChevronRight size={14} className={clsx("shrink-0 transition-transform", open && "rotate-90")} />
        {Icon ? <Icon size={14} className="shrink-0" /> : null}
        <span className="min-w-0 truncate font-medium">{label}</span>
        {meta ? <span className="tnum ml-auto shrink-0 text-[11px] text-faint">{meta}</span> : null}
      </button>
      {open ? <div className="border-t border-line/70 px-3 py-2.5">{children}</div> : null}
    </div>
  );
}

export function OpenPrompt({ place }: { place: Place }) {
  const t = useT();
  return (
    <button type="button" onClick={() => showPrompt(place)} className="text-[12px] font-medium text-accent hover:underline">
      {t("conv.openPrompt")}
    </button>
  );
}

export function CacheMark() {
  const t = useT();
  return (
    <Badge tone="ok" title={t("conv.cacheHint")}>
      {t("conv.cacheBreakpoint")}
    </Badge>
  );
}

interface TextPlace {
  index: number;
  block: number;
}

export function TextBlock({ text, limit = 4000, at }: { text: string; limit?: number; at?: TextPlace }) {
  const t = useT();
  let nth = 0;
  return (
    <div className="space-y-2">
      {splitReminders(text).map((s, i) =>
        s.reminder ? (
          <Disclosure
            key={i}
            label={
              <>
                {t("conv.reminder")} <span className="font-normal text-faint">{s.text.split("\n", 1)[0].slice(0, 140)}</span>
              </>
            }
            meta={t("conv.chars", { n: s.text.length })}
            icon={Bell}
          >
            <div className="space-y-2">
              <Clip text={s.text} limit={3000} className="text-[12px] text-muted" />
              {at ? <OpenPrompt place={{ at: "reminder", ...at, nth: nth++ }} /> : null}
            </div>
          </Disclosure>
        ) : (
          <Clip key={i} text={s.text.replace(/^\n+|\n+$/g, "")} limit={limit} className="leading-relaxed" />
        ),
      )}
    </div>
  );
}

export function ToolList({ tools }: { tools: ToolDef[] }) {
  const t = useT();
  return (
    <div className="grid gap-1.5">
      {tools.map((tool, i) => (
        <Disclosure
          key={i}
          label={
            <span className="flex items-center gap-2">
              <span className="mono text-fg">{tool.name}</span>
              {tool.kind ? <Badge>{tool.kind}</Badge> : null}
              {tool.cache ? <CacheMark /> : null}
            </span>
          }
          meta={tool.description ? t("conv.chars", { n: tool.description.length }) : undefined}
        >
          <div className="space-y-2">
            {tool.description ? <Clip text={tool.description} limit={2500} className="text-[12.5px] text-muted" /> : null}
            {tool.schema ? <Json value={tool.schema} limit={4000} /> : null}
          </div>
        </Disclosure>
      ))}
    </div>
  );
}

const TELLING = ["command", "file_path", "path", "pattern", "url", "query", "description", "prompt", "skill", "subject"];

function toolGist(input: unknown): string {
  const fields = Object(input) as Record<string, unknown>;
  for (const k of TELLING) {
    const v = fields[k];
    if (typeof v === "string" && v.trim()) return v.replace(/\s+/g, " ").trim();
  }
  return "";
}

function ToolCall({ b }: { b: Extract<Block, { type: "tool_use" }> }) {
  const t = useT();
  const gist = toolGist(b.input);
  return (
    <div className="rounded-lg border border-line bg-panel-2/50">
      <div className="flex items-center gap-2 px-3 py-2">
        <Wrench size={14} className="shrink-0 text-accent" />
        <span className="mono shrink-0 text-[12px] font-semibold text-accent">{b.name}</span>
        {gist ? <span className="mono selectable min-w-0 truncate text-[11.5px] text-muted">{gist}</span> : null}
        {b.cache ? <CacheMark /> : null}
      </div>
      <div className="border-t border-line/70 px-2 py-2">
        <Disclosure label={t("conv.input")} meta={fmtBytes(JSON.stringify(b.input ?? null).length)}>
          <Json value={b.input} />
        </Disclosure>
      </div>
    </div>
  );
}

function ToolResult({ b }: { b: Extract<Block, { type: "tool_result" }> }) {
  const t = useT();
  return (
    <div className={clsx("rounded-lg border", b.isError ? "border-danger/35 bg-danger-soft/40" : "border-line bg-sunken/50")}>
      <div className="flex items-center gap-2 px-3 py-1.5 text-[12px]">
        <CornerDownRight size={14} className={b.isError ? "text-danger" : "text-faint"} />
        <span className="mono font-medium text-muted">{b.toolName ?? t("conv.tool")}</span>
        {b.isError ? <Badge tone="danger">{t("conv.toolError")}</Badge> : null}
        {b.cache ? <CacheMark /> : null}
      </div>
      <div className="space-y-2 border-t border-line/60 px-3 py-2 text-[12.5px]">
        {b.content.length === 0 ? <span className="text-faint italic">{t("conv.empty")}</span> : null}
        {b.content.map((c, i) =>
          c.type === "text" ? (
            <Clip key={i} text={c.text} limit={1500} className="mono text-[11.5px] leading-relaxed text-fg/90" />
          ) : (
            <BlockView key={i} b={c} />
          ),
        )}
      </div>
    </div>
  );
}

function Attachment({ icon: Icon, name, mediaType, bytes }: { icon: LucideIcon; name: string; mediaType: string | null; bytes?: number | null }) {
  return (
    <div className="inline-flex items-center gap-2 rounded-lg border border-line bg-sunken px-3 py-1.5 text-[12px] text-muted">
      <Icon size={14} />
      {name}
      {mediaType ? <span className="mono text-[11px] text-faint">{mediaType}</span> : null}
      {bytes ? <span className="text-[11px] text-faint">{fmtBytes(bytes)}</span> : null}
    </div>
  );
}

export function BlockView({ b, at }: { b: Block; at?: TextPlace }) {
  const t = useT();
  switch (b.type) {
    case "text":
      return (
        <div>
          <TextBlock text={b.text} at={at} />
          {b.cache ? (
            <div className="mt-2">
              <CacheMark />
            </div>
          ) : null}
        </div>
      );
    case "thinking":
      return b.text ? (
        <Disclosure label={t("conv.thinking")} meta={t("conv.chars", { n: b.text.length })} icon={Brain} tone="violet">
          <Clip text={b.text} limit={6000} className="text-[12.5px] text-muted italic" />
        </Disclosure>
      ) : (
        <div className="flex items-center gap-2 text-[12px] text-faint italic">
          <Brain size={14} /> {t(b.redacted ? "conv.redactedThinking" : "conv.thinkingNoText")}
        </div>
      );
    case "tool_use":
      return <ToolCall b={b} />;
    case "tool_result":
      return <ToolResult b={b} />;
    case "image":
      return <Attachment icon={ImageIcon} name={t("conv.image")} mediaType={b.mediaType} bytes={b.bytes} />;
    case "document":
      return <Attachment icon={FileText} name={b.title ?? t("conv.document")} mediaType={b.mediaType} />;
    case "tools": {
      const names = b.tools.map((x) => x.name).join(", ");
      return (
        <Disclosure label={t(b.change === "added" ? "conv.toolsAdded" : "conv.toolsRemoved", { names })} meta={b.tools.length} icon={Wrench}>
          <ToolList tools={b.tools} />
        </Disclosure>
      );
    }
    case "other":
      return (
        <Disclosure label={b.kind} icon={FileText}>
          <Json value={b.raw} />
        </Disclosure>
      );
  }
}
