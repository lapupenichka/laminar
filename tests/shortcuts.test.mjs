import assert from "node:assert/strict";
import { test } from "node:test";
import { keyOf } from "../src/lib/platform.ts";

test("letters in lower case, named keys as they are", () => {
  assert.equal(keyOf({ key: "k", code: "KeyK" }), "k");
  assert.equal(keyOf({ key: "K", code: "KeyK" }), "k");
  assert.equal(keyOf({ key: "Enter", code: "Enter" }), "Enter");
  assert.equal(keyOf({ key: "ArrowDown", code: "ArrowDown" }), "ArrowDown");
});

test("a layout without Latin letters counts as the US one", () => {
  assert.equal(keyOf({ key: "л", code: "KeyK" }), "k");
  assert.equal(keyOf({ key: "Ы", code: "KeyS" }), "s");
  assert.equal(keyOf({ key: "б", code: "Comma" }), ",");
});

test("a Latin layout keeps its own places for the letters", () => {
  assert.equal(keyOf({ key: "a", code: "KeyQ" }), "a");
  assert.equal(keyOf({ key: "k", code: "KeyV" }), "k");
});
