import clsx from "clsx";
import { Sparkles, WandSparkles } from "lucide-react";
import logo from "../assets/logo.png";
import { useT } from "../i18n";
import { inTauri } from "../lib/api";
import { isMac, isWindows } from "../lib/platform";
import { setFlags, setView, useApp } from "../lib/store";
import { copyWithToast } from "../lib/toast";
import { useWindowFlag } from "../lib/window";
import { clientBaseUrl } from "./ConnectSnippets";
import { RecordDot } from "./icons";
import { SwitchTrack } from "./ui";
import { WindowControls } from "./WindowControls";

const ownBar = isMac || isWindows || !inTauri;

function FlagToggle({
  on,
  icon: Icon,
  label,
  hint,
  tone,
  iconTone,
  onClick,
}: {
  on: boolean;
  icon: typeof Sparkles;
  label: string;
  hint: string;
  tone: "accent" | "violet";
  iconTone?: "danger";
  onClick: () => void;
}) {
  const color = { danger: "text-danger", accent: "text-accent", violet: "text-violet" }[iconTone ?? tone];
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      title={hint}
      onClick={onClick}
      className={clsx(
        "flex h-7 items-center gap-2 rounded-md px-2 text-[12px] font-medium transition-colors hover:bg-panel-3",
        on ? "text-fg" : "text-muted",
      )}
    >
      <Icon size={14} className={clsx("shrink-0", on ? color : "text-faint")} />
      {label}
      <SwitchTrack checked={on} size="sm" tone={tone} />
    </button>
  );
}

export function TitleBar() {
  const t = useT();
  const flags = useApp((s) => s.flags);
  const status = useApp((s) => s.status);
  const fullscreen = useWindowFlag(isMac, "isFullscreen");

  const failed = status.state === "failed";
  const url = clientBaseUrl(status.listen);
  const pill = {
    running: { dot: "bg-ok", text: url, hint: t("title.copyUrl") },
    starting: { dot: "bg-warn animate-pulse-dot", text: t("title.proxyStarting"), hint: undefined },
    failed: { dot: "bg-danger", text: t("title.proxyFailed"), hint: status.error ?? undefined },
  }[status.state];

  const drag = ownBar ? { "data-tauri-drag-region": "deep" } : {};

  return (
    <header
      {...drag}
      className={clsx(
        "flex h-10 shrink-0 items-center gap-3 border-b border-line bg-panel",
        ownBar && "drag-region",
        isMac && !fullscreen ? "pl-[84px]" : "pl-3",
      )}
    >
      {ownBar ? (
        <div className="flex items-center gap-2">
          <img src={logo} alt="" className="size-[18px] rounded-[5px]" draggable={false} />
          <span className="text-[13px] font-semibold tracking-tight">laminar</span>
        </div>
      ) : null}

      <button
        type="button"
        title={pill.hint}
        disabled={status.state === "starting"}
        onClick={() => (failed ? setView("settings") : void copyWithToast(url, t("toast.copiedUrl", { url })))}
        className={clsx(
          "inline-flex h-6 max-w-[320px] min-w-0 items-center gap-2 rounded-full border px-2.5 transition-colors",
          failed
            ? "border-danger/40 bg-danger-soft text-danger hover:bg-danger/20"
            : "border-line-strong/70 text-muted hover:border-line-strong hover:text-fg",
        )}
      >
        <span className={clsx("size-1.5 shrink-0 rounded-full", pill.dot)} />
        <span className={clsx("truncate text-[11.5px] leading-none", status.state === "running" && "mono")}>{pill.text}</span>
      </button>

      <div className="flex-1" />

      <div className="flex shrink-0 items-center gap-1">
        <FlagToggle
          on={flags.capture}
          icon={RecordDot}
          tone="accent"
          iconTone="danger"
          label={t("title.capture")}
          hint={t("title.captureHint")}
          onClick={() => void setFlags({ capture: !flags.capture })}
        />
        <FlagToggle
          on={flags.rewrite}
          icon={WandSparkles}
          tone="accent"
          label={t("title.rewrite")}
          hint={t("title.rewriteHint")}
          onClick={() => void setFlags({ rewrite: !flags.rewrite })}
        />
        <FlagToggle
          on={flags.ultracode}
          icon={Sparkles}
          tone="violet"
          label="Ultracode"
          hint={t("title.ultracodeHint")}
          onClick={() => void setFlags({ ultracode: !flags.ultracode })}
        />
      </div>

      {isWindows && inTauri ? <WindowControls /> : <div className="w-1" />}
    </header>
  );
}
