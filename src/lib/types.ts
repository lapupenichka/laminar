export type RequestKind = "messages" | "count_tokens" | "other";
export type Purpose = "chat" | "subagent" | "quota" | "title" | "suggestion" | "compact" | "helper";
export type RecordState = "pending" | "streaming" | "done" | "error" | "cancelled";

export interface Usage {
  input_tokens: number | null;
  output_tokens: number | null;
  cache_creation_input_tokens: number | null;
  cache_read_input_tokens: number | null;
}

export interface Summary {
  id: number;
  rev: number;
  started_at: number;
  session_id: string | null;
  agent_id: string | null;
  kind: RequestKind;
  purpose: Purpose | null;
  title: string | null;
  method: string;
  path: string;
  client: string | null;
  model: string | null;
  model_name: string | null;
  stream: boolean;
  n_messages: number;
  n_tools: number;
  cwd: string | null;
  preview: string;
  response_preview: string;
  req_bytes: number;
  fwd_bytes: number;
  resp_bytes: number;
  resp_truncated: boolean;
  state: RecordState;
  status: number | null;
  error: string | null;
  ttfb_ms: number | null;
  ttft_ms: number | null;
  duration_ms: number | null;
  usage: Usage | null;
  stop_reason: string | null;
  rewritten: boolean;
  preset: string | null;
  applied_rules: string[];
  rewrite_warning: string | null;
  ultracode: boolean;
}

export interface Flags {
  capture: boolean;
  rewrite: boolean;
  ultracode: boolean;
}

export type ProxyState = "starting" | "running" | "failed";

export interface ProxyStatus {
  state: ProxyState;
  listen: string;
  upstream: string;
  error: string | null;
}

export type LogLevel = "info" | "warn" | "error";

export interface LogEntry {
  seq: number;
  ts: number;
  level: LogLevel;
  message: string;
  request_id: number | null;
}

export interface StoreStats {
  count: number;
  mem_bytes: number;
  raw_bytes: number;
  budget_bytes: number;
  max_records: number;
}

export type Place =
  | { at: "system"; index: number }
  | { at: "message"; index: number; block: number }
  | { at: "reminder"; index: number; block: number; nth: number };

export type PromptKind = "billing" | "identity" | "instructions" | "message" | "reminder";

export type SectionKey =
  | "agents"
  | "auto_mode"
  | "date"
  | "deferred_tools"
  | "environment"
  | "git_status"
  | "mcp_connecting"
  | "mcp_instructions"
  | "model"
  | "new_tools"
  | "notification"
  | "skills"
  | "tools_gone"
  | "ultracode";

export interface PromptHead {
  place: Place;
  kind: PromptKind;
  title: string;
  chars: number;
  cache: string | null;
  tools: string[];
  parts: { title: string; key: SectionKey | null }[];
}

export type PromptState = "same" | "changed" | "removed";

export interface SectionView {
  level: number;
  title: string;
  key: SectionKey | null;
  state: PromptState;
  at: [number, number];
  next_at: [number, number];
  rules: number[];
}

export interface PromptView {
  place: Place;
  kind: PromptKind;
  title: string;
  cache: string | null;
  tools: string[];
  state: PromptState;
  text: string;
  next: string | null;
  diff: DiffResult | null;
  sections: SectionView[];
  rules: number[];
  changed_by: number[];
}

export interface PromptsView {
  preset_id: number | null;
  preset: string | null;
  prompts: PromptView[];
  stale: boolean;
}

export type PromptChange = { do: "write"; text: string; whole: boolean } | { do: "remove" } | { do: "restore" };

export interface EditRequest {
  id: number;
  place: Place;
  section: number | null;
  change: PromptChange;
}

export interface EditOutcome extends SaveOutcome {
  preset_id: number | null;
  dropped: RewriteRule[];
  added: RewriteRule | null;
  fixed: [string, string][];
}

export interface Detail {
  summary: Summary;
  request_headers: [string, string][];
  response_headers: [string, string][];
  request: string;
  request_is_json: boolean;
  prompts: PromptHead[];
  forwarded: string | null;
  forwarded_prompts: PromptHead[];
  response: string | null;
  response_is_json: boolean;
  response_raw: string | null;
  response_events: number;
}

