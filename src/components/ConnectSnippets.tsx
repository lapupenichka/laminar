import { useState } from "react";
import { useT } from "../i18n";
import { useApp } from "../lib/store";
import { CopyButton, Segmented } from "./ui";

export function clientBaseUrl(listen: string): string {
  let addr = listen;
  if (addr.startsWith("0.0.0.0:")) addr = `127.0.0.1:${addr.slice(8)}`;
  else if (addr.startsWith("[::]:")) addr = `[::1]:${addr.slice(5)}`;
  return `http://${addr}`;
}

type Tab = "posix" | "powershell" | "cmd" | "settings";

function snippet(tab: Tab, url: string): string {
  switch (tab) {
    case "posix":
      return `export ANTHROPIC_BASE_URL=${url}\nclaude`;
    case "powershell":
      return `$env:ANTHROPIC_BASE_URL = "${url}"\nclaude`;
    case "cmd":
      return `set ANTHROPIC_BASE_URL=${url}\nclaude`;
    case "settings":
      return `{\n  "env": {\n    "ANTHROPIC_BASE_URL": "${url}"\n  }\n}`;
  }
}

export function ConnectSnippets() {
  const t = useT();
  const platform = useApp((s) => s.platform);
  const listen = useApp((s) => s.status.listen || s.config.proxy.listen);
  const [tab, setTab] = useState<Tab>(platform === "windows" ? "powershell" : "posix");
  const code = snippet(tab, clientBaseUrl(listen));

  return (
    <div className="flex flex-col gap-2">
      <Segmented<Tab>
        value={tab}
        onChange={setTab}
        className="self-start"
        options={[
          { value: "posix", label: "macOS / Linux" },
          { value: "powershell", label: "PowerShell" },
          { value: "cmd", label: "cmd" },
          { value: "settings", label: "settings.json" },
        ]}
      />
      <div className="relative rounded-lg border border-line bg-sunken">
        <pre className="mono selectable overflow-x-auto px-3.5 py-3 pr-11 text-[12.5px] leading-relaxed">{code}</pre>
        <div className="absolute top-1.5 right-1.5">
          <CopyButton text={code} />
        </div>
      </div>
      <div className="text-[12px] text-muted">{tab === "settings" ? t("connect.settingsHint") : t("connect.shellHint")}</div>
    </div>
  );
}
