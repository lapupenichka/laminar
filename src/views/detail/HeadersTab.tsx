import clsx from "clsx";
import { CopyButton } from "../../components/ui";
import { useT } from "../../i18n";
import type { Detail } from "../../lib/types";

function HeaderTable({ title, rows }: { title: string; rows: [string, string][] }) {
  const t = useT();
  return (
    <section className="card overflow-hidden">
      <div className="flex h-10 items-center gap-2 border-b border-line px-4">
        <h3 className="text-[12.5px] font-semibold">{title}</h3>
        <span className="tnum text-[11.5px] text-faint">{rows.length}</span>
        <div className="flex-1" />
        {rows.length ? <CopyButton text={() => rows.map(([k, v]) => `${k}: ${v}`).join("\n")} /> : null}
      </div>
      {rows.length ? (
        <div className="selectable grid grid-cols-[minmax(160px,auto)_1fr] gap-x-5 px-4 py-2.5">
          {rows.map(([k, v], i) => (
            <div key={i} className="contents">
              <span className="mono py-[3px] text-[11.5px] text-muted">{k}</span>
              <span className={clsx("mono py-[3px] text-[11.5px] break-all", v.startsWith("<redacted") && "text-faint italic")}>{v}</span>
            </div>
          ))}
        </div>
      ) : (
        <div className="px-4 py-3 text-muted">{t("headers.none")}</div>
      )}
    </section>
  );
}

export function HeadersTab({ d }: { d: Detail }) {
  const t = useT();
  return (
    <div className="min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[980px] space-y-4 p-5">
        <p className="text-[12px] text-muted">{t("headers.redactedNote")}</p>
        <HeaderTable title={t("headers.request")} rows={d.request_headers} />
        <HeaderTable title={t("headers.response")} rows={d.response_headers} />
      </div>
    </div>
  );
}
