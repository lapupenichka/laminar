import { useVirtualizer } from "@tanstack/react-virtual";
import clsx from "clsx";
import { ArrowDownToLine, ArrowUpToLine, Bot, type LucideIcon, MessageSquareCode, ScrollText, User, Wrench } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { Badge, Empty, IconButton, Spinner } from "../../components/ui";
import { useT } from "../../i18n";
import {
  type Block,
  type Conversation,
  type SystemBlock,
  type ToolDef,
  type Turn,
  parseConversation,
  parseResponse,
} from "../../lib/conversation";
import { kindLabel, promptGist } from "../../lib/prompts";
import { isLive } from "../../lib/records";
import type { Detail, PromptHead, Summary } from "../../lib/types";
import { BlockView, CacheMark, Clip, Disclosure, OpenPrompt, TextBlock, ToolList } from "./Blocks";
import { Toolbar, type Version, VersionPicker } from "./Toolbar";

function Params({ conv }: { conv: Conversation }) {
  const t = useT();
  return (
    <div className="flex flex-wrap items-center gap-1.5 pt-2">
      {conv.model ? <Badge tone="info">{conv.model}</Badge> : null}
      {conv.params.map(([k, v]) => {
        const s = typeof v === "string" ? v : JSON.stringify(v);
        return (
          <span key={k} title={s} className="mono inline-flex max-w-[360px] items-center gap-1 rounded-[5px] bg-panel-3 px-1.5 py-px text-[11px]">
            <span className="text-faint">{k}</span>
            <span className="truncate text-muted">{s}</span>
          </span>
        );
      })}
      {conv.params.length === 0 && !conv.model ? <span className="text-faint">{t("conv.noParams")}</span> : null}
    </div>
  );
}

function Section({ icon: Icon, title, meta, right, children }: { icon: LucideIcon; title: string; meta: string; right?: ReactNode; children: ReactNode }) {
  return (
    <section className="card p-3">
      <div className="mb-2.5 flex items-center gap-2">
        <Icon size={14} className="text-faint" />
        <h3 className="text-[12.5px] font-semibold">{title}</h3>
        <span className="tnum text-[11.5px] text-faint">{meta}</span>
        <div className="flex-1" />
        {right}
      </div>
      {children}
    </section>
  );
}

function SystemSection({ blocks, heads }: { blocks: SystemBlock[]; heads: PromptHead[] }) {
  const t = useT();
  const label = (b: SystemBlock, i: number) => {
    const line = b.text.split("\n").find((l) => l.trim())?.slice(0, 120) ?? `#${i}`;
    const head = heads.find((h) => h.place.at === "system" && h.place.index === i);
    if (!head) return line;
    return (
      <>
        <span className="text-fg/90">{kindLabel(head.kind, t)}</span> <span className="ml-1 font-normal text-faint">{line}</span>
      </>
    );
  };
  const total = blocks.reduce((n, b) => n + b.text.length, 0);
  return (
    <Section
      icon={ScrollText}
      title={t("conv.system")}
      meta={`${t("conv.blocks", { n: blocks.length })} · ${t("conv.chars", { n: total })}`}
      right={<OpenPrompt place={{ at: "system", index: 0 }} />}
    >
      <div className="space-y-2">
        {blocks.map((b, i) => (
          <Disclosure
            key={i}
            label={label(b, i)}
            meta={
              <span className="flex items-center gap-2">
                {b.cache ? <CacheMark /> : null}
                {t("conv.chars", { n: b.text.length })}
              </span>
            }
            defaultOpen={blocks.length === 1 && b.text.length < 1500}
          >
            <TextBlock text={b.text} limit={8000} />
          </Disclosure>
        ))}
      </div>
    </Section>
  );
}

function ToolsSection({ tools }: { tools: ToolDef[] }) {
  const t = useT();
  return (
    <Section icon={Wrench} title={t("conv.tools")} meta={t("conv.toolCount", { n: tools.length })}>
      <ToolList tools={tools} />
    </Section>
  );
}

function Message({
  icon: Icon,
  look,
  name,
  mark,
  blocks,
  children,
}: {
  icon: LucideIcon;
  look: string;
  name: ReactNode;
  mark?: ReactNode;
  blocks: Block[];
  children: (b: Block, i: number) => ReactNode;
}) {
  const t = useT();
  return (
    <div className="flex gap-3">
      <div className={clsx("mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-full border", look)}>
        <Icon size={16} />
      </div>
      <div className="min-w-0 flex-1">
        <div className="mb-1.5 flex items-center gap-2 text-[12px]">
          <span className="font-semibold">{name}</span>
          {mark}
        </div>
        <div className="space-y-2.5">
          {blocks.map(children)}
          {blocks.length === 0 ? <span className="text-faint italic">{t("conv.empty")}</span> : null}
        </div>
      </div>
    </div>
  );
}

const Index = ({ turn }: { turn: Turn }) => <span className="mono tnum text-[11px] text-faint">#{turn.index}</span>;

