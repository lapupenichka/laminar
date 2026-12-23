import clsx from "clsx";
import { AlertTriangle, ArrowDown, ArrowUp, Plus, Regex, Trash2 } from "lucide-react";
import { Button, IconButton, Select, Switch } from "../../components/ui";
import { useT } from "../../i18n";
import { editPreset } from "../../lib/draft";
import type { Action, RewriteRule, RuleEdit, Scope, Source, Target } from "../../lib/types";

const ACTIONS: Action[] = ["Replace", "Edit", "Set", "Remove"];
const SCOPES: Scope[] = ["AllText", "System", "Messages", "Raw"];
const SOURCES: Source[] = ["System", "Message", "Reminder"];

const newTarget = (): Target => ({ unit: "Section", starts: "" });

function setAction(r: RewriteRule, action: Action) {
  if (action === "Replace") delete r.action;
  else {
    r.action = action;
    r.target ??= newTarget();
    r.is_regex = false;
    r.find = "";
  }
  if (action === "Edit") r.edits ??= [{ find: "", replace: "" }];
  else delete r.edits;
  if (action === "Edit" || action === "Remove") r.replace = "";
}

interface RuleProps {
  rule: RewriteRule;
  update: (change: (r: RewriteRule) => void) => void;
}

function Area({
  label,
  value,
  onChange,
  placeholder,
  invalid,
  rows = 2,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  invalid?: boolean;
  rows?: number;
}) {
  return (
    <label className="flex min-w-0 flex-col gap-1">
      <span className="text-[11.5px] font-medium text-muted">{label}</span>
      <textarea
        className="field mono min-h-[56px] resize-y leading-relaxed"
        rows={rows}
        spellCheck={false}
        placeholder={placeholder}
        aria-invalid={invalid}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  );
}

function ScopePicker({ rule, update }: RuleProps) {
  const t = useT();
  return (
    <Select<Scope | "Target">
      className="w-[190px] shrink-0"
      value={rule.target ? "Target" : rule.scope}
      onChange={(v) =>
        update((r) => {
          if (v === "Target") {
            r.target ??= newTarget();
          } else {
            delete r.target;
            r.scope = v;
          }
        })
      }
      options={([...SCOPES, "Target"] as const).map((v) => ({ value: v, label: t(`rules.scope.${v}`) }))}
    />
  );
}

function TargetFields({ target, onChange }: { target: Target; onChange: (t: Target) => void }) {
  const t = useT();
  return (
    <>
      <Select<Target["unit"]>
        className="w-[140px] shrink-0"
        value={target.unit}
        onChange={(unit) => onChange({ ...target, unit })}
        options={[
          { value: "Section", label: t("rules.unit.Section") },
          { value: "Prompt", label: t("rules.unit.Prompt") },
        ]}
      />
      <input
        className="field mono min-w-[140px] flex-1"
        placeholder={t("rules.starts")}
        title={target.starts || t("rules.starts")}
        spellCheck={false}
        aria-invalid={!target.starts.trim()}
        value={target.starts}
        onChange={(e) => onChange({ ...target, starts: e.target.value })}
      />
      <Select<Source | "any">
        className="w-[208px] shrink-0"
        value={target.in ?? "any"}
        onChange={(v) => {
          const { in: _, ...rest } = target;
          onChange(v === "any" ? rest : { ...rest, in: v });
        }}
        options={(["any", ...SOURCES] as const).map((v) => ({ value: v, label: t(`rules.source.${v}`) }))}
      />
    </>
  );
}

function EditList({ edits, onChange }: { edits: RuleEdit[]; onChange: (e: RuleEdit[]) => void }) {
  const t = useT();
  const set = (i: number, part: Partial<RuleEdit>) => {
    const next = { ...edits[i], ...part };
    if (next.at === "Match") delete next.at;
    if (next.at) delete next.find;
    else next.find ??= "";
    onChange(edits.map((e, k) => (k === i ? next : e)));
  };
  return (
    <div className="space-y-2">
      {edits.length === 0 ? <p className="text-[12px] text-muted">{t("rules.noEdits")}</p> : null}
      {edits.map((e, i) => (
        <div key={i} className="rounded-lg border border-line bg-sunken/40 p-2.5">
          <div className="mb-2 flex items-center gap-2">
            <Select<"Match" | "Start" | "End">
              className="w-[190px]"
              value={e.at ?? "Match"}
              onChange={(at) => set(i, { at })}
              options={(["Match", "Start", "End"] as const).map((v) => ({ value: v, label: t(`rules.at.${v}`) }))}
            />
            <div className="flex-1" />
            <IconButton icon={Trash2} label={t("common.delete")} tone="danger" onClick={() => onChange(edits.filter((_, k) => k !== i))} />
          </div>
          <div className={clsx("grid gap-2.5", !e.at && "grid-cols-2")}>
            {e.at ? null : <Area label={t("rules.find")} value={e.find ?? ""} onChange={(find) => set(i, { find })} />}
            <Area
              label={e.at ? t(`rules.at.${e.at}`) : t("rules.replace")}
              value={e.replace}
              placeholder={e.at ? undefined : t("rules.replaceEmpty")}
              onChange={(replace) => set(i, { replace })}
            />
          </div>
        </div>
      ))}
      <Button size="xs" variant="ghost" icon={Plus} onClick={() => onChange([...edits, { find: "", replace: "" }])}>
        {t("rules.addEdit")}
      </Button>
    </div>
  );
}

