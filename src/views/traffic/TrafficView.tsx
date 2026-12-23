import { PanelLeftOpen } from "lucide-react";
import { type PointerEvent as ReactPointerEvent, useEffect, useState, useSyncExternalStore } from "react";
import { Onboarding } from "../../components/Onboarding";
import { Empty, IconButton } from "../../components/ui";
import { useT } from "../../i18n";
import { useApp } from "../../lib/store";
import { useStored } from "../../lib/stored";
import { RequestDetail } from "../detail/RequestDetail";
import { RequestList } from "./RequestList";
import { Sessions } from "./Sessions";

const narrowWindow = window.matchMedia("(max-width: 1239px)");

function useNarrow(): boolean {
  return useSyncExternalStore(
    (changed) => {
      narrowWindow.addEventListener("change", changed);
      return () => narrowWindow.removeEventListener("change", changed);
    },
    () => narrowWindow.matches,
  );
}

const LIST = { initial: 380, min: 320, max: 760 };

function Resizer({ onChange }: { onChange: (width: number) => void }) {
  const onDown = (e: ReactPointerEvent) => {
    e.preventDefault();
    const from = e.currentTarget.previousElementSibling!.getBoundingClientRect().width - e.clientX;
    const move = (ev: PointerEvent) => onChange(Math.round(Math.max(LIST.min, Math.min(LIST.max, from + ev.clientX))));
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      document.body.style.cursor = "";
    };
    document.body.style.cursor = "col-resize";
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  };
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      onPointerDown={onDown}
      className="group relative z-10 -mx-[3px] w-[6px] shrink-0 cursor-col-resize"
    >
      <div className="absolute inset-y-0 left-[2px] w-[2px] transition-colors group-hover:bg-accent/50" />
    </div>
  );
}

export function TrafficView() {
  const t = useT();
  const count = useApp((s) => s.order.length);
  const selectedId = useApp((s) => s.selectedId);
  const [listWidth, setListWidth] = useStored("laminar.listWidth", LIST.initial);
  const [showSessions, setShowSessions] = useStored<boolean>("laminar.showSessions", true);
  const narrow = useNarrow();
  const [over, setOver] = useState(false);
  const overlay = narrow && over;
  useEffect(() => {
    if (!overlay) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setOver(false);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [overlay]);

  if (count === 0) return <Onboarding />;

  return (
    <div className="relative flex min-h-0 flex-1">
      {showSessions && !narrow ? (
        <Sessions onCollapse={() => setShowSessions(false)} />
      ) : (
        <div className="flex w-10 shrink-0 flex-col items-center border-r border-line bg-panel/60 pt-1.5">
          <IconButton
            icon={PanelLeftOpen}
            label={t("traffic.showSessions")}
            onClick={() => (narrow ? setOver(true) : setShowSessions(true))}
          />
        </div>
      )}
      {overlay ? (
        <>
          <div className="absolute inset-0 z-20" onClick={() => setOver(false)} />
          <div className="absolute inset-y-0 left-0 z-30 flex bg-bg shadow-pop">
            <Sessions onCollapse={() => setOver(false)} onPick={() => setOver(false)} />
          </div>
        </>
      ) : null}
      <RequestList width={listWidth} />
      <Resizer onChange={setListWidth} />
      <div className="flex min-w-[440px] flex-1 flex-col">
        {selectedId == null ? (
          <Empty title={t("traffic.selectHint")} body={t("traffic.selectHintBody")} />
        ) : (
          <RequestDetail id={selectedId} />
        )}
      </div>
    </div>
  );
}
