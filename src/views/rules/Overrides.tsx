import clsx from "clsx";
import { Plus, Trash2, Users } from "lucide-react";
import { useMemo } from "react";
import { Menu } from "../../components/Popover";
import { Button, IconButton, Select, Switch } from "../../components/ui";
import { useT } from "../../i18n";
import { type Draft, editDraft } from "../../lib/draft";
import { basename } from "../../lib/format";
import { useApp } from "../../lib/store";
import type { Override } from "../../lib/types";
import { Nothing } from "./Nothing";

function SessionMenu({ onPick }: { onPick: (id: string) => void }) {
  const t = useT();
  const records = useApp((s) => s.records);
  const order = useApp((s) => s.order);
  const items = useMemo(() => {
    const labels = new Map<string, string>();
    for (let i = order.length - 1; i >= 0 && labels.size < 12; i--) {
      const { session_id: id, cwd } = records.get(order[i])!;
      if (id && !labels.has(id)) labels.set(id, cwd ? `${basename(cwd)} · ${id.slice(0, 8)}` : id);
    }
    return [...labels];
  }, [records, order]);
  return (
    <Menu
      minWidth={320}
      items={
        items.length
          ? items.map(([id, label]) => ({ label, onSelect: () => onPick(id) }))
          : [{ label: t("rules.noSessions"), disabled: true, onSelect: () => {} }]
      }
      trigger={(p) => <IconButton icon={Users} label={t("rules.pickSession")} {...p} />}
    />
  );
}

export function Overrides({ draft }: { draft: Draft }) {
  const t = useT();
  const presets = [
    { value: 0, label: t("rules.noPreset") },
    ...draft.presets.map((p) => ({ value: p.id, label: p.name || t("rules.untitled") })),
  ];
  const update = (i: number, change: (o: Override) => void) => editDraft((d) => change(d.overrides[i]));
  const add = () =>
    editDraft((d) => {
      d.overrides.push({ enabled: true, match_kind: "Session", value: "", preset: d.default_preset ?? d.presets[0]?.id ?? 0 });
    });

  return (
    <div className="space-y-3">
      <div className="px-1.5">
        <h2 className="text-[17px] font-semibold tracking-tight">{t("rules.overrides")}</h2>
        <p className="mt-1 text-[12px] text-muted">{t("rules.overridesBody")}</p>
      </div>
      {draft.overrides.length === 0 ? <Nothing>{t("rules.noOverrides")}</Nothing> : null}
      {draft.overrides.map((o, i) => (
        <div key={i} className={clsx("card flex items-center gap-2 p-3", !o.enabled && "opacity-60")}>
          <Switch size="sm" label={t("rules.enabled")} checked={o.enabled} onChange={(on) => update(i, (x) => void (x.enabled = on))} />
          <Select
            className="w-[170px]"
            value={o.match_kind}
            onChange={(v) => update(i, (x) => void (x.match_kind = v))}
            options={[
              { value: "Session", label: t("rules.matchSession") },
              { value: "Contains", label: t("rules.matchContains") },
            ]}
          />
          <input
            className="field mono min-w-0 flex-1"
            placeholder={o.match_kind === "Session" ? t("rules.sessionPlaceholder") : t("rules.containsPlaceholder")}
            value={o.value}
            spellCheck={false}
            onChange={(e) => update(i, (x) => void (x.value = e.target.value))}
          />
          {o.match_kind === "Session" ? <SessionMenu onPick={(id) => update(i, (x) => void (x.value = id))} /> : null}
          <span className="text-faint">→</span>
          <Select className="w-[180px]" value={o.preset} onChange={(v) => update(i, (x) => void (x.preset = v))} options={presets} />
          <IconButton
            icon={Trash2}
            label={t("common.delete")}
            tone="danger"
            onClick={() => editDraft((d) => void d.overrides.splice(i, 1))}
          />
        </div>
      ))}
      <Button icon={Plus} variant="subtle" onClick={add}>
        {t("rules.addOverride")}
      </Button>
    </div>
  );
}
