import clsx from "clsx";
import {
  BadgeCheck,
  Bell,
  Bot,
  ChevronRight,
  type LucideIcon,
  MessageSquareCode,
  Pencil,
  Receipt,
  ScrollText,
  Trash2,
  Undo2,
} from "lucide-react";
import { useMemo, useState } from "react";
import { InlineDiff, PromptText } from "../../../components/PromptText";
import { Badge, CopyButton, IconButton, Segmented } from "../../../components/ui";
import { useLang, useT } from "../../../i18n";
import { fmtInt } from "../../../lib/format";
import { type SectionNode, diffOf, kindLabel, placePath, promptGist, sectionTree } from "../../../lib/prompts";
import type { PromptKind, PromptState, PromptView, RewriteRule } from "../../../lib/types";
import { askAgent, change, remove, startEditing, useEditedSection } from "./actions";
import { Editor } from "./Editor";
import { useFold } from "./folds";
import { type Unit, textsOf, unitName } from "./unit";

const ICONS: Record<PromptKind, LucideIcon> = {
  billing: Receipt,
  identity: BadgeCheck,
  instructions: ScrollText,
  message: MessageSquareCode,
  reminder: Bell,
};

interface Shared {
  id: number;
  n: number;
  p: PromptView;
  rules: RewriteRule[];
  q: string;
  onlyChanged: boolean;
}

function StateBadge({ state }: { state: PromptState }) {
  const t = useT();
  if (state === "same") return null;
  return <Badge tone={state === "changed" ? "accent" : "danger"}>{t(`prompts.${state}`)}</Badge>;
}

function Size({ before, after }: { before: number; after: number }) {
  const t = useT();
  const lang = useLang();
  return (
    <span className="tnum" title={t("conv.chars", { n: after })}>
      {before === after ? fmtInt(after, lang) : `${fmtInt(before, lang)} → ${fmtInt(after, lang)}`}
    </span>
  );
}

function Actions({ u, rules }: { u: Unit; rules: RewriteRule[] }) {
  const t = useT();
  const { state, before, after, rules: own } = textsOf(u);
  return (
    <span className="flex shrink-0 items-center">
      <CopyButton size="xs" text={() => (state === "removed" ? before : after).trim()} />
      <IconButton size="xs" icon={Bot} label={t("prompts.ask")} onClick={() => askAgent(u, t)} />
      <IconButton
        size="xs"
        icon={Pencil}
        label={t(u.section == null ? "prompts.editAll" : "prompts.edit")}
        onClick={() => void startEditing(u, rules, t)}
      />
      {own.length ? (
        <IconButton size="xs" icon={Undo2} label={t("prompts.restoreHint")} onClick={() => void change(u, { do: "restore" }, t)} />
      ) : (
        <IconButton
          size="xs"
          icon={Trash2}
          tone="danger"
          label={t("prompts.removeHint")}
          disabled={state === "removed"}
          onClick={() => void remove(u, t)}
        />
      )}
    </span>
  );
}

function UnitText({ u, q }: { u: Unit; q: string }) {
  const t = useT();
  const [show, setShow] = useState<"diff" | "after" | "before">("diff");
  const { state, before, after } = textsOf(u);
  const rows = useMemo(() => {
    const { p, section } = u;
    if (state !== "changed" || !p.diff) return [];
    if (section == null) return p.diff.rows;
    const s = p.sections[section];
    return diffOf(p.diff, p.text, s.at, p.next ?? p.text, s.next_at);
  }, [u, state]);

  if (state === "same") return <PromptText text={before} q={q} />;
  if (state === "removed") {
    return (
      <div>
        <p className="mb-2 text-[12px] text-danger">{t("prompts.notSent")}</p>
        <PromptText text={before} q={q} className="opacity-55" />
      </div>
    );
  }
  return (
    <div className="space-y-2.5">
      <Segmented
        size="xs"
        value={show}
        onChange={setShow}
        options={[
          { value: "diff", label: t("prompts.view.diff") },
          { value: "after", label: t("prompts.view.after") },
          { value: "before", label: t("prompts.view.before") },
        ]}
      />
      {show === "diff" ? <InlineDiff rows={rows} /> : <PromptText text={show === "after" ? after : before} q={q} />}
    </div>
  );
}

function ownText(p: PromptView, node: SectionNode): string {
  return p.text.slice(node.s.at[0], node.children[0]?.s.at[0] ?? node.s.at[1]);
}

function found(p: PromptView, node: SectionNode, q: string): boolean {
  const changed = node.s.state === "changed" ? (p.next ?? "").slice(...node.s.next_at) : "";
  const texts = [ownText(p, node), node.s.title, changed];
  return texts.some((s) => s.toLowerCase().includes(q)) || node.children.some((c) => found(p, c, q));
}

