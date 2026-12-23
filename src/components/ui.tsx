import clsx from "clsx";
import { AlertTriangle, Check, ChevronDown, Copy, type LucideIcon, Search, X } from "lucide-react";
import { type ComponentProps, type ReactNode, useState } from "react";
import { useT } from "../i18n";
import { copyText } from "../lib/toast";

type Variant = "primary" | "secondary" | "ghost" | "danger" | "subtle";

interface ButtonProps extends ComponentProps<"button"> {
  variant?: Variant;
  size?: "xs" | "sm" | "md";
  icon?: LucideIcon;
  loading?: boolean;
}

const variants: Record<Variant, string> = {
  primary:
    "bg-accent text-accent-fg hover:bg-accent-strong shadow-[0_1px_0_rgb(255_255_255/0.25)_inset] disabled:opacity-50 font-medium",
  secondary: "bg-panel-2 text-fg border border-line-strong hover:bg-panel-3 disabled:opacity-50",
  subtle: "bg-panel-2 text-fg hover:bg-panel-3 disabled:opacity-50",
  ghost: "text-muted hover:text-fg hover:bg-panel-2 disabled:opacity-40",
  danger: "bg-danger-soft text-danger hover:bg-danger hover:text-white disabled:opacity-50 font-medium",
};

const sizes = {
  xs: { box: "h-6 px-2 text-[11.5px] gap-1 rounded-md", icon: 12 },
  sm: { box: "h-7 px-2.5 text-[12px] gap-1.5 rounded-md", icon: 14 },
  md: { box: "h-8 px-3 text-[13px] gap-2 rounded-md", icon: 16 },
};

export function Button({ variant = "secondary", size = "sm", icon: Icon, loading, className, children, disabled, ...rest }: ButtonProps) {
  const { box, icon: iconSize } = sizes[size];
  return (
    <button
      type="button"
      disabled={disabled || loading}
      className={clsx(
        "inline-flex shrink-0 items-center justify-center whitespace-nowrap transition-colors select-none",
        variants[variant],
        box,
        className,
      )}
      {...rest}
    >
      {loading ? <Spinner size={iconSize} /> : Icon ? <Icon size={iconSize} strokeWidth={2} /> : null}
      {children}
    </button>
  );
}

interface IconButtonProps extends ComponentProps<"button"> {
  icon: LucideIcon;
  label: string;
  active?: boolean;
  size?: "xs" | "sm" | "md";
  tone?: "default" | "danger";
}

const iconSizes = {
  xs: { box: "size-6", icon: 14 },
  sm: { box: "size-7", icon: 16 },
  md: { box: "size-8", icon: 18 },
};

export function IconButton({ icon: Icon, label, active, size = "sm", tone = "default", className, ...rest }: IconButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      className={clsx(
        "inline-flex shrink-0 items-center justify-center rounded-md transition-colors disabled:opacity-40",
        iconSizes[size].box,
        active
          ? "bg-accent-soft text-accent"
          : tone === "danger"
            ? "text-muted hover:bg-danger-soft hover:text-danger"
            : "text-muted hover:bg-panel-2 hover:text-fg",
        className,
      )}
      {...rest}
    >
      <Icon size={iconSizes[size].icon} strokeWidth={2} />
    </button>
  );
}

export function CopyButton({
  text,
  label,
  size,
}: {
  text: string | (() => string);
  label?: string;
  size?: "xs" | "sm";
}) {
  const t = useT();
  const [done, setDone] = useState(false);
  const onClick = async () => {
    if (!(await copyText(typeof text === "function" ? text() : text))) return;
    setDone(true);
    setTimeout(() => setDone(false), 1200);
  };
  return (
    <IconButton
      icon={done ? Check : Copy}
      size={size}
      label={label ?? t("common.copy")}
      onClick={onClick}
      className={clsx(done && "!text-ok")}
    />
  );
}

type SwitchTone = "accent" | "violet";

const switchOn: Record<SwitchTone, string> = {
  accent: "text-switch-accent",
  violet: "text-switch-violet",
};

