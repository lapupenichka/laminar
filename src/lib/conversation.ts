export type Block =
  | { type: "text"; text: string; cache: boolean }
  | { type: "thinking"; text: string; redacted: boolean }
  | { type: "tool_use"; id: string; name: string; input: unknown; cache: boolean }
  | { type: "tool_result"; toolUseId: string; toolName: string | null; isError: boolean; content: Block[]; cache: boolean }
  | { type: "image"; mediaType: string | null; bytes: number | null }
  | { type: "document"; title: string | null; mediaType: string | null }
  | { type: "tools"; change: "added" | "removed"; tools: ToolDef[] }
  | { type: "other"; kind: string; raw: unknown };

export interface Turn {
  index: number;
  role: string;
  blocks: Block[];
}

export interface ToolDef {
  name: string;
  kind: string | null;
  description: string;
  schema: unknown;
  cache: boolean;
}

export interface SystemBlock {
  text: string;
  cache: boolean;
}

export interface Conversation {
  model: string | null;
  system: SystemBlock[];
  tools: ToolDef[];
  turns: Turn[];
  params: [string, unknown][];
}

type Obj = Record<string, unknown>;

function parseJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string => (typeof v === "string" ? v : "");
const hasCache = (v: Obj) => v.cache_control != null;

function parseTool(t: Obj): ToolDef {
  return {
    name: str(t.name) || str(t.tool_name) || "?",
    kind: t.type && t.type !== "custom" && t.type !== "tool_definition" && t.type !== "tool_reference" ? str(t.type) : null,
    description: str(t.description),
    schema: t.input_schema ?? null,
    cache: hasCache(t),
  };
}

function parseBlock(v: unknown, toolNames: Map<string, string>): Block {
  if (typeof v === "string") return { type: "text", text: v, cache: false };
  if (!isObj(v)) return { type: "other", kind: typeof v, raw: v };
  const type = str(v.type);
  switch (type) {
    case "text":
      return { type: "text", text: str(v.text), cache: hasCache(v) };
    case "thinking":
      return { type: "thinking", text: str(v.thinking), redacted: false };
    case "redacted_thinking":
      return { type: "thinking", text: "", redacted: true };
    case "tool_use":
    case "server_tool_use": {
      const id = str(v.id);
      const name = str(v.name);
      if (id) toolNames.set(id, name);
      return { type: "tool_use", id, name, input: v.input, cache: hasCache(v) };
    }
    case "tool_result":
    case "web_search_tool_result": {
      const id = str(v.tool_use_id);
      const c = v.content;
      const content: Block[] =
        typeof c === "string"
          ? [{ type: "text", text: c, cache: false }]
          : Array.isArray(c)
            ? c.map((x) => parseBlock(x, toolNames))
            : c == null
              ? []
              : [{ type: "other", kind: "content", raw: c }];
      return {
        type: "tool_result",
        toolUseId: id,
        toolName: toolNames.get(id) ?? null,
        isError: v.is_error === true,
        content,
        cache: hasCache(v),
      };
    }
    case "image": {
      const src = isObj(v.source) ? v.source : {};
      const data = str(src.data);
      return {
        type: "image",
        mediaType: str(src.media_type) || null,
        bytes: data ? Math.floor((data.length * 3) / 4) : null,
      };
    }
    case "document": {
      const src = isObj(v.source) ? v.source : {};
      return { type: "document", title: str(v.title) || null, mediaType: str(src.media_type) || null };
    }
    case "tool_addition":
    case "tool_removal": {
      const tool = isObj(v.tool) ? v.tool : {};
      return {
        type: "tools",
        change: type === "tool_addition" ? "added" : "removed",
        tools: [parseTool(isObj(tool.definition) ? tool.definition : tool)],
      };
    }
    default:
      return { type: "other", kind: type || "unknown", raw: v };
  }
}

function parseBlocks(content: unknown, toolNames: Map<string, string>): Block[] {
  if (typeof content === "string") return [{ type: "text", text: content, cache: false }];
  if (!Array.isArray(content)) return [];
  const out: Block[] = [];
  for (const c of content) {
    const b = parseBlock(c, toolNames);
    const last = out[out.length - 1];
    if (b.type === "tools" && last?.type === "tools" && last.change === b.change) last.tools.push(...b.tools);
    else out.push(b);
  }
  return out;
}

const KNOWN = new Set(["model", "system", "tools", "messages"]);

export function parseConversation(text: string): Conversation | null {
  const body = parseJson(text);
  if (!isObj(body)) return null;
  const system: SystemBlock[] =
    typeof body.system === "string"
      ? [{ text: body.system, cache: false }]
      : Array.isArray(body.system)
        ? body.system.map((b) => (isObj(b) ? { text: str(b.text), cache: hasCache(b) } : { text: String(b), cache: false }))
        : [];
  const tools: ToolDef[] = Array.isArray(body.tools) ? body.tools.filter(isObj).map(parseTool) : [];
  const toolNames = new Map<string, string>();
  const turns: Turn[] = Array.isArray(body.messages)
    ? body.messages.map((m, index) =>
        isObj(m)
          ? { index, role: str(m.role) || "?", blocks: parseBlocks(m.content, toolNames) }
          : { index, role: "?", blocks: [{ type: "other", kind: "message", raw: m }] },
      )
    : [];
  const params = Object.entries(body).filter(([k]) => !KNOWN.has(k));
  return { model: str(body.model) || null, system, tools, turns, params };
}

export function parseResponse(text: string | null): Block[] | null {
  const message = text == null ? null : parseJson(text);
  return isObj(message) && Array.isArray(message.content) ? parseBlocks(message.content, new Map()) : null;
}

interface Segment {
  reminder: boolean;
  text: string;
}

const REMINDER = /<system-reminder(?:\s[^>]*)?>([\s\S]*?)<\/system-reminder>/g;

export function splitReminders(text: string): Segment[] {
  const out: Segment[] = [];
  let last = 0;
  for (const m of text.matchAll(REMINDER)) {
    const before = text.slice(last, m.index);
    if (before.trim()) out.push({ reminder: false, text: before });
    out.push({ reminder: true, text: m[1].trim() });
    last = m.index + m[0].length;
  }
  const rest = text.slice(last);
  if (rest.trim() || out.length === 0) out.push({ reminder: false, text: rest });
  return out;
}