function Content({ rule, error, update }: RuleProps & { error?: string }) {
  const t = useT();
  switch (rule.action) {
    case "Edit":
      return <EditList edits={rule.edits ?? []} onChange={(edits) => update((r) => void (r.edits = edits))} />;
    case "Set":
      return (
        <Area
          label={t("rules.setText")}
          rows={Math.min(14, Math.max(3, rule.replace.split("\n").length))}
          value={rule.replace}
          onChange={(v) => update((r) => void (r.replace = v))}
        />
      );
    case "Remove":
      return <p className="text-[12px] text-muted">{t("rules.removeHelp")}</p>;
    default:
      return (
        <div className="grid grid-cols-2 gap-2.5">
          <Area
            label={rule.is_regex ? t("rules.findRegex") : t("rules.find")}
            value={rule.find}
            invalid={error != null}
            onChange={(v) => update((r) => void (r.find = v))}
          />
          <Area
            label={t("rules.replace")}
            placeholder={t("rules.replaceEmpty")}
            value={rule.replace}
            onChange={(v) => update((r) => void (r.replace = v))}
          />
        </div>
      );
  }
}

const MARKS = ["cwd", "memory", "scratchpad", "date"] as const;

function Marks({ rule }: { rule: RewriteRule }) {
  const t = useT();
  const texts = [rule.find, rule.replace, ...(rule.edits ?? []).flatMap((e) => [e.find ?? "", e.replace])];
  const used = MARKS.filter((m) => texts.some((s) => s.includes(`{{laminar.${m}}}`)));
  if (!used.length) return null;
  return (
    <div className="text-[11.5px] text-muted">
      {t("rules.marks")}
      <ul className="mt-1 space-y-0.5">
        {used.map((m) => (
          <li key={m}>
            <code className="mono text-accent">{`{{laminar.${m}}}`}</code> – {t(`rules.mark.${m}`)}
          </li>
        ))}
      </ul>
    </div>
  );
}

export function RuleCard({
  rule,
  index,
  count,
  presetId,
  error,
}: {
  rule: RewriteRule;
  index: number;
  count: number;
  presetId: number;
  error?: string;
}) {
  const t = useT();
  const update: RuleProps["update"] = (change) => editPreset(presetId, (p) => change(p.rules[index]));
  const move = (by: number) => editPreset(presetId, (p) => void p.rules.splice(index + by, 0, ...p.rules.splice(index, 1)));
  const remove = () => editPreset(presetId, (p) => void p.rules.splice(index, 1));

  const action = rule.action ?? "Replace";
  const { target } = rule;

  return (
    <div className={clsx("rounded-[10px] border bg-panel p-3 transition-opacity", error ? "border-danger/50" : "border-line", !rule.enabled && "opacity-60")}>
      <div className="flex items-center gap-2">
        <span className="tnum w-5 shrink-0 text-center text-[11.5px] text-faint">{index + 1}</span>
        <Switch size="sm" checked={rule.enabled} label={t("rules.enabled")} onChange={(on) => update((r) => void (r.enabled = on))} />
        <input
          className="field min-w-0 flex-1"
          placeholder={t("rules.rulePlaceholder", { n: index + 1 })}
          value={rule.name}
          onChange={(e) => update((r) => void (r.name = e.target.value))}
        />
        <Select<Action>
          className="w-[170px] shrink-0"
          value={action}
          onChange={(v) => update((r) => setAction(r, v))}
          options={ACTIONS.map((a) => ({ value: a, label: t(`rules.action.${a}`) }))}
        />
        <IconButton icon={ArrowUp} label={t("rules.moveUp")} disabled={index === 0} onClick={() => move(-1)} />
        <IconButton icon={ArrowDown} label={t("rules.moveDown")} disabled={index === count - 1} onClick={() => move(1)} />
        <IconButton icon={Trash2} label={t("rules.deleteRule")} tone="danger" onClick={remove} />
      </div>
      <div className="mt-2.5 space-y-2.5 pl-7">
        <div className="flex flex-wrap items-center gap-2">
          <span className="shrink-0 text-[11.5px] font-medium text-muted">{t("rules.where")}</span>
          {action === "Replace" ? <ScopePicker rule={rule} update={update} /> : null}
          {target ? <TargetFields target={target} onChange={(v) => update((r) => void (r.target = v))} /> : null}
          {action === "Replace" ? (
            <IconButton
              size="md"
              icon={Regex}
              label={rule.is_regex ? t("rules.regexOn") : t("rules.regexOff")}
              active={rule.is_regex}
              onClick={() => update((r) => void (r.is_regex = !r.is_regex))}
            />
          ) : null}
        </div>
        {target && !target.starts.trim() ? <p className="text-[11.5px] text-warn">{t("rules.startsMissing")}</p> : null}
        <Content rule={rule} error={error} update={update} />
        <Marks rule={rule} />
        {error ? (
          <div className="flex items-start gap-2 text-[12px] text-danger">
            <AlertTriangle size={13} className="mt-px shrink-0" />
            <span className="mono selectable break-all whitespace-pre-wrap">{error}</span>
          </div>
        ) : null}
        {rule.is_regex && !error ? <p className="text-[11.5px] text-faint">{t("rules.regexHelp")}</p> : null}
        {action === "Replace" && !target && rule.scope === "Raw" ? <p className="text-[11.5px] text-warn">{t("rules.rawHelp")}</p> : null}
      </div>
    </div>
  );
}
