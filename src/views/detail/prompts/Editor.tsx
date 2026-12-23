import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { Alert, Button, Segmented } from "../../../components/ui";
import { useT } from "../../../i18n";
import { hasMod, keyOf } from "../../../lib/platform";
import { type Editing, change, stopEditing, useEditing } from "./actions";
import { type Unit, warningFor } from "./unit";

export function Editor({ u }: { u: Unit }) {
  const e = useEditing((s) => s.now);
  return e ? <Form u={u} e={e} /> : null;
}

function Form({ u, e }: { u: Unit; e: Editing }) {
  const t = useT();
  const [busy, setBusy] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [height] = useState(Math.min(460, Math.max(110, e.text.split("\n").length * 19 + 40)));

  useEffect(() => {
    area.current?.focus({ preventScroll: true });
    box.current?.scrollIntoView({ block: "nearest" });
  }, []);

  const dirty = e.removed || e.text !== e.start.text || e.whole !== e.start.whole;
  const update = (part: Partial<Editing>) => useEditing.setState({ now: { ...e, ...part } });
  const save = async () => {
    if (!dirty || busy) return;
    setBusy(true);
    const ok = await change(u, { do: "write", text: e.text, whole: e.whole }, t);
    setBusy(false);
    if (ok) useEditing.setState({ now: null });
  };
  const onKey = (ev: KeyboardEvent) => {
    const key = keyOf(ev);
    const saves = hasMod(ev) && (key === "Enter" || key === "s");
    if (!saves && key !== "Escape") return;
    ev.preventDefault();
    void (saves ? save() : stopEditing(t));
  };
  const warning = u.section == null ? warningFor(u.p.kind, t) : null;

  return (
    <div ref={box} className="scroll-m-3 space-y-2.5">
      {warning ? <Alert tone="warn">{warning}</Alert> : null}
      <textarea
        ref={area}
        className="field mono block resize-y leading-[1.6]"
        style={{ height }}
        spellCheck={false}
        value={e.text}
        onChange={(ev) => update({ text: ev.target.value })}
        onKeyDown={onKey}
      />
      <div className="flex items-center gap-3">
        <Segmented
          size="xs"
          value={e.whole ? "whole" : "changes"}
          onChange={(v) => update({ whole: v === "whole" })}
          options={[
            { value: "changes", label: t("prompts.keep.changes"), title: t("prompts.keep.changesHint") },
            { value: "whole", label: t("prompts.keep.whole"), title: t("prompts.keep.wholeHint") },
          ]}
        />
        <div className="flex-1" />
        <Button variant="ghost" onClick={() => void stopEditing(t)}>
          {t("common.cancel")}
        </Button>
        <Button variant="primary" loading={busy} disabled={!dirty} onClick={() => void save()}>
          {t("common.save")}
        </Button>
      </div>
      <p className="text-[11.5px] text-faint">
        {t(e.whole ? "prompts.keep.wholeHint" : "prompts.keep.changesHint")} {t("prompts.effect")}
      </p>
    </div>
  );
}
