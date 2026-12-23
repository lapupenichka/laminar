import { useState } from "react";
import { ContextPicker, DiffView } from "../../components/DiffView";
import { RuleBadges } from "../../components/RuleBadges";
import { Empty, Spinner } from "../../components/ui";
import { useT } from "../../i18n";
import { api } from "../../lib/api";
import type { DiffOptions, Summary } from "../../lib/types";
import { useLoaded } from "../../lib/useLoaded";
import { Toolbar } from "./Toolbar";

export function ChangesTab({ s }: { s: Summary }) {
  const t = useT();
  const [context, setContext] = useState<DiffOptions["context"]>(3);
  const { value, error } = useLoaded(
    () => api.compare([s.id, "request"], [s.id, "forwarded"], { context, expand_strings: true }),
    [s.id, s.rev, context],
  );
  return (
    <>
      <Toolbar>
        <span className="text-[12px] text-muted">{t("changes.preset")}</span>
        <span className="max-w-[30%] shrink-0 truncate font-medium" title={s.preset ?? undefined}>
          {s.preset ?? "–"}
        </span>
        <div className="max-h-[92px] min-w-0 flex-1 overflow-y-auto py-1">
          <RuleBadges rules={s.applied_rules} />
        </div>
        <ContextPicker value={context} onChange={setContext} />
      </Toolbar>
      {error ? (
        <Empty title={t("detail.loadFailed")} body={error} />
      ) : value ? (
        <DiffView result={value.diff} className="min-h-0 flex-1" />
      ) : (
        <Empty title={<Spinner />} />
      )}
    </>
  );
}
