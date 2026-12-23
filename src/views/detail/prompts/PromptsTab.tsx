import { Info, ScrollText, SearchX, WandSparkles } from "lucide-react";
import { useDeferredValue, useEffect, useState } from "react";
import { Alert, Button, CopyButton, Empty, SearchField, Segmented } from "../../../components/ui";
import { useT } from "../../../i18n";
import { api } from "../../../lib/api";
import { useDraft } from "../../../lib/draft";
import { placePath, samePlace } from "../../../lib/prompts";
import { setFlags, setView, useApp } from "../../../lib/store";
import type { Place } from "../../../lib/types";
import { useLoaded } from "../../../lib/useLoaded";
import { Toolbar } from "../Toolbar";
import { unfold } from "./folds";
import { PromptCard, promptAnchor } from "./PromptCard";

const GROUPS: Place["at"][] = ["system", "message", "reminder"];

function PresetLink({ id, name }: { id: number | null; name: string }) {
  const t = useT();
  const open = () => {
    if (id != null) useDraft.setState({ sel: { kind: "preset", id } });
    setView("rules");
  };
  return (
    <button
      type="button"
      title={t("prompts.openPreset")}
      onClick={open}
      className="flex min-w-0 items-center gap-1.5 rounded-md px-1.5 py-1 text-[12px] text-muted hover:bg-panel-2 hover:text-fg"
    >
      <WandSparkles size={14} className="shrink-0 text-accent" />
      <span className="truncate">{name || t("rules.untitled")}</span>
    </button>
  );
}

export function PromptsTab({ id }: { id: number }) {
  const t = useT();
  const config = useApp((s) => s.config);
  const rewriteOn = useApp((s) => s.flags.rewrite);
  const focus = useApp((s) => s.promptFocus);
  const { value: view, error } = useLoaded(() => api.prompts(id), [id, config]);
  const [focused, setFocused] = useState<Place | null>(null);
  const [query, setQuery] = useState("");
  const q = useDeferredValue(query.trim().toLowerCase());
  const [filter, setFilter] = useState<"all" | "changed">("all");

  useEffect(() => {
    if (!view || !focus) return;
    useApp.setState({ promptFocus: null });
    const p = view.prompts.find((p) => samePlace(p.place, focus));
    if (!p) return;
    unfold(focus, null);
    setFocused(focus);
    requestAnimationFrame(() => document.getElementById(promptAnchor(p))?.scrollIntoView({ block: "start" }));
  }, [view, focus]);

  if (error) return <Empty title={t("detail.loadFailed")} body={error} />;
  if (!view) return null;
  const { prompts } = view;
  if (!prompts.length) return <Empty icon={ScrollText} title={t("prompts.none")} />;

  const rules = config.presets.find((p) => p.id === view.preset_id)?.rules ?? [];
  const changed = prompts.filter((p) => p.state !== "same").length;
  const onlyChanged = filter === "changed" && changed > 0;
  const shown = prompts.filter(
    (p) => (!onlyChanged || p.state !== "same") && `${p.text}\n${p.next ?? ""}`.toLowerCase().includes(q),
  );
  const all = () =>
    prompts
      .filter((p) => p.state !== "removed")
      .map((p) => `### ${placePath(p.place)}\n\n${(p.next ?? p.text).trim()}`)
      .join("\n\n");

  return (
    <>
      <Toolbar>
        <SearchField size="sm" className="w-[210px] min-w-[120px]" placeholder={t("prompts.search")} value={query} onChange={setQuery} />
        {changed ? (
          <Segmented
            size="xs"
            value={filter}
            onChange={setFilter}
            options={[
              { value: "all", label: t("prompts.all") },
              { value: "changed", label: t("prompts.changedOnly", { n: changed }) },
            ]}
          />
        ) : null}
        <div className="flex-1" />
        {view.preset != null ? <PresetLink id={view.preset_id} name={view.preset} /> : null}
        <CopyButton text={all} label={t("prompts.copyAll")} />
      </Toolbar>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[980px] space-y-5 p-4">
          {!rewriteOn && changed ? (
            <Alert tone="warn" action={<Button onClick={() => void setFlags({ rewrite: true })}>{t("rules.turnOn")}</Button>}>
              {t("prompts.rewriteOff")}
            </Alert>
          ) : view.stale ? (
            <Alert tone="info" icon={Info}>
              {t("prompts.stale")}
            </Alert>
          ) : null}
          {shown.length === 0 ? <Empty icon={SearchX} title={t("prompts.noMatch")} /> : null}
          {GROUPS.map((at) => {
            const group = shown.filter((p) => p.place.at === at);
            if (!group.length) return null;
            const main = group.find((p) => p.kind === "instructions" || p.kind === "message");
            return (
              <section key={at}>
                <div className="mb-2 flex items-baseline gap-2 px-0.5">
                  <h3 className="shrink-0 text-[13px] font-semibold">{t(`prompts.group.${at}`)}</h3>
                  <span className="tnum shrink-0 text-[12px] text-faint">{group.length}</span>
                  <span className="truncate text-[12px] text-faint">{t(`prompts.group.${at}Hint`)}</span>
                </div>
                <div className="space-y-2">
                  {group.map((p) => (
                    <PromptCard
                      key={placePath(p.place)}
                      id={id}
                      n={prompts.indexOf(p)}
                      p={p}
                      rules={rules}
                      q={q}
                      onlyChanged={onlyChanged}
                      first={p === main}
                      focused={focused != null && samePlace(p.place, focused)}
                    />
                  ))}
                </div>
              </section>
            );
          })}
        </div>
      </div>
    </>
  );
}
