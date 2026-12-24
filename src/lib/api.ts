import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  Agent,
  AgentsInfo,
  Comparison,
  Config,
  Detail,
  DiffOptions,
  DryRun,
  EditOutcome,
  EditRequest,
  EngineEvent,
  ExportPart,
  Flags,
  Part,
  Preset,
  PromptsView,
  ProxyStatus,
  SaveOutcome,
  Snapshot,
} from "./types";

export const inTauri = "__TAURI_INTERNALS__" in window;

export function errorText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

export const api = {
  snapshot: () => invoke<Snapshot>("get_snapshot"),
  setFlags: (change: Partial<Flags>) => invoke<Flags>("set_flags", { change }),
  detail: (id: number) => invoke<Detail | null>("get_detail", { id }),
  prompts: (id: number) => invoke<PromptsView>("get_prompts", { id }),
  editPrompt: (edit: EditRequest) => invoke<EditOutcome>("edit_prompt", { edit }),
  clear: () => invoke<void>("clear_records"),
  saveConfig: (base: number, config: Config) => invoke<SaveOutcome>("save_config", { base, config }),
  applyProxy: (listen: string, upstream: string) => invoke<ProxyStatus>("apply_proxy", { listen, upstream }),
  compare: (a: [number, Part], b: [number, Part], options: DiffOptions) =>
    invoke<Comparison>("compare", { a, b, options }),
  dryRun: (id: number, preset: number | null, ultracode: boolean, options: DiffOptions) =>
    invoke<DryRun>("dry_run", { id, preset, ultracode, options }),
  dismissNotices: () => invoke<void>("dismiss_notices"),
  exportRecord: (id: number, part: ExportPart) => invoke<string | null>("export", { id, part }),
  exportPreset: (preset: Preset) => invoke<string | null>("export_preset", { preset }),
  personalIn: (preset: Preset) => invoke<string[]>("personal_in", { preset }),
  readPresets: (text: string) => invoke<Preset[]>("read_presets", { text }),
  readPresetFile: (path: string) => invoke<Preset[]>("read_preset_file", { path }),
  revealConfig: () => invoke<void>("reveal_config"),
  agents: () => invoke<AgentsInfo>("get_agents"),
  setSkill: (agent: Agent, installed: boolean) => invoke<AgentsInfo>("set_skill", { agent, installed }),
  setEditsName: (name: string) => invoke<void>("set_edits_name", { name }),
};

export function onEngineEvent(cb: (e: EngineEvent) => void): Promise<UnlistenFn> {
  return listen<EngineEvent>("laminar:event", (ev) => cb(ev.payload));
}
