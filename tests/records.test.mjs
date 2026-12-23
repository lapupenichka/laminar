import assert from "node:assert/strict";
import { test } from "node:test";
import { isFailure, isService, matches, sessionKey, stateTone, statusText, tokensOf } from "../src/lib/records.ts";

const t = (key) => key;
const record = (more = {}) => ({
  id: 12,
  kind: "messages",
  purpose: "chat",
  method: "POST",
  path: "/v1/messages?beta=true",
  model: "claude-opus-5-6",
  model_name: "Opus 5.6",
  state: "done",
  status: 200,
  session_id: null,
  cwd: null,
  preview: "Fix the Parser",
  response_preview: "",
  usage: null,
  ...more,
});

test("how it went", () => {
  assert.equal(stateTone(record()), "ok");
  assert.equal(stateTone(record({ status: 529 })), "danger");
  assert.equal(stateTone(record({ state: "cancelled" })), "warn");
  const broken = record({ state: "error" });
  assert.ok(isFailure(broken));
  assert.equal(statusText(broken, t), "state.error");
  assert.equal(statusText(record({ state: "error", status: 502 }), t), "502");
  assert.equal(statusText(record({ state: "pending", status: null }), t), "state.pending");
});

test("the service requests of Claude Code are no turns of the chat", () => {
  assert.ok(!isService(record()));
  assert.ok(!isService(record({ purpose: "subagent" })));
  assert.ok(isService(record({ purpose: "title" })));
  assert.ok(isService(record({ kind: "count_tokens", purpose: null })));
});

test("grouped by session, else by folder", () => {
  assert.equal(sessionKey(record({ session_id: "s1", cwd: "/a" })), "s:s1");
  assert.equal(sessionKey(record({ cwd: "/a" })), "d:/a");
  assert.equal(sessionKey(record()), "other");
});

test("search", () => {
  const r = record({ error: "Overloaded" });
  for (const q of ["", "#", "#12", "parser", "opus 5.6", "opus-5-6", "overloaded", "/v1/messages"]) assert.ok(matches(r, q, t), q);
  for (const q of ["#1", "#123", "haiku", "undefined", "null"]) assert.ok(!matches(r, q, t), q);
});

test("tokens of several requests", () => {
  const usage = (input_tokens, cache_read_input_tokens, cache_creation_input_tokens, output_tokens) => ({
    usage: { input_tokens, cache_read_input_tokens, cache_creation_input_tokens, output_tokens },
  });
  assert.deepEqual(tokensOf([record(usage(10, 70, 20, 5)), record(), record(usage(100, null, null, 1))]), {
    prompt: 200,
    input: 110,
    cacheRead: 70,
    cacheWrite: 20,
    output: 6,
    hit: 0.35,
  });
  assert.equal(tokensOf([record()]).hit, null);
});
