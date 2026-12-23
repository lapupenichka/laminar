import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { create } from "zustand";
import { errorText } from "./api";

type ToastKind = "info" | "success" | "error";

interface Toast {
  id: number;
  kind: ToastKind;
  text: string;
}

export const useToasts = create<{ toasts: Toast[] }>(() => ({ toasts: [] }));

let next = 1;

export function toast(text: string, kind: ToastKind = "info", ms = kind === "error" ? 6000 : 2600) {
  const id = next++;
  useToasts.setState((s) => ({ toasts: [...s.toasts.filter((t) => t.text !== text).slice(-3), { id, kind, text }] }));
  setTimeout(() => dismissToast(id), ms);
}

export function dismissToast(id: number) {
  useToasts.setState((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) }));
}

export function toastError(e: unknown) {
  toast(errorText(e), "error");
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await writeText(text);
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

export async function copyWithToast(text: string, note: string, ms?: number) {
  if (await copyText(text)) toast(note, "success", ms);
}

export interface ConfirmRequest {
  title: string;
  body?: string;
  confirm: string;
  danger?: boolean;
  resolve: (ok: boolean) => void;
}

export const useConfirm = create<{ req: ConfirmRequest | null }>(() => ({ req: null }));

export function ask(opts: Omit<ConfirmRequest, "resolve">): Promise<boolean> {
  return new Promise((resolve) => {
    answer(false);
    useConfirm.setState({ req: { ...opts, resolve } });
  });
}

export function answer(ok: boolean) {
  const { req } = useConfirm.getState();
  useConfirm.setState({ req: null });
  req?.resolve(ok);
}
