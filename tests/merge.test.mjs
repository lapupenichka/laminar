import assert from "node:assert/strict";
import { test } from "node:test";
import { addPreset, mergeDrafts, same } from "../src/lib/merge.ts";

const rule = (find, more = {}) => ({ enabled: true, name: find, scope: "AllText", is_regex: false, find, replace: "", ...more });
const preset = (id, ...rules) => ({ id, name: `p${id}`, rules });
const draft = (presets, more = {}) => ({ presets, default_preset: null, overrides: [], next_id: 10, ...more });
const [a, b, c, d] = ["a", "b", "c", "d"].map((f) => rule(f));

function merge(base, ours, theirs) {
  const before = [base, ours, theirs].map((x) => structuredClone(x));
  const moved = new Map();
  const out = mergeDrafts(base, ours, theirs, moved);
  assert.deepEqual([base, ours, theirs], before, "the inputs must stay as they are");
  return { out, moved };
}

const rules = (base, ours, theirs) => {
  const { out } = merge(draft([preset(1, ...base)]), draft([preset(1, ...ours)]), draft([preset(1, ...theirs)]));
  return out.presets[0].rules;
};

test("only one side changed something", () => {
  assert.deepEqual(rules([a], [a], [a, b]), [a, b]);
  assert.deepEqual(rules([a], [a, b], [a]), [a, b]);
});

test("both sides added, removed and changed rules", () => {
  assert.deepEqual(rules([a, b], [a, b, c], [a, b, d]), [a, b, c, d]);
  assert.deepEqual(rules([a, b], [a, b, c], [b]), [b, c]);
  assert.deepEqual(rules([a, b], [b, c], [a, b, d]), [b, c, d]);
  const off = { ...a, enabled: false };
  assert.deepEqual(rules([a, b], [c, a, b], [off, b]), [c, off, b]);
  const mine = { ...a, name: "mine" };
  assert.deepEqual(rules([a], [mine], [a, b]), [mine, b]);
});

test("the same change on both sides is made once", () => {
  assert.deepEqual(rules([a], [a, b], [a, b]), [a, b]);
  assert.deepEqual(rules([a], [a, b, c], [a, b, d]), [a, b, c, d]);
  assert.deepEqual(rules([a, a], [a, a, b], [a]), [a, b]);
});

test("what was typed while the draft was being saved stays", () => {
  const sent = [a, b];
  const typed = [a, { ...b, replace: "x" }];
  assert.deepEqual(rules(sent, typed, sent), typed);
});

test("fields in another order are no change", () => {
  const { enabled, ...rest } = a;
  assert.ok(same({ ...rest, enabled }, a));
  assert.deepEqual(rules([a], [{ ...rest, enabled }], [a, b]), [a, b]);
});

test("presets made on both sides under one number", () => {
  const mine = { id: 1, name: "mine", rules: [a] };
  const { out, moved } = merge(
    draft([], { next_id: 1 }),
    draft([mine], { next_id: 2, default_preset: 1, overrides: [{ enabled: true, match_kind: "Session", value: "s", preset: 1 }] }),
    draft([preset(1, b)], { next_id: 2, default_preset: 1 }),
  );
  assert.deepEqual(out.presets, [{ ...mine, id: 2 }, preset(1, b)]);
  assert.equal(out.default_preset, 2);
  assert.equal(out.overrides[0].preset, 2);
  assert.equal(out.next_id, 3);
  assert.deepEqual([...moved], [[1, 2]]);
});

test("deleted presets", () => {
  const base = draft([preset(1, a), preset(2, b)]);
  assert.deepEqual(merge(base, draft([preset(2, b)]), draft([preset(1, a, c), preset(2, b)])).out.presets, [preset(2, b)]);
  assert.deepEqual(merge(base, draft([preset(1, a), preset(2, b, c)]), draft([preset(2, b)])).out.presets, [preset(2, b, c)]);
  assert.deepEqual(merge(base, draft([preset(1, a, c), preset(2, b)]), draft([preset(2, b)])).out.presets, [preset(1, a, c), preset(2, b)]);
});

test("the default preset and the exceptions", () => {
  const base = draft([preset(1), preset(2)], { default_preset: 1 });
  const typed = draft([preset(1, a), preset(2)], { default_preset: 1 });
  assert.equal(merge(base, typed, { ...base, default_preset: 2 }).out.default_preset, 2);
  assert.equal(merge(base, { ...typed, default_preset: null }, { ...base, default_preset: 2 }).out.default_preset, null);
  const o = { enabled: true, match_kind: "Contains", value: "x", preset: 1 };
  assert.deepEqual(merge(base, typed, { ...base, overrides: [o] }).out.overrides, [o]);
});

test("a preset from a file is added once and leaves the others alone", () => {
  const d = draft([preset(1, a)], { default_preset: 1 });
  assert.deepEqual(addPreset(d, { id: 1, name: "p1", rules: [b] }), { id: 10, added: true });
  assert.deepEqual(addPreset(d, { id: 5, name: "p1", rules: [b] }), { id: 11, added: true });
  assert.deepEqual(d.presets, [preset(1, a), { id: 10, name: "p1 (2)", rules: [b] }, { id: 11, name: "p1 (3)", rules: [b] }]);
  assert.deepEqual(addPreset(d, { id: 0, name: "p1", rules: [a] }), { id: 1, added: false });
  assert.deepEqual([d.presets.length, d.next_id, d.default_preset], [3, 12, 1]);
});

test("the first preset of all becomes the default one", () => {
  const d = draft([]);
  addPreset(d, { id: 0, name: "", rules: [a] });
  addPreset(d, { id: 0, name: "", rules: [b] });
  assert.deepEqual([d.default_preset, d.presets.map((p) => p.name)], [10, ["", ""]]);
});
