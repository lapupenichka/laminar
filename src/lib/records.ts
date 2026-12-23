import type { T } from "../i18n";
import type { Purpose, Summary } from "./types";

export function isFailure(r: Summary): boolean {
  return r.state === "error" || (r.status != null && r.status >= 400);
}

export function isLive(r: Summary): boolean {
  return r.state === "pending" || r.state === "streaming";
}

const SERVICE = new Set<Purpose>(["quota", "title", "suggestion", "helper"]);

export function isService(r: Summary): boolean {
  return r.kind !== "messages" || (r.purpose != null && SERVICE.has(r.purpose));
}

export function sessionKey(r: Summary): string {
  if (r.session_id) return `s:${r.session_id}`;
  if (r.cwd) return `d:${r.cwd}`;
  return "other";
}

export function stateTone(r: Summary): "neutral" | "accent" | "warn" | "danger" | "ok" {
  if (r.state === "pending") return "neutral";
  if (r.state === "streaming") return "accent";
  if (r.state === "cancelled") return "warn";
  return isFailure(r) ? "danger" : "ok";
}

export function modelLabel(r: Summary): string {
  return r.model_name ?? r.model ?? "";
}

export function pathOf(r: Summary): string {
  return r.path.split("?")[0];
}

export function purposeLabel(r: Summary, t: T): string | null {
  if (r.kind === "count_tokens") return t("purpose.count");
  if (r.purpose == null || r.purpose === "chat") return null;
  return t(`purpose.${r.purpose}`);
}

export function purposeHint(r: Summary, t: T): string | null {
  if (r.kind === "count_tokens") return t("purpose.count.hint");
  if (r.purpose == null || r.purpose === "chat") return null;
  return t(`purpose.${r.purpose}.hint`);
}

export function recordLabel(r: Summary, t: T): string {
  if (r.kind === "other") return `${r.method} ${pathOf(r)}`;
  return [purposeLabel(r, t), modelLabel(r)].filter(Boolean).join(" · ") || r.kind;
}

export function statusText(r: Summary, t: T): string {
  const says = r.status != null && (r.state !== "error" || r.status >= 400);
  return says ? String(r.status) : t(`state.${r.state}`);
}

export function matches(r: Summary, q: string, t: T): boolean {
  if (!q || q === "#") return true;
  if (q.startsWith("#")) return String(r.id) === q.slice(1);
  const texts = [recordLabel(r, t), r.preview, r.response_preview, r.model, r.path, r.cwd, r.error, r.stop_reason, r.preset, r.title];
  return texts.join("\n").toLowerCase().includes(q);
}

export interface Tokens {
  prompt: number;
  input: number;
  cacheRead: number;
  cacheWrite: number;
  output: number;
  hit: number | null;
}

export function tokensOf(records: Iterable<Summary>): Tokens {
  const sum = { prompt: 0, input: 0, cacheRead: 0, cacheWrite: 0, output: 0 };
  for (const { usage: u } of records) {
    if (!u) continue;
    sum.input += u.input_tokens ?? 0;
    sum.cacheRead += u.cache_read_input_tokens ?? 0;
    sum.cacheWrite += u.cache_creation_input_tokens ?? 0;
    sum.output += u.output_tokens ?? 0;
  }
  sum.prompt = sum.input + sum.cacheRead + sum.cacheWrite;
  return { ...sum, hit: sum.prompt > 0 ? sum.cacheRead / sum.prompt : null };
}

export function hitColor(hit: number): string {
  return hit >= 0.7 ? "text-ok" : "text-warn";
}
