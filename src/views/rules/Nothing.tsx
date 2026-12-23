import type { ReactNode } from "react";

export function Nothing({ children }: { children: ReactNode }) {
  return <div className="rounded-[10px] border border-dashed border-line-strong px-4 py-6 text-center text-muted">{children}</div>;
}
