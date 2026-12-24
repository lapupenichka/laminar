import clsx from "clsx";
import { AlertTriangle, GitBranch, type LucideIcon, Plus, Upload, WandSparkles } from "lucide-react";
import { type ReactNode, useRef } from "react";
import { Badge, Button, IconButton, PaneTitle } from "../../components/ui";
import { useT } from "../../i18n";
import { type Draft, type Selection, editDraft, newRule, useDraft } from "../../lib/draft";
import { importPresets } from "../../lib/transfer";
import type { RuleError } from "../../lib/types";

function Item({
  active,
  icon: Icon,
  title,
  count,
  onClick,
  children,
}: {
  active: boolean;
  icon: LucideIcon;
  title: string;
  count: number;
  onClick: () => void;
  children?: ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={clsx(
        "flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-left transition-colors",
        active ? "bg-panel-3" : "hover:bg-panel-2",
      )}
    >
      <Icon size={14} className={active ? "text-accent" : "text-faint"} />
      <span className="min-w-0 flex-1 truncate font-medium">{title}</span>
      {children}
      <span className="tnum shrink-0 text-[11px] text-faint">{count}</span>
    </button>
  );
}

function ImportButton() {
  const t = useT();
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <Button size="xs" variant="ghost" icon={Upload} title={t("rules.importHint")} onClick={() => input.current!.click()}>
        {t("rules.import")}
      </Button>
      <input
        ref={input}
        type="file"
        accept=".json,application/json"
        multiple
        hidden
        onChange={(e) => {
          void importPresets([...e.target.files!], t);
          e.target.value = "";
        }}
      />
    </>
  );
}

export function PresetList({ draft, sel, errors }: { draft: Draft; sel: Selection; errors: RuleError[] }) {
  const t = useT();
  const pick = (sel: Selection) => useDraft.setState({ sel });
  const add = () => {
    const id = draft.next_id;
    editDraft((d) => {
      d.presets.push({ id, name: t("rules.newPresetName", { n: d.presets.length + 1 }), rules: [newRule()] });
      d.next_id = id + 1;
      d.default_preset ??= id;
    });
    pick({ kind: "preset", id });
  };
  return (
    <section className="card p-1.5">
      <PaneTitle
        className="py-1 pr-0.5 pl-2"
        right={
          <>
            <ImportButton />
            <IconButton icon={Plus} label={t("rules.newPreset")} onClick={add} />
          </>
        }
      >
        {t("rules.presets")}
      </PaneTitle>
      {draft.presets.length === 0 ? <div className="px-2.5 pt-1 pb-2.5 text-[12px] text-muted">{t("rules.noPresets")}</div> : null}
      {draft.presets.map((p) => (
        <Item
          key={p.id}
          active={sel?.kind === "preset" && sel.id === p.id}
          icon={WandSparkles}
          title={p.name || t("rules.untitled")}
          count={p.rules.length}
          onClick={() => pick({ kind: "preset", id: p.id })}
        >
          {errors.some((e) => e.preset_id === p.id) ? <AlertTriangle size={13} className="shrink-0 text-danger" /> : null}
          {draft.default_preset === p.id ? <Badge tone="accent">{t("rules.default")}</Badge> : null}
        </Item>
      ))}
      <div className="mx-2 my-1 h-px bg-line" />
      <Item
        active={sel?.kind === "overrides"}
        icon={GitBranch}
        title={t("rules.overrides")}
        count={draft.overrides.length}
        onClick={() => pick({ kind: "overrides" })}
      />
    </section>
  );
}
