import clsx from "clsx";
import { Sparkles } from "lucide-react";
import { useState } from "react";
import { Switch } from "../../components/ui";
import { useT } from "../../i18n";
import { setFlags, useApp } from "../../lib/store";

export function UltracodeCard() {
  const t = useT();
  const on = useApp((s) => s.flags.ultracode);
  const text = useApp((s) => s.ultracodeText);
  const [open, setOpen] = useState(false);
  return (
    <section className={clsx("card p-3", on && "border-violet/40")}>
      <div className="flex items-center gap-2">
        <Sparkles size={16} className="text-violet" />
        <span className="font-semibold">Ultracode</span>
        <div className="flex-1" />
        <Switch tone="violet" label="Ultracode" checked={on} onChange={(ultracode) => void setFlags({ ultracode })} />
      </div>
      <p className="mt-2 text-[12px] text-muted">{t("rules.ultracodeBody")}</p>
      <button type="button" onClick={() => setOpen(!open)} className="mt-2 text-[12px] font-medium text-violet hover:underline">
        {open ? t("rules.hideText") : t("rules.showText")}
      </button>
      {open ? (
        <div className="selectable mt-2 rounded-lg border border-violet/20 bg-violet-soft/50 px-3 py-2 text-[12px] leading-relaxed whitespace-pre-wrap">
          {text}
        </div>
      ) : null}
    </section>
  );
}
