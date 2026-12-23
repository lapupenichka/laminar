import clsx from "clsx";
import { type CSSProperties, type ReactNode, type RefObject, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

const GAP = 4;
const EDGE = 8;

function place(anchor: HTMLElement, minWidth: number, height: number, align: "start" | "end"): CSSProperties {
  const r = anchor.getBoundingClientRect();
  const width = Math.max(minWidth, r.width);
  const left = align === "end" ? r.right - width : r.left;
  const below = window.innerHeight - r.bottom - GAP - EDGE;
  const above = r.top - GAP - EDGE;
  const up = below < height && above > below;
  return {
    width,
    left: Math.max(EDGE, Math.min(left, window.innerWidth - width - EDGE)),
    maxHeight: Math.min(height, up ? above : below),
    ...(up ? { bottom: window.innerHeight - r.top + GAP } : { top: r.bottom + GAP }),
  };
}

export function Popover({
  anchor,
  minWidth,
  height,
  align = "start",
  role,
  className,
  onClose,
  children,
}: {
  anchor: RefObject<HTMLElement | null>;
  minWidth: number;
  height: number;
  align?: "start" | "end";
  role?: string;
  className?: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [style] = useState(() => place(anchor.current!, minWidth, height, align));

  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const at = e.target as Node;
      if (!box.current?.contains(at) && !anchor.current?.contains(at)) onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("resize", onClose);
    };
  });

  return createPortal(
    <div
      ref={box}
      role={role}
      style={style}
      className={clsx("animate-pop fixed z-50 rounded-lg border border-line-strong bg-panel shadow-pop", className)}
    >
      {children}
    </div>,
    document.body,
  );
}

export interface MenuItem {
  label: string;
  hint?: string;
  disabled?: boolean;
  onSelect: () => void;
}

interface MenuTrigger {
  ref: RefObject<HTMLButtonElement | null>;
  onClick: () => void;
  "aria-expanded": boolean;
}

export function Menu({ trigger, items, minWidth = 240 }: { trigger: (p: MenuTrigger) => ReactNode; items: MenuItem[]; minWidth?: number }) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  return (
    <>
      {trigger({ ref: button, onClick: () => setOpen(!open), "aria-expanded": open })}
      {open ? (
        <Popover
          anchor={button}
          minWidth={minWidth}
          height={items.length * 32 + 10}
          align="end"
          role="menu"
          className="overflow-y-auto p-1"
          onClose={() => setOpen(false)}
        >
          {items.map((it, i) => (
            <button
              key={i}
              type="button"
              role="menuitem"
              disabled={it.disabled}
              onClick={() => {
                setOpen(false);
                it.onSelect();
              }}
              className="flex w-full items-center gap-2.5 rounded-md px-2 py-1.5 text-left text-[12.5px] transition-colors hover:bg-panel-2 disabled:opacity-40"
            >
              <span className="min-w-0 flex-1 truncate">{it.label}</span>
              {it.hint ? <span className="shrink-0 text-[11px] text-faint">{it.hint}</span> : null}
            </button>
          ))}
        </Popover>
      ) : null}
    </>
  );
}
