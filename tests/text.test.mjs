import assert from "node:assert/strict";
import { test } from "node:test";
import { decode } from "../src/lib/text.ts";

const bytes = (...parts) => Uint8Array.from(parts.flat()).buffer;
const utf16 = (s) => [...s].flatMap((c) => [c.charCodeAt(0) & 0xff, c.charCodeAt(0) >> 8]);

test("files from Windows shells can be read", () => {
  assert.equal(decode(bytes([...new TextEncoder().encode("aЖ")])), "aЖ");
  assert.equal(decode(bytes([0xef, 0xbb, 0xbf], [97])), "a");
  assert.equal(decode(bytes([0xff, 0xfe], utf16("aЖ"))), "aЖ");
  assert.equal(decode(bytes([0xfe, 0xff], utf16("aЖ").map((_, i, all) => all[i ^ 1]))), "aЖ");
  assert.equal(decode(bytes([])), "");
});
