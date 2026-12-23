import type { ReactNode } from "react";
import { Segmented } from "../../components/ui";
import { useT } from "../../i18n";

export function Toolbar({ children }: { children: ReactNode }) {
  return <div className="flex min-h-10 shrink-0 items-center gap-2 border-b border-line px-3 py-1">{children}</div>;
}

export type Version = "original" | "forwarded";

export function VersionPicker({ value, onChange }: { value: Version; onChange: (v: Version) => void }) {
  const t = useT();
  return (
    <Segmented
      value={value}
      onChange={onChange}
      options={[
        { value: "original", label: t("body.original") },
        { value: "forwarded", label: t("body.forwarded") },
      ]}
    />
  );
}
