import { getCurrentWebview } from "@tauri-apps/api/webview";
import { Upload } from "lucide-react";
import { useEffect, useState } from "react";
import { useT } from "../i18n";
import { importPresets } from "../lib/transfer";

export function FileDrop() {
  const t = useT();
  const [over, setOver] = useState(false);

  useEffect(() => {
    const withFiles = (handle: (data: DataTransfer) => void) => (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      handle(e.dataTransfer);
    };
    const onOver = withFiles((data) => {
      data.dropEffect = "copy";
      setOver(true);
    });
    const onDrop = withFiles((data) => {
      setOver(false);
      void importPresets([...data.files], t);
    });
    const listening = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "over") return;
      const files = payload.type === "leave" ? [] : payload.paths.filter((path) => path.startsWith("/"));
      setOver(payload.type === "enter" && files.length > 0);
      if (payload.type === "drop" && files.length > 0) void importPresets(files, t);
    });
    window.addEventListener("dragenter", onOver);
    window.addEventListener("dragover", onOver);
    window.addEventListener("drop", onDrop);
    return () => {
      void listening.then((stop) => stop());
      window.removeEventListener("dragenter", onOver);
      window.removeEventListener("dragover", onOver);
      window.removeEventListener("drop", onDrop);
    };
  }, [t]);

  if (!over) return null;
  const hide = () => setOver(false);
  return (
    <div className="fixed inset-0 z-[70] bg-bg/95 p-4" onDragLeave={hide} onMouseMove={hide}>
      <div className="pointer-events-none flex h-full flex-col items-center justify-center gap-3 rounded-xl border-2 border-dashed border-accent text-[15px] font-medium">
        <Upload size={28} className="text-accent" />
        {t("rules.dropHere")}
      </div>
    </div>
  );
}
