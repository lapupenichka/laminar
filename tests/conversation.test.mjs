import assert from "node:assert/strict";
import { test } from "node:test";
import { parseConversation, parseResponse, splitReminders } from "../src/lib/conversation.ts";

const parse = (body) => parseConversation(JSON.stringify(body));

test("reminders are split from the text around them", () => {
  const texts = (s) => splitReminders(s).map((x) => [x.reminder, x.text]);
  assert.deepEqual(texts("hi"), [[false, "hi"]]);
  assert.deepEqual(texts(""), [[false, ""]]);
  assert.deepEqual(texts("<system-reminder>\none\n</system-reminder>\nhi <system-reminder>two</system-reminder>\n"), [
    [true, "one"],
    [false, "\nhi "],
    [true, "two"],
  ]);
  assert.deepEqual(texts("<system-reminder>hi"), [[false, "<system-reminder>hi"]]);
});

test("the short and the long way to write a prompt", () => {
  const short = parse({ system: "Be kind", messages: [{ role: "user", content: "hi" }] });
  const long = parse({
    system: [{ type: "text", text: "Be kind" }],
    messages: [{ role: "user", content: [{ type: "text", text: "hi" }] }],
  });
  assert.deepEqual(short, long);
});

test("a tool result gets the name of its tool", () => {
  const conv = parse({
    model: "m",
    max_tokens: 5,
    messages: [
      { role: "assistant", content: [{ type: "tool_use", id: "t1", name: "Read", input: {} }] },
      { role: "user", content: [{ type: "tool_result", tool_use_id: "t1", is_error: true, content: "gone" }] },
      { role: "user", content: [{ type: "tool_result", tool_use_id: "t2" }] },
    ],
  });
  const [known, unknown] = conv.turns.slice(1).map((turn) => turn.blocks[0]);
  assert.deepEqual([known.toolName, known.isError, known.content[0].text], ["Read", true, "gone"]);
  assert.deepEqual([unknown.toolName, unknown.isError, unknown.content], [null, false, []]);
  assert.deepEqual([conv.model, conv.params], ["m", [["max_tokens", 5]]]);
});

test("tools that were added one by one read as one change", () => {
  const add = (name) => ({ type: "tool_addition", tool: { type: "tool_reference", tool_name: name } });
  const conv = parse({ messages: [{ role: "system", content: [add("A"), add("B"), { type: "text", text: "x" }, add("C")] }] });
  const [turn] = conv.turns;
  assert.deepEqual(
    turn.blocks.map((b) => b.tools?.map((x) => x.name) ?? b.text),
    [["A", "B"], "x", ["C"]],
  );
});

test("what is no conversation, and content nobody has seen before", () => {
  assert.equal(parseConversation("not json"), null);
  assert.equal(parseConversation("[1]"), null);
  assert.deepEqual(parse({ messages: "?", system: 5, tools: null }), { model: null, system: [], tools: [], turns: [], params: [] });
  const conv = parse({ messages: [null, { role: "user", content: [7, { type: "hologram" }] }] });
  assert.deepEqual(
    conv.turns.map((turn) => turn.blocks.map((b) => b.type)),
    [["other"], ["other", "other"]],
  );
});

test("an answer has content, an error doesn't", () => {
  assert.equal(parseResponse('{"content":[{"type":"text","text":"ok"}]}')[0].text, "ok");
  assert.equal(parseResponse('{"type":"error","error":{"message":"no"}}'), null);
  assert.equal(parseResponse("upstream is down"), null);
  assert.equal(parseResponse(null), null);
});
