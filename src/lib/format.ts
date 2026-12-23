export function fmtBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v.toFixed(2)} ${units[i]}`;
}

export function fmtTokens(n: number): string {
  if (n < 1000) return String(n);
  const [v, digits, unit] = n < 1_000_000 ? [n / 1000, n < 10_000 ? 2 : 1, "k"] : [n / 1_000_000, 2, "M"];
  return `${Number(v.toFixed(digits))}${unit}`;
}

export function fmtInt(n: number, lang: string): string {
  return n.toLocaleString(lang === "ru" ? "ru-RU" : "en-US");
}

export function fmtDuration(ms: number | null | undefined, lang: string): string {
  if (ms == null) return "–";
  const ru = lang === "ru";
  if (ms < 1000) return `${Math.round(ms)} ${ru ? "мс" : "ms"}`;
  if (ms < 60_000) {
    const v = (ms / 1000).toFixed(ms < 10_000 ? 2 : 1);
    return ru ? `${v.replace(".", ",")} с` : `${v} s`;
  }
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

export function fmtClock(ts: number): string {
  const d = new Date(ts);
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map((n) => String(n).padStart(2, "0")).join(":");
}

export function fmtDateTime(ts: number, lang: string): string {
  const date = new Date(ts).toLocaleDateString(lang === "ru" ? "ru-RU" : "en-US", { month: "short", day: "numeric" });
  return `${date}, ${fmtClock(ts)}`;
}

export function fmtAgo(ts: number, now: number, lang: string): string {
  const f = new Intl.RelativeTimeFormat(lang, { numeric: "auto", style: "short" });
  const s = Math.round((ts - now) / 1000);
  if (Math.abs(s) < 45) return f.format(0, "second");
  const m = Math.round(s / 60);
  if (Math.abs(m) < 60) return f.format(m, "minute");
  const h = Math.round(m / 60);
  if (Math.abs(h) < 24) return f.format(h, "hour");
  return f.format(Math.round(h / 24), "day");
}

export function fmtPercent(x: number, digits = 1): string {
  const p = (x * 100).toFixed(digits);
  return `${Number(p) % 100 === 0 ? Number(p) : p}%`;
}

export function basename(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}
