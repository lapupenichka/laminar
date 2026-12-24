import type { T } from "../i18n";
import { api, errorText } from "./api";
import { editDraft, useDraft } from "./draft";
import { fmtBytes } from "./format";
import { addPreset } from "./merge";
import { setView } from "./store";
import { decode } from "./text";
import { ask, toast, toastError } from "./toast";
import type { Preset } from "./types";

const MAX_BYTES = 16 * 1024 * 1024;

type Dropped = File | string;

const nameOf = (file: Dropped) => (typeof file === "string" ? file.split("/").at(-1)! : file.name);

async function presetsIn(file: Dropped): Promise<Preset[]> {
  if (typeof file === "string") return api.readPresetFile(file);
  if (file.size > MAX_BYTES) throw new Error(fmtBytes(file.size));
  return api.readPresets(decode(await file.arrayBuffer()));
}

export async function importPresets(files: Dropped[], t: T) {
  const presets: Preset[] = [];
  for (const file of files) {
    try {
      presets.push(...(await presetsIn(file)));
    } catch (e) {
      toast(t("rules.importFailed", { file: nameOf(file), error: errorText(e) }), "error");
    }
  }
  if (!presets.length) return;
  const added: string[] = [];
  const there: string[] = [];
  let first: number | undefined;
  editDraft((d) => {
    for (const p of presets) {
      const { id, added: fresh } = addPreset(d, p);
      first ??= id;
      (fresh ? added : there).push(d.presets.find((x) => x.id === id)!.name || t("rules.untitled"));
    }
  });
  useDraft.setState({ sel: { kind: "preset", id: first! } });
  setView("rules");
  if (there.length) toast(t("rules.alreadyThere", { names: there.join(", ") }));
  if (added.length) toast(t("rules.imported", { names: added.join(", ") }), "success", 8000);
}

export async function exportPreset(preset: Preset, t: T) {
  try {
    const found = await api.personalIn(preset);
    if (found.length) {
      const body = t("rules.personalBody", { found: found.join(", ") });
      if (!(await ask({ title: t("rules.personalTitle"), body, confirm: t("rules.export") }))) return;
    }
    const path = await api.exportPreset(preset);
    if (path) toast(t("detail.exported", { path }), "success");
  } catch (e) {
    toastError(e);
  }
}
