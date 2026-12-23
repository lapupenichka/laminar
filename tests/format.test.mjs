import assert from "node:assert/strict";
import { test } from "node:test";
import { basename, fmtAgo, fmtBytes, fmtDuration, fmtPercent, fmtTokens } from "../src/lib/format.ts";

test("sizes have three digits, tokens no zeros at the end", () => {
  assert.deepEqual([0, 1023, 1024, 12_083, 5 * 1024 * 1024].map(fmtBytes), ["0 B", "1023 B", "1.00 KB", "11.8 KB", "5.00 MB"]);
  assert.deepEqual([999, 1000, 3_240, 27_400, 1_500_000].map(fmtTokens), ["999", "1k", "3.24k", "27.4k", "1.5M"]);
});

test("percents don't round to all or nothing", () => {
  assert.deepEqual([0, 0.4567, 0.9994, 1].map((x) => fmtPercent(x)), ["0%", "45.7%", "99.9%", "100%"]);
  assert.equal(fmtPercent(0.4567, 0), "46%");
});

test("times", () => {
  assert.equal(fmtDuration(null, "en"), "–");
  assert.deepEqual([220, 3_240, 12_345, 125_000].map((ms) => fmtDuration(ms, "en")), ["220 ms", "3.24 s", "12.3 s", "2:05"]);
  assert.equal(fmtDuration(3_240, "ru"), "3,24 с");
  const now = 1_700_000_000_000;
  assert.equal(fmtAgo(now - 5_000, now, "en"), "now");
  assert.equal(fmtAgo(now - 5 * 60_000, now, "en"), "5 min. ago");
  assert.equal(fmtAgo(now - 3 * 3_600_000, now, "en"), "3 hr. ago");
});

test("the last part of a path, of Windows and of the others", () => {
  assert.equal(basename("C:\\Users\\me\\project"), "project");
  assert.equal(basename("/home/me/project/"), "project");
  assert.equal(basename("/"), "/");
});