function SystemTurn({ turn, heads }: { turn: Turn; heads: PromptHead[] }) {
  const t = useT();
  const own = heads.filter((h) => h.place.at === "message" && h.place.index === turn.index);
  const listed = turn.blocks.filter((b) => b.type === "text" && b.text.trim());
  return (
    <Message
      icon={MessageSquareCode}
      look="border-dashed border-line-strong text-faint"
      name={<span className="text-muted">{t("conv.systemMessage")}</span>}
      mark={<Index turn={turn} />}
      blocks={turn.blocks}
    >
      {(b, i) => {
        if (b.type !== "text") return <BlockView key={i} b={b} />;
        const head = own[listed.indexOf(b)];
        return (
          <Disclosure
            key={i}
            label={head ? promptGist(head, t) : b.text.trim().split("\n", 1)[0]}
            meta={t("conv.chars", { n: b.text.length })}
            icon={MessageSquareCode}
          >
            <div className="space-y-2">
              <Clip text={b.text} limit={4000} className="text-[12.5px] text-muted" />
              {head ? <OpenPrompt place={head.place} /> : null}
            </div>
          </Disclosure>
        );
      }}
    </Message>
  );
}

function ChatTurn({ turn }: { turn: Turn }) {
  const t = useT();
  const user = turn.role === "user";
  const results = user && turn.blocks.length > 0 && turn.blocks.every((b) => b.type === "tool_result");
  return (
    <Message
      icon={user ? User : Bot}
      look={user ? "border-info/30 bg-info-soft text-info" : "border-line-strong bg-panel-2 text-muted"}
      name={t(results ? "conv.toolResults" : user ? "conv.user" : "conv.assistant")}
      mark={<Index turn={turn} />}
      blocks={turn.blocks}
    >
      {(b, i) => <BlockView key={i} b={b} at={user ? { index: turn.index, block: i } : undefined} />}
    </Message>
  );
}

function Response({ s, blocks }: { s: Summary; blocks: Block[] | null }) {
  const t = useT();
  const live = isLive(s);
  let content;
  if (blocks) {
    content = (
      <Message
        icon={Bot}
        look="border-accent/40 bg-accent-soft text-accent"
        name={t("conv.response")}
        mark={live ? <Spinner size={12} className="text-accent" /> : null}
        blocks={blocks}
      >
        {(b, i) => <BlockView key={i} b={b} />}
      </Message>
    );
  } else if (live) {
    content = (
      <div className="flex items-center gap-2 pl-10 text-muted">
        <Spinner size={13} className="text-accent" /> {t("body.waiting")}
      </div>
    );
  } else {
    content = <div className={clsx("selectable pl-10", s.error ? "text-danger" : "text-muted")}>{s.error ?? t("body.noResponse")}</div>;
  }
  return <div className="mt-1 border-t border-dashed border-line-strong pt-4 pb-4">{content}</div>;
}

export function ConversationTab({ s, d }: { s: Summary; d: Detail }) {
  const t = useT();
  const [version, setVersion] = useState<Version>("original");
  const forwarded = version === "forwarded" && d.forwarded != null;
  const request = forwarded ? d.forwarded! : d.request;
  const heads = forwarded ? d.forwarded_prompts : d.prompts;
  const conv = useMemo(() => parseConversation(request), [request]);
  const response = useMemo(() => parseResponse(d.response), [d.response]);

  const items = useMemo(() => {
    if (!conv) return [];
    const out = [<Params conv={conv} />];
    if (conv.system.length) out.push(<SystemSection blocks={conv.system} heads={heads} />);
    if (conv.tools.length) out.push(<ToolsSection tools={conv.tools} />);
    for (const turn of conv.turns) {
      out.push(<div className="py-1.5">{turn.role === "system" ? <SystemTurn turn={turn} heads={heads} /> : <ChatTurn turn={turn} />}</div>);
    }
    if (s.kind === "messages") out.push(<Response s={s} blocks={response} />);
    return out;
  }, [conv, heads, response, s]);

  const scroller = useRef<HTMLDivElement>(null);
  const v = useVirtualizer({
    count: items.length,
    getScrollElement: () => scroller.current,
    estimateSize: (i) => (i === 0 ? 44 : 140),
    overscan: 6,
  });
  const toEnd = () => v.scrollToIndex(items.length - 1, { align: "end" });

  useEffect(() => {
    if (!conv) return;
    const frame = requestAnimationFrame(toEnd);
    return () => cancelAnimationFrame(frame);
  }, [version]);

  if (!conv) return <Empty title={t("conv.notJson")} />;

  return (
    <>
      <Toolbar>
        {d.forwarded != null ? <VersionPicker value={version} onChange={setVersion} /> : null}
        <span className="tnum text-[12px] text-muted">
          {t("conv.turns", { n: conv.turns.length })} · {t("conv.toolCount", { n: conv.tools.length })}
        </span>
        <div className="flex-1" />
        <IconButton icon={ArrowUpToLine} label={t("conv.top")} onClick={() => v.scrollToIndex(0, { align: "start" })} />
        <IconButton icon={ArrowDownToLine} label={t("conv.bottom")} onClick={toEnd} />
      </Toolbar>
      <div ref={scroller} className="min-h-0 flex-1 overflow-y-auto">
        <div style={{ height: v.getTotalSize() }} className="relative mx-auto max-w-[980px]">
          {v.getVirtualItems().map((it) => (
            <div
              key={it.key}
              data-index={it.index}
              ref={v.measureElement}
              style={{ transform: `translateY(${it.start}px)` }}
              className="absolute inset-x-0 top-0 px-4 py-1.5"
            >
              {items[it.index]}
            </div>
          ))}
        </div>
      </div>
    </>
  );
}
