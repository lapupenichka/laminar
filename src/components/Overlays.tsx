import clsx from "clsx";
import { AlertTriangle, CheckCircle2, Info, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { useT } from "../i18n";
import { useRulesDirty } from "../lib/draft";
import { useApp } from "../lib/store";
import { type ConfirmRequest, answer, dismissToast, useConfirm, useToasts } from "../lib/toast";
import { Button } from "./ui";

const KINDS = {
  info: { icon: Info, color: "text-accent" },
  success: { icon: CheckCircle2, color: "text-ok" },
  error: { icon: AlertTriangle, color: "text-danger" },
};

export function Toasts() {
  const t = useT();
  const toasts = useToasts((s) => s.toasts);
  const onRules = useApp((s) => s.view === "rules");
  const aboveSaveBar = useRulesDirty() && onRules;
  return (
    <div className={clsx("pointer-events-none fixed right-4 z-[60] flex w-[360px] flex-col items-end gap-2", aboveSaveBar ? "bottom-24" : "bottom-9")}>
      {toasts.map(({ id, kind, text }) => {
        const { icon: Icon, color } = KINDS[kind];
        return (
          <div
            key={id}
            role="status"
            className="animate-toast pointer-events-auto flex max-w-full items-start gap-2.5 rounded-lg border border-line-strong bg-panel px-3 py-2.5 shadow-pop"
          >
            <Icon size={15} className={clsx("mt-px shrink-0", color)} />
            <div className="selectable min-w-0 flex-1 text-[12.5px] break-words">{text}</div>
            <button
              type="button"
              aria-label={t("common.dismiss")}
              onClick={() => dismissToast(id)}
              className="-m-0.5 shrink-0 rounded p-0.5 text-faint hover:text-fg"
            >
              <X size={13} />
            </button>
          </div>
        );
      })}
    </div>
  );
}

export function ConfirmHost() {
  const req = useConfirm((s) => s.req);
  return req ? <Confirm {...req} /> : null;
}

function Confirm({ title, body, confirm, danger }: ConfirmRequest) {
  const t = useT();
  const dialog = useRef<HTMLDialogElement>(null);
  const ok = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (!dialog.current!.open) dialog.current!.showModal();
    ok.current!.focus();
  }, []);
  return (
    <dialog
      ref={dialog}
      role="alertdialog"
      className="animate-pop m-auto w-full max-w-[400px] rounded-xl border border-line-strong bg-panel text-fg shadow-pop backdrop:bg-black/45"
      onClose={() => answer(false)}
      onMouseDown={(e) => e.target === e.currentTarget && answer(false)}
    >
      <div className="p-5">
        <div className="text-[14px] font-semibold">{title}</div>
        {body ? <div className="mt-1.5 break-words text-muted">{body}</div> : null}
        <div className="mt-5 flex justify-end gap-2">
          <Button variant="ghost" size="md" onClick={() => answer(false)}>
            {t("common.cancel")}
          </Button>
          <Button ref={ok} variant={danger ? "danger" : "primary"} size="md" onClick={() => answer(true)}>
            {confirm}
          </Button>
        </div>
      </div>
    </dialog>
  );
}
