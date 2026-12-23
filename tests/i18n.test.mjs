import assert from "node:assert/strict";
import { test } from "node:test";
import { en } from "../src/i18n/en.ts";
import { ru } from "../src/i18n/ru.ts";

const forms = (entry) => (typeof entry === "string" ? [entry] : Object.values(entry));
const marks = (text) => [...new Set(text.match(/\{\w+\}/g))].sort();

test("the same marks in every form of a text", () => {
  for (const key of Object.keys(en)) {
    const wanted = marks(forms(en[key]).at(-1));
    for (const text of [...forms(en[key]), ...forms(ru[key])]) assert.deepEqual(marks(text), wanted, `${key}: ${text}`);
  }
});

test("Russian plurals are complete", () => {
  for (const [key, entry] of Object.entries(ru)) {
    if (typeof entry !== "string") assert.deepEqual(Object.keys(entry), ["one", "few", "many", "other"], key);
  }
});
