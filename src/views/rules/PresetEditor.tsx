import { Download, Plus, Trash2 } from "lucide-react";
import { Button, IconButton, Switch } from "../../components/ui";
import { useT } from "../../i18n";
import { editDraft, editPreset, newRule, useDraft } from "../../lib/draft";
import { ask } from "../../lib/toast";
import { exportPreset } from "../../lib/transfer";
import type { Preset, RuleError } from "../../lib/types";
import { Nothing } from "./Nothing";
import { RuleCard } from "./RuleCard";

export function PresetEditor({ preset, isDefault, errors }: { preset: Preset; isDefault: boolean; errors: RuleError[] }) {
  const t = useT();
  const { id, name, rules } = preset;
  const remove = async () => {
    const ok = await ask({
      title: t("rules.deletePresetTitle", { name: name || t("rules.untitled") }),
      body: t("rules.deletePresetBody"),
      confirm: t("common.delete"),
      danger: true,
    });
    if (!ok) return;
    editDraft((d) => {
      d.presets = d.presets.filter((p) => p.id !== id);
      if (d.default_preset === id) d.default_preset = null;
      d.overrides = d.overrides.filter((o) => o.preset !== id);
    });
    useDraft.setState({ sel: null });
  };

  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <input
          className="min-w-0 flex-1 rounded-md border border-transparent bg-transparent px-1.5 py-1 text-[17px] font-semibold tracking-tight outline-none hover:border-line focus:border-accent/60"
          value={name}
          placeholder={t("rules.untitled")}
          onChange={(e) => editPreset(id, (p) => void (p.name = e.target.value))}
        />
        <label className="flex items-center gap-2 text-[12.5px] text-muted">
          <Switch checked={isDefault} onChange={(on) => editDraft((d) => void (d.default_preset = on ? id : null))} />
          {t("rules.useByDefault")}
        </label>
        <Button variant="ghost" icon={Download} title={t("rules.exportHint")} onClick={() => void exportPreset(preset, t)}>
          {t("rules.export")}
        </Button>
        <IconButton icon={Trash2} label={t("rules.deletePreset")} tone="danger" onClick={remove} />
      </div>
      <p className="px-1.5 text-[12px] text-muted">{isDefault ? t("rules.defaultHint") : t("rules.notDefaultHint")}</p>
      {rules.length === 0 ? <Nothing>{t("rules.noRules")}</Nothing> : null}
      {rules.map((r, i) => (
        <RuleCard
          key={i}
          rule={r}
          index={i}
          count={rules.length}
          presetId={id}
          error={errors.find((e) => e.preset_id === id && e.rule_index === i)?.message}
        />
      ))}
      <Button icon={Plus} variant="subtle" onClick={() => editPreset(id, (p) => void p.rules.push(newRule()))}>
        {t("rules.addRule")}
      </Button>
    </div>
  );
}