function SectionRow({ node, depth, ...shared }: Shared & { node: SectionNode; depth: number }) {
  const { id, n, p, rules, q, onlyChanged } = shared;
  const { s, index, children } = node;
  const t = useT();
  const u: Unit = useMemo(() => ({ id, n, p, section: index }), [id, n, p, index]);
  const editing = useEditedSection(id, p.place) === index;
  const [open, toggle] = useFold(p.place, index, false);

  if (q && !found(p, node, q)) return null;
  if (onlyChanged && s.state === "same") return null;

  const asOne = s.state !== "same" && (s.rules.length > 0 || !children.some((c) => c.s.state !== "same"));
  const shown = editing || q !== "" || open || (onlyChanged && !asOne);
  const name = unitName(u, t);
  const { before, after } = textsOf(u);
  const indent = 12 + depth * 20;

  let text = null;
  if (editing) text = <Editor u={u} />;
  else if (asOne) text = <UnitText u={u} q={q} />;
  else if (!onlyChanged) text = <PromptText text={ownText(p, node)} q={q} />;

  return (
    <div className={clsx(depth === 0 && "border-t border-line/70")}>
      <div className="group/row flex h-8 items-center pr-2 hover:bg-panel-2/60" style={{ paddingLeft: indent }}>
        <button type="button" aria-expanded={shown} onClick={toggle} className="flex h-full min-w-0 flex-1 items-center gap-2 pr-2 text-left">
          <ChevronRight size={14} className={clsx("shrink-0 text-faint transition-transform", shown && "rotate-90")} />
          <span className={clsx("max-w-[75%] shrink-0 truncate", s.state === "removed" && "text-faint line-through")}>{name}</span>
          <StateBadge state={s.state} />
          <span className="min-w-0 flex-1 truncate text-[11.5px] text-faint">{name === s.title ? "" : s.title}</span>
          <span className="shrink-0 text-[11.5px] text-faint">
            <Size before={before.trimEnd().length} after={after.trimEnd().length} />
          </span>
        </button>
        <span
          className={clsx("transition-opacity group-focus-within/row:opacity-100 group-hover/row:opacity-100", !shown && "opacity-0")}
        >
          <Actions u={u} rules={rules} />
        </span>
      </div>
      {shown && text ? (
        <div className="pt-0.5 pr-3 pb-3" style={{ paddingLeft: indent + 22 }}>
          {text}
        </div>
      ) : null}
      {shown && !editing && !asOne ? children.map((c) => <SectionRow key={c.index} node={c} depth={depth + 1} {...shared} />) : null}
    </div>
  );
}

function ChangedBy({ p, rules }: { p: PromptView; rules: RewriteRule[] }) {
  const t = useT();
  if (p.state !== "changed") return null;
  const about = new Set([...p.rules, ...p.sections.flatMap((s) => s.rules)]);
  const general = p.changed_by.filter((i) => !about.has(i)).map((i) => rules[i]?.name || t("rules.rulePlaceholder", { n: i + 1 }));
  const ultracode = p.changed_by.length === 0;
  if (!general.length && !ultracode) return null;
  return (
    <p className={clsx("border-t border-line/70 px-3 py-2 text-[12px]", ultracode ? "text-violet" : "text-muted")}>
      {ultracode ? t("prompts.byUltracode") : t("prompts.byRules", { rules: general.join(", ") })}
    </p>
  );
}

export function promptAnchor(p: PromptView): string {
  return `prompt-${placePath(p.place)}`;
}

export function PromptCard({ first, focused, ...shared }: Shared & { first: boolean; focused: boolean }) {
  const { id, n, p, rules, q, onlyChanged } = shared;
  const t = useT();
  const u: Unit = useMemo(() => ({ id, n, p, section: null }), [id, n, p]);
  const edited = useEditedSection(id, p.place);

  const asOne = p.state === "removed" || !p.sections.length || (p.state === "changed" && p.rules.some((i) => rules[i]?.action === "Set"));
  const nodes = useMemo(() => (asOne ? [] : sectionTree(p.sections)), [asOne, p.sections]);
  const [open, toggle] = useFold(p.place, null, first && !asOne);
  const shown = edited !== undefined || q !== "" || onlyChanged || open;

  const Icon = ICONS[p.kind];
  const { before, after } = textsOf(u);

  let content;
  if (edited === null) {
    content = (
      <div className="border-t border-line/70 p-3">
        <Editor u={u} />
      </div>
    );
  } else {
    content = (
      <>
        <ChangedBy p={p} rules={rules} />
        {asOne ? (
          <div className="border-t border-line/70 px-3 py-3">
            <UnitText u={u} q={q} />
          </div>
        ) : null}
        {nodes.map((node) => (
          <SectionRow key={node.index} node={node} depth={0} {...shared} />
        ))}
      </>
    );
  }

  return (
    <article id={promptAnchor(p)} className={clsx("card overflow-hidden", focused && "animate-flash")}>
      <div className="flex items-center pr-2 hover:bg-panel-2/40">
        <button type="button" aria-expanded={shown} onClick={toggle} className="flex min-w-0 flex-1 items-center gap-2.5 py-2 pr-2 pl-3 text-left">
          <Icon size={16} className={clsx("shrink-0", shown ? "text-accent" : "text-faint")} />
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-2">
              <span className={clsx("truncate font-medium", p.state === "removed" && "text-faint line-through")}>{kindLabel(p.kind, t)}</span>
              <StateBadge state={p.state} />
              {p.cache ? (
                <Badge tone="ok" title={t("prompts.cacheHint", { ttl: p.cache })} className="@max-[560px]:hidden">
                  {t("conv.cacheBreakpoint")} {p.cache}
                </Badge>
              ) : null}
              {p.tools.length ? <Badge title={p.tools.join("\n")}>{t("prompts.newTools", { n: p.tools.length })}</Badge> : null}
            </span>
            <span className="block truncate text-[12px] text-muted">{promptGist(p, t)}</span>
          </span>
          <span className="shrink-0 text-right text-[11.5px] text-muted">
            <span className="block">
              <Size before={before.length} after={after.length} />
            </span>
            <span className="mono block text-[10.5px] text-faint">{placePath(p.place)}</span>
          </span>
        </button>
        <Actions u={u} rules={rules} />
      </div>
      {shown ? content : null}
    </article>
  );
}
