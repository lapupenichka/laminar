import { create } from "zustand";
import { api, errorText, inTauri, onEngineEvent } from "./api";
import { isService, sessionKey } from "./records";
import { toastError } from "./toast";
import type {
  Config,
  EngineEvent,
  Flags,
  LogEntry,
  Part,
  Place,
  ProxyStatus,
  RuleError,
  Snapshot,
  StoreStats,
  Summary,
} from "./types";
import { forgetDetails } from "./useDetail";

export type View = "traffic" | "rules" | "compare" | "agents" | "log" | "settings";
export type DetailTab = "overview" | "prompts" | "conversation" | "request" | "response" | "headers" | "changes";

export interface CompareSide {
  id: number;
  part: Part;
}

interface AppState {
  phase: "loading" | "ready" | "error";
  bootError: string | null;

  version: string;
  platform: string;
  configPath: string;
  envOverrides: string[];
  ultracodeText: string;

  flags: Flags;
  status: ProxyStatus;
  config: Config;
  configRev: number;
  ruleErrors: RuleError[];
  notices: string[];

  records: Map<number, Summary>;
  order: number[];
  stats: StoreStats;
  logs: LogEntry[];

  view: View;
  selectedId: number | null;
  session: string | null;
  detailTab: DetailTab;
  promptFocus: Place | null;
  compareA: CompareSide | null;
  compareB: CompareSide | null;
  testId: number | null;
}

const MAX_LOGS = 2000;

const emptyConfig: Config = {
  presets: [],
  default_preset: null,
  overrides: [],
  next_id: 1,
  rewrite: false,
  ultracode: false,
  proxy: { listen: "127.0.0.1:8788", upstream: "https://api.anthropic.com", max_records: 1000, memory_budget_mb: 512, capture_on_start: true },
  ui: {},
};

export const useApp = create<AppState>(() => ({
  phase: "loading",
  bootError: null,
  version: "",
  platform: "",
  configPath: "",
  envOverrides: [],
  ultracodeText: "",
  flags: { capture: true, rewrite: false, ultracode: false },
  status: { state: "starting", listen: "", upstream: "", error: null },
  config: emptyConfig,
  configRev: 0,
  ruleErrors: [],
  notices: [],
  records: new Map(),
  order: [],
  stats: { count: 0, mem_bytes: 0, raw_bytes: 0, budget_bytes: 0, max_records: 0 },
  logs: [],
  view: "traffic",
  selectedId: null,
  session: null,
  detailTab: "overview",
  promptFocus: null,
  compareA: null,
  compareB: null,
  testId: null,
}));

let queue: EngineEvent[] = [];
let ready = false;
let seenSeq = 0;
let seenLog = 0;
let timer: ReturnType<typeof setTimeout> | null = null;
let unlisten: (() => void) | null = null;

function enqueue(e: EngineEvent) {
  queue.push(e);
  if (ready && timer == null) timer = setTimeout(flush, 30);
}

function flush() {
  timer = null;
  if (!ready) return;
  const batch = queue;
  queue = [];
  if (batch.some((e) => e.type === "records_cleared")) forgetDetails();
  useApp.setState((s) => {
    const records = batch.some((e) => "stats" in e) ? new Map(s.records) : s.records;
    const logs = batch.some((e) => e.type === "log") ? [...s.logs] : s.logs;
    let { stats, status, flags } = s;
    for (const e of batch) {
      if ("stats" in e) {
        if (e.seq <= seenSeq) continue;
        stats = e.stats;
      }
      switch (e.type) {
        case "record_upsert": {
          const { id, rev } = e.record;
          if (rev >= (records.get(id)?.rev ?? 0)) records.set(id, e.record);
          break;
        }
        case "records_removed":
          for (const id of e.ids) records.delete(id);
          break;
        case "records_cleared":
          records.clear();
          break;
        case "log":
          if (e.entry.seq > seenLog) logs.push(e.entry);
          break;
        case "status":
          status = e.status;
          break;
        case "flags":
          flags = e.flags;
          break;
      }
    }
    return {
      stats,
      status,
      flags,
      ...(records !== s.records ? withRecords(s, records) : {}),
      ...(logs !== s.logs ? { logs: logs.slice(-MAX_LOGS) } : {}),
    };
  });
}

