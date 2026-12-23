import { Save, Undo2, WandSparkles } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { useT } from "../../i18n";
import { type Selection, fromConfig, saveDraft, useDraft, useRulesDirty } from "../../lib/draft";
import { hasMod, keyOf } from "../../lib/platform";
import { setFlags, useApp } from "../../lib/store";
import { Overrides } from "./Overrides";
import { PresetEditor } from "./PresetEditor";
import { PresetList } from "./PresetList";
import { Tester } from "./Tester";
import { UltracodeCard } from "./UltracodeCard";

function RewriteOff() {
  const t = useT();
  return (
    <div className="card flex items-center gap-3 px-3 py-2.5">
      <WandSparkles size={16} className="shrink-0 text-faint" />
      <div className="min-w-0 flex-1 text-[12.5px] text-muted">{t("rules.rewriteOff")}</div>
      <Button onClick={() => void setFlags({ rewrite: true })}>{t("rules.turnOn")}</Button>
    </div>
  );
}

function SaveBar() {
  const t = useT();
  const [saving, setSaving] = useState(false);
  const save = async () => {
    setSaving(true);
    await saveDraft(t);
    setSaving(false);
  };
  return (
    <div className="animate-pop absolute inset-x-0 bottom-4 flex justify-center">
      <div className="flex items-center gap-3 rounded-xl border border-line-strong bg-panel py-2 pr-2 pl-4 shadow-pop">
        <span className="size-2 rounded-full bg-warn" />
        <span className="font-medium">{t("rules.unsaved")}</span>
        <Button variant="ghost" icon={Undo2} onClick={() => useDraft.setState({ draft: null })}>
          {t("rules.discard")}
        </Button>
        <Button variant="primary" icon={Save} loading={saving} onClick={save}>
          {t("rules.save")}
        </Button>
      </div>
    </div>
  );
}

export function RulesView() {
  const t = useT();
  const config = useApp((s) => s.config);
  const errors = useApp((s) => s.ruleErrors);
  const rewriteOn = useApp((s) => s.flags.rewrite);
  const { draft: edited, sel: wanted } = useDraft();
  const draft = edited ?? fromConfig(config);
  const dirty = useRulesDirty();

  const id = wanted?.kind === "preset" ? wanted.id : null;
  const preset = wanted?.kind === "overrides" ? undefined : (draft.presets.find((p) => p.id === id) ?? draft.presets[0]);
  const sel: Selection = preset ? { kind: "preset", id: preset.id } : { kind: "overrides" };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!hasMod(e) || keyOf(e) !== "s") return;
      e.preventDefault();
      void saveDraft(t);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [t]);

  return (
    <div className="flex min-h-0 flex-1">
      <aside className="w-[280px] shrink-0 space-y-3 overflow-y-auto border-r border-line bg-panel/60 p-3">
        <UltracodeCard />
        <PresetList draft={draft} sel={sel} errors={dirty ? [] : errors} />
      </aside>
      <div className="relative flex min-w-0 flex-1 flex-col">
        <div className="min-h-0 flex-1 overflow-y-auto">
          <div className="mx-auto max-w-[920px] space-y-4 p-4 pb-20">
            {rewriteOn ? null : <RewriteOff />}
            {preset ? (
              <PresetEditor preset={preset} isDefault={draft.default_preset === preset.id} errors={dirty ? [] : errors} />
            ) : (
              <Overrides draft={draft} />
            )}
            <Tester presetId={preset?.id ?? null} dirty={dirty} />
          </div>
        </div>
        {dirty ? <SaveBar /> : null}
      </div>
    </div>
  );
}