export type Part = "request" | "forwarded" | "response";
export type ExportPart = Part | "bundle";

export type Scope = "AllText" | "System" | "Messages" | "Raw";
export type MatchKind = "Session" | "Contains";

export type Action = "Replace" | "Edit" | "Set" | "Remove";
export type Unit = "Prompt" | "Section";
export type Source = "System" | "Message" | "Reminder";

export interface Target {
  unit: Unit;
  starts: string;
  in?: Source;
}

export interface RuleEdit {
  at?: "Match" | "Start" | "End";
  find?: string;
  replace: string;
}

export interface RewriteRule {
  enabled: boolean;
  name: string;
  action?: Action;
  scope: Scope;
  target?: Target;
  is_regex: boolean;
  find: string;
  replace: string;
  edits?: RuleEdit[];
}

export interface Preset {
  id: number;
  name: string;
  rules: RewriteRule[];
}

export interface Override {
  enabled: boolean;
  match_kind: MatchKind;
  value: string;
  preset: number;
}

export interface ProxySettings {
  listen: string;
  upstream: string;
  max_records: number;
  memory_budget_mb: number;
  capture_on_start: boolean;
}

export interface Config {
  presets: Preset[];
  default_preset: number | null;
  overrides: Override[];
  next_id: number;
  rewrite: boolean;
  ultracode: boolean;
  proxy: ProxySettings;
  ui: Record<string, unknown>;
}

export interface RuleError {
  preset_id: number;
  rule_index: number;
  message: string;
}

export interface Snapshot {
  seq: number;
  version: string;
  platform: string;
  flags: Flags;
  status: ProxyStatus;
  config: Config;
  config_rev: number;
  config_path: string;
  notices: string[];
  rule_errors: RuleError[];
  env_overrides: string[];
  ultracode_text: string;
  records: Summary[];
  stats: StoreStats;
  logs: LogEntry[];
}

export interface SaveOutcome {
  saved: boolean;
  rev: number;
  config: Config;
  rule_errors: RuleError[];
  error: string | null;
}

export interface DiffOptions {
  context: number | null;
  expand_strings: boolean;
}

export type DiffRow =
  | { t: "skip"; count: number }
  | { t: "line"; k: "=" | "-" | "+"; o: number | null; n: number | null; s: string };

export interface DiffResult {
  identical: boolean;
  added: number;
  removed: number;
  timed_out: boolean;
  truncated: boolean;
  rows: DiffRow[];
}

export interface SeqCmp {
  a: number;
  b: number;
  first_diff: number | null;
}

export interface ToolsCmp extends SeqCmp {
  added: string[];
  removed: string[];
  changed: string[];
}

export interface ParamChange {
  key: string;
  a: string | null;
  b: string | null;
}

export interface CacheBreak {
  section: string;
  index: number | null;
}

export interface Structure {
  model: [string | null, string | null];
  tools: ToolsCmp;
  system: SeqCmp;
  messages: SeqCmp;
  params: ParamChange[];
  cache_break: CacheBreak | null;
}

export interface Comparison {
  structure: Structure | null;
  diff: DiffResult;
}

export interface DryRun {
  preset: string | null;
  applied: string[];
  warnings: string[];
  ultracode: boolean;
  changed: boolean;
  diff: DiffResult;
}

export type Agent = "claude" | "shared";
export type SkillState = "missing" | "installed" | "outdated" | "foreign";

export interface SkillView {
  agent: Agent;
  path: string;
  state: SkillState;
}

export interface AgentsInfo {
  command: string;
  skills: SkillView[];
  hint: string;
}

export type EngineEvent =
  | { type: "record_upsert"; seq: number; record: Summary; stats: StoreStats }
  | { type: "records_removed"; seq: number; ids: number[]; stats: StoreStats }
  | { type: "records_cleared"; seq: number; stats: StoreStats }
  | { type: "log"; entry: LogEntry }
  | { type: "status"; status: ProxyStatus }
  | { type: "flags"; flags: Flags }
  | { type: "config"; rev: number; config: Config; rule_errors: RuleError[]; by: string };