function withRecords(s: AppState, records: Map<number, Summary>): Partial<AppState> {
  const order = [...records.keys()].sort((a, b) => a - b);
  return {
    records,
    order,
    selectedId: s.selectedId != null && records.has(s.selectedId) ? s.selectedId : null,
    session: order.some((id) => sessionKey(records.get(id)!) === s.session) ? s.session : null,
  };
}

function applySnapshot(snap: Snapshot) {
  seenSeq = snap.seq;
  seenLog = snap.logs.at(-1)?.seq ?? 0;
  useApp.setState((s) => ({
    phase: "ready",
    bootError: null,
    version: snap.version,
    platform: snap.platform,
    configPath: snap.config_path,
    envOverrides: snap.env_overrides,
    ultracodeText: snap.ultracode_text,
    flags: snap.flags,
    status: snap.status,
    ...(snap.config_rev > s.configRev ? { config: snap.config, configRev: snap.config_rev, ruleErrors: snap.rule_errors } : {}),
    notices: snap.notices,
    ...withRecords(s, new Map(snap.records.map((r) => [r.id, r]))),
    stats: snap.stats,
    logs: snap.logs,
  }));
}

export async function boot(): Promise<void> {
  if (!inTauri) {
    useApp.setState({ phase: "error", bootError: "no-tauri" });
    return;
  }
  useApp.setState({ phase: "loading", bootError: null });
  ready = false;
  queue = [];
  try {
    unlisten?.();
    unlisten = await onEngineEvent(enqueue);
    applySnapshot(await api.snapshot());
    ready = true;
    flush();
  } catch (e) {
    useApp.setState({ phase: "error", bootError: errorText(e) });
  }
}

export function setView(view: View) {
  useApp.setState({ view });
}

export function select(id: number | null) {
  useApp.setState({ selectedId: id });
}

export function openRecord(id: number, tab: DetailTab) {
  useApp.setState((s) => {
    const r = s.records.get(id);
    const session = r && s.session === sessionKey(r) ? s.session : null;
    return { view: "traffic", selectedId: id, detailTab: tab, session };
  });
}

export async function setFlags(change: Partial<Flags>): Promise<void> {
  try {
    useApp.setState({ flags: await api.setFlags(change) });
  } catch (e) {
    toastError(e);
  }
}

export async function applyProxy(listen: string, upstream: string): Promise<ProxyStatus> {
  const status = await api.applyProxy(listen, upstream);
  useApp.setState({ status });
  return status;
}

export async function dismissNotices(): Promise<void> {
  useApp.setState({ notices: [] });
  await api.dismissNotices();
}

export function showPrompt(place: Place | null) {
  useApp.setState({ detailTab: "prompts", promptFocus: place });
}

function sameThread(prev: Summary, cur: Summary): boolean {
  if (prev.kind !== cur.kind || prev.agent_id !== cur.agent_id) return false;
  if (cur.session_id ? prev.session_id !== cur.session_id : prev.cwd !== cur.cwd) return false;
  if (cur.kind !== "messages") return true;
  const continues = !isService(cur) || cur.purpose === "suggestion";
  return continues ? !isService(prev) : prev.purpose === cur.purpose;
}

export function compareWithPrevious(cur: Summary): boolean {
  const { records, order } = useApp.getState();
  const prev = order.findLast((id) => id < cur.id && sameThread(records.get(id)!, cur));
  if (prev == null) return false;
  useApp.setState({
    view: "compare",
    compareA: { id: prev, part: "forwarded" },
    compareB: { id: cur.id, part: "forwarded" },
  });
  return true;
}
