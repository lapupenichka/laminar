import type { Override, Preset } from "./types";

export interface Draft {
  presets: Preset[];
  default_preset: number | null;
  overrides: Override[];
  next_id: number;
}

function canon(v: unknown): string {
  return JSON.stringify(v, (_, x) =>
    x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : 1))) : x,
  );
}

export function same(a: unknown, b: unknown): boolean {
  return a === b || canon(a) === canon(b);
}

function minus<T>(a: T[], b: T[]): T[] {
  const left = b.map(canon);
  return a.filter((x) => {
    const i = left.indexOf(canon(x));
    if (i >= 0) left.splice(i, 1);
    return i < 0;
  });
}

function mergeList<T>(base: T[], ours: T[], theirs: T[]): T[] {
  if (same(base, theirs) || same(ours, theirs)) return ours;
  if (same(base, ours)) return theirs;
  const out = [...ours];
  const added = minus(minus(theirs, base), minus(ours, base));
  for (const gone of minus(base, theirs)) {
    const i = out.findIndex((x) => same(x, gone));
    if (i < 0) continue;
    const now = base.length === theirs.length ? theirs[base.indexOf(gone)] : undefined;
    const k = now === undefined ? -1 : added.indexOf(now);
    out.splice(i, 1, ...(k >= 0 ? added.splice(k, 1) : []));
  }
  return [...out, ...added];
}

export function addPreset(d: Draft, { name, rules }: Preset): { id: number; added: boolean } {
  const there = d.presets.find((p) => p.name === name && same(p.rules, rules));
  if (there) return { id: there.id, added: false };
  const taken = new Set(d.presets.map((p) => p.name));
  let free = name;
  for (let n = 2; name && taken.has(free); n++) free = `${name} (${n})`;
  const id = d.next_id++;
  d.presets.push({ id, name: free, rules });
  d.default_preset ??= id;
  return { id, added: true };
}

export function mergeDrafts(base: Draft, ours: Draft, theirs: Draft, moved: Map<number, number>): Draft {
  if (same(base, ours)) return theirs;
  if (same(base, theirs)) return ours;
  const out = structuredClone(ours);
  out.next_id = Math.max(ours.next_id, theirs.next_id);
  const find = (d: Draft, id: number) => d.presets.find((p) => p.id === id);

  for (const p of theirs.presets) {
    const was = find(base, p.id);
    const own = find(out, p.id);
    if (was) {
      if (!own) continue;
      if (own.name === was.name) own.name = p.name;
      own.rules = mergeList(was.rules, own.rules, p.rules);
      continue;
    }
    if (own && same(own, p)) continue;
    if (own) {
      const id = out.next_id++;
      moved.set(own.id, id);
      if (out.default_preset === own.id) out.default_preset = id;
      for (const o of out.overrides) if (o.preset === own.id) o.preset = id;
      own.id = id;
    }
    out.presets.push(structuredClone(p));
  }
  out.presets = out.presets.filter((p) => {
    const was = find(base, p.id);
    return !was || find(theirs, p.id) || !same(p, was);
  });
  if (ours.default_preset === base.default_preset) out.default_preset = theirs.default_preset;
  out.overrides = mergeList(base.overrides, out.overrides, theirs.overrides);
  return out;
}