const switchSizes = { sm: [28, 16], md: [34, 20] } as const;

export function SwitchTrack({ checked, size = "md", tone = "accent" }: { checked: boolean; size?: "sm" | "md"; tone?: SwitchTone }) {
  const [w, h] = switchSizes[size];
  return (
    <svg
      aria-hidden
      width={w}
      height={h}
      viewBox={`0 0 ${w} ${h}`}
      className={clsx("block shrink-0 transition-colors duration-150", checked ? switchOn[tone] : "text-switch-off")}
    >
      <rect width={w} height={h} rx={h / 2} fill="currentColor" />
      <circle
        cx={h / 2}
        cy={h / 2}
        r={h / 2 - 2}
        fill="#fff"
        className="transition-transform duration-150"
        style={{ transform: `translateX(${checked ? w - h : 0}px)` }}
      />
    </svg>
  );
}

export function Switch({
  checked,
  onChange,
  label,
  size = "md",
  tone = "accent",
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label?: string;
  size?: "sm" | "md";
  tone?: SwitchTone;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      title={label}
      onClick={() => onChange(!checked)}
      className="shrink-0 rounded-full"
    >
      <SwitchTrack checked={checked} size={size} tone={tone} />
    </button>
  );
}

export function Segmented<T extends string | number>({
  value,
  options,
  onChange,
  size = "sm",
  disabled,
  className,
}: {
  value: T;
  options: { value: T; label: string; icon?: LucideIcon; title?: string }[];
  onChange: (v: T) => void;
  size?: "xs" | "sm";
  disabled?: boolean;
  className?: string;
}) {
  return (
    <div
      role="radiogroup"
      className={clsx("inline-flex shrink-0 items-center gap-0.5 rounded-[7px] border border-line bg-sunken p-0.5", className)}
    >
      {options.map((o) => {
        const active = o.value === value;
        const Icon = o.icon;
        return (
          <button
            key={String(o.value)}
            type="button"
            role="radio"
            aria-checked={active}
            disabled={disabled}
            title={o.title}
            onClick={() => onChange(o.value)}
            className={clsx(
              "inline-flex items-center gap-1.5 rounded-[4px] whitespace-nowrap transition-colors disabled:opacity-35",
              size === "xs" ? "h-[18px] px-2 text-[11px]" : "h-[22px] px-2.5 text-[12px]",
              active ? "bg-segment text-fg shadow-segment" : "text-muted hover:text-fg",
            )}
          >
            {Icon ? <Icon size={14} /> : null}
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

export function SearchField({
  value,
  onChange,
  size = "md",
  hint,
  className,
  onKeyDown,
  ...rest
}: Omit<ComponentProps<"input">, "size" | "value" | "onChange"> & {
  value: string;
  onChange: (v: string) => void;
  size?: "sm" | "md";
  hint?: ReactNode;
}) {
  const t = useT();
  const small = size === "sm";
  return (
    <div className={clsx("relative", className)}>
      <Search
        size={14}
        className={clsx("pointer-events-none absolute top-1/2 -translate-y-1/2 text-faint", small ? "left-2" : "left-2.5")}
      />
      <input
        className={clsx("field", small ? "h-7 pr-7 pl-7 text-[12px]" : hint ? "pr-16 pl-8" : "pr-8 pl-8")}
        value={value}
        spellCheck={false}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") onChange("");
          onKeyDown?.(e);
        }}
        {...rest}
      />
      <span className={clsx("absolute top-1/2 flex -translate-y-1/2", small ? "right-1.5" : "right-2")}>
        {value ? (
          <button type="button" aria-label={t("common.clear")} onClick={() => onChange("")} className="rounded p-0.5 text-faint hover:text-fg">
            <X size={small ? 12 : 13} />
          </button>
        ) : (
          hint
        )}
      </span>
    </div>
  );
}

export function Select<T extends string | number>({
  value,
  options,
  onChange,
  className,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  className: string;
}) {
  return (
    <div className={clsx("relative", className)}>
      <select
        className="field appearance-none pr-7"
        value={String(value)}
        onChange={(e) => {
          const o = options.find((x) => String(x.value) === e.target.value);
          if (o) onChange(o.value);
        }}
      >
        {options.map((o) => (
          <option key={String(o.value)} value={String(o.value)}>
            {o.label}
          </option>
        ))}
      </select>
      <ChevronDown size={14} className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 text-faint" />
    </div>
  );
}

type Tone = "neutral" | "accent" | "ok" | "warn" | "danger" | "info" | "violet";

const tones: Record<Tone, string> = {
  neutral: "bg-panel-3 text-muted",
  accent: "bg-accent-soft text-accent",
  ok: "bg-ok-soft text-ok",
  warn: "bg-warn-soft text-warn",
  danger: "bg-danger-soft text-danger",
  info: "bg-info-soft text-info",
  violet: "bg-violet-soft text-violet",
};

export function Badge({
  tone = "neutral",
  children,
  className,
  title,
  icon: Icon,
}: {
  tone?: Tone;
  children: ReactNode;
  className?: string;
  title?: string;
  icon?: LucideIcon;
}) {
  return (
    <span
      title={title}
      className={clsx(
        "inline-flex h-[18px] shrink-0 items-center gap-1 rounded-[4px] px-1.5 text-[11px] leading-none font-medium whitespace-nowrap",
        tones[tone],
        className,
      )}
    >
      {Icon ? <Icon size={12} strokeWidth={2.25} /> : null}
      {children}
    </span>
  );
}

const alerts = {
  danger: "border-danger/30 bg-danger-soft text-danger",
  warn: "border-warn/30 bg-warn-soft text-warn",
  info: "border-info/30 bg-info-soft text-info",
};

export function Alert({
  tone,
  icon: Icon = AlertTriangle,
  action,
  children,
}: {
  tone: keyof typeof alerts;
  icon?: LucideIcon;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className={clsx("flex gap-2.5 rounded-lg border px-3 py-2.5", action ? "items-center" : "items-start", alerts[tone])}>
      <Icon size={16} className={clsx("shrink-0", !action && "mt-px")} />
      <div className="selectable min-w-0 flex-1 break-words">{children}</div>
      {action}
    </div>
  );
}

export function Spinner({ size = 14, className }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" className={clsx("animate-spin", className)} aria-hidden>
      <circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" strokeOpacity="0.25" strokeWidth="3" />
      <path d="M21 12a9 9 0 0 0-9-9" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
    </svg>
  );
}

export function Empty({ icon: Icon, title, body }: { icon?: LucideIcon; title: ReactNode; body?: string }) {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
      {Icon ? (
        <div className="flex size-10 items-center justify-center rounded-[10px] border border-line bg-panel text-faint">
          <Icon size={20} />
        </div>
      ) : null}
      <div className="text-[14px] font-medium text-fg">{title}</div>
      {body ? <div className="max-w-sm text-muted">{body}</div> : null}
    </div>
  );
}

export function Section({ title, desc, children }: { title: string; desc?: string; children: ReactNode }) {
  return (
    <section className="card p-5">
      <h2 className="text-[14px] font-semibold">{title}</h2>
      {desc ? <p className="mt-1 text-[12.5px] text-muted">{desc}</p> : null}
      <div className="mt-4 space-y-4">{children}</div>
    </section>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="kbd">{children}</kbd>;
}

export function PaneTitle({ children, right, className }: { children: ReactNode; right: ReactNode; className: string }) {
  return (
    <div className={clsx("flex shrink-0 items-center gap-2", className)}>
      <span className="text-[11px] font-semibold tracking-[0.06em] text-faint uppercase">{children}</span>
      <div className="flex-1" />
      {right}
    </div>
  );
}

export function KV({ rows }: { rows: [string, ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[minmax(110px,auto)_1fr] gap-x-4 gap-y-1.5">
      {rows.map(([k, v]) =>
        v == null || v === "" ? null : (
          <div key={k} className="contents">
            <dt className="text-muted">{k}</dt>
            <dd className="min-w-0 break-words text-fg">{v}</dd>
          </div>
        ),
      )}
    </dl>
  );
}
