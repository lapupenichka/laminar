import clsx from "clsx";
import type { ReactNode } from "react";
import { useT } from "../i18n";
import { useWindowFlag, windowAction } from "../lib/window";

function Control({ label, onClick, danger, children }: { label: string; onClick: () => void; danger?: boolean; children: ReactNode }) {
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-label={label}
      title={label}
      onClick={onClick}
      className={clsx(
        "flex h-full w-[46px] items-center justify-center text-muted transition-colors",
        danger ? "hover:bg-[#c42b1c] hover:text-white" : "hover:bg-panel-3 hover:text-fg",
      )}
    >
      <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden>
        {children}
      </svg>
    </button>
  );
}

export function WindowControls() {
  const t = useT();
  const maximized = useWindowFlag(true, "isMaximized");
  return (
    <div className="flex h-full shrink-0">
      <Control label={t("window.minimize")} onClick={() => windowAction("minimize")}>
        <path d="M0 5.5h10" />
      </Control>
      <Control label={maximized ? t("window.restore") : t("window.maximize")} onClick={() => windowAction("toggleMaximize")}>
        {maximized ? (
          <>
            <rect x="0.5" y="2.5" width="7" height="7" rx="1" />
            <path d="M2.5 2.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" />
          </>
        ) : (
          <rect x="0.5" y="0.5" width="9" height="9" rx="1" />
        )}
      </Control>
      <Control label={t("window.close")} onClick={() => windowAction("close")} danger>
        <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" />
      </Control>
    </div>
  );
}
