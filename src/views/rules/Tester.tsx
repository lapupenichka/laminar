import { FlaskConical, Save } from "lucide-react";
import { useState } from "react";
import { DiffView } from "../../components/DiffView";
import { RecordPicker } from "../../components/RecordPicker";
import { RuleBadges } from "../../components/RuleBadges";
import { Alert, Button, Empty, Spinner, Switch } from "../../components/ui";
import { useT } from "../../i18n";
import { api } from "../../lib/api";
import { saveDraft } from "../../lib/draft";
import { useApp } from "../../lib/store";
import type { DryRun, Summary } from "../../lib/types";
import { useLoaded } from "../../lib/useLoaded";

const hasPrompt = (r: Summary) => r.kind !== "other";

function Result({ run, loading }: { run: DryRun; loading: boolean }) {
  const t = useT();
  return (
    <>
      <div className="flex flex-wrap items-center gap-1.5 px-4 py-2.5 text-[12px]">
        {run.preset ? (
          <span className="mr-1 text-muted">
            {t("rules.testUsing")} <span className="font-medium text-fg">{run.preset}</span>
          </span>
        ) : (
          <span className="mr-1 text-muted">{t("rules.testNoPreset")}</span>
        )}
        <RuleBadges rules={run.applied} />
        {run.applied.length === 0 && run.preset ? <span className="text-faint">{t("rules.testNothing")}</span> : null}
        {loading ? <Spinner size={12} className="ml-1" /> : null}
      </div>
      {run.warnings.length ? (
        <div className="space-y-2 px-4 pb-3 text-[12px]">
          {run.warnings.map((w, i) => (
            <Alert key={i} tone="warn">
              {w}
            </Alert>
          ))}
        </div>
      ) : null}
      <div className="h-[420px] border-t border-line">
        {run.changed ? (
          <DiffView result={run.diff} className="h-full" />
        ) : (
          <Empty title={t("rules.testUnchanged")} body={t("rules.testUnchangedBody")} />
        )}
      </div>
    </>
  );
}

export function Tester({ presetId, dirty }: { presetId: number | null; dirty: boolean }) {
  const t = useT();
  const id = useApp(({ testId, records, order }) =>
    testId != null && records.has(testId) ? testId : order.findLast((x) => hasPrompt(records.get(x)!)),
  );
  const config = useApp((s) => s.config);
  const flag = useApp((s) => s.flags.ultracode);
  const [ultracode, setUltracode] = useState(flag);
  const { value, error, loading } = useLoaded(
    () => (id == null || dirty ? null : api.dryRun(id, presetId, ultracode, { context: 3, expand_strings: true })),
    [id, presetId, ultracode, dirty, config],
  );

  let body;
  if (id == null) body = <div className="px-4 py-8 text-center text-muted">{t("rules.testNoRecords")}</div>;
  else if (dirty)
    body = (
      <div className="flex items-center justify-center gap-3 px-4 py-8 text-muted">
        {t("rules.testSaveFirst")}
        <Button variant="primary" icon={Save} onClick={() => void saveDraft(t)}>
          {t("rules.saveAndTest")}
        </Button>
      </div>
    );
  else if (error) body = <div className="px-4 py-6 text-danger">{error}</div>;
  else if (value) body = <Result run={value} loading={loading} />;
  else
    body = (
      <div className="flex justify-center py-8">
        <Spinner />
      </div>
    );

  return (
    <section className="card overflow-hidden">
      <div className="flex items-center gap-2.5 border-b border-line px-4 py-3">
        <FlaskConical size={15} className="text-accent" />
        <h3 className="font-semibold">{t("rules.testTitle")}</h3>
        <span className="text-[12px] text-muted">{presetId == null ? t("rules.testAuto") : t("rules.testPreset")}</span>
        <div className="flex-1" />
        <label className="flex items-center gap-2 text-[12px] text-muted">
          <Switch size="sm" tone="violet" checked={ultracode} onChange={setUltracode} />
          Ultracode
        </label>
      </div>
      <div className="flex border-b border-line px-4 py-2.5">
        <RecordPicker
          value={id ?? null}
          onChange={(testId) => useApp.setState({ testId })}
          filter={hasPrompt}
          placeholder={t("rules.testPick")}
        />
      </div>
      {body}
    </section>
  );
}
