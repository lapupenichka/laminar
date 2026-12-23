import { WrapText } from "lucide-react";
import { type ReactNode, useState } from "react";
import { CodeView } from "../../components/CodeView";
import { CopyButton, Empty, IconButton, Kbd, Segmented, Spinner } from "../../components/ui";
import { useT } from "../../i18n";
import { fmtBytes } from "../../lib/format";
import { shortcut } from "../../lib/platform";
import { isLive } from "../../lib/records";
import { useStored } from "../../lib/stored";
import type { Detail } from "../../lib/types";
import { Toolbar, type Version, VersionPicker } from "./Toolbar";

function Body({ text, json, bytes, children }: { text: string; json: boolean; bytes: number; children: ReactNode }) {
  const t = useT();
  const [wrap, setWrap] = useStored<boolean>("laminar.wrap", false);
  return (
    <>
      <Toolbar>
        {children}
        <div className="flex-1" />
        <span className="tnum shrink-0 text-[11.5px] text-faint">{fmtBytes(bytes)}</span>
        <span className="shrink-0 text-[11.5px] text-faint">
          <Kbd>{shortcut("F")}</Kbd> {t("body.search")}
        </span>
        <IconButton icon={WrapText} label={t("body.wrap")} active={wrap} onClick={() => setWrap(!wrap)} />
        <CopyButton text={text} />
      </Toolbar>
      <CodeView value={text} json={json} wrap={wrap} />
    </>
  );
}

export function RequestTab({ d }: { d: Detail }) {
  const t = useT();
  const [version, setVersion] = useState<Version>("original");
  const { summary: s, forwarded } = d;
  if (forwarded == null) {
    return (
      <Body text={d.request} json={d.request_is_json} bytes={s.req_bytes}>
        {null}
      </Body>
    );
  }
  const original = version === "original";
  return (
    <Body text={original ? d.request : forwarded} json={d.request_is_json} bytes={original ? s.req_bytes : s.fwd_bytes}>
      <VersionPicker value={version} onChange={setVersion} />
      <span className="truncate text-[12px] text-muted @max-[560px]:hidden">{t(original ? "body.originalHint" : "body.forwardedHint")}</span>
    </Body>
  );
}

export function ResponseTab({ d }: { d: Detail }) {
  const t = useT();
  const [show, setShow] = useState<"message" | "stream">("message");
  const { summary: s, response, response_raw: stream } = d;
  if (response == null) {
    if (!isLive(s)) return <Empty title={t("body.noResponse")} />;
    return (
      <Empty
        title={
          <span className="flex items-center gap-2">
            <Spinner /> {t("body.waiting")}
          </span>
        }
      />
    );
  }
  const raw = show === "stream" ? stream : null;
  return (
    <Body text={raw ?? response} json={raw == null && d.response_is_json} bytes={s.resp_bytes}>
      {stream != null ? (
        <Segmented
          value={show}
          onChange={setShow}
          options={[
            { value: "message", label: t("body.message") },
            { value: "stream", label: t("body.rawStream", { n: d.response_events }) },
          ]}
        />
      ) : null}
    </Body>
  );
}
