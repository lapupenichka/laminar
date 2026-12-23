import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { inTauri } from "./api";
import { toastError } from "./toast";

export function useWindowFlag(enabled: boolean, flag: "isFullscreen" | "isMaximized"): boolean {
  const [on, setOn] = useState(false);
  useEffect(() => {
    if (!enabled || !inTauri) return;
    let alive = true;
    const w = getCurrentWindow();
    const check = () => void w[flag]().then((v) => alive && setOn(v));
    const listening = w.onResized(check);
    check();
    return () => {
      alive = false;
      void listening.then((stop) => stop());
    };
  }, [enabled, flag]);
  return on;
}

export function windowAction(action: "minimize" | "toggleMaximize" | "close") {
  getCurrentWindow()[action]().catch(toastError);
}
