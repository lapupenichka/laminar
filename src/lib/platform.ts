const ua = `${navigator.platform} ${navigator.userAgent}`;

export const isMac = /Mac|iPhone|iPad/.test(ua);
export const isWindows = /Win/.test(ua);

export function shortcut(key: string): string {
  return isMac ? `⌘${key}` : `Ctrl+${key}`;
}

export function hasMod(e: { metaKey: boolean; ctrlKey: boolean }): boolean {
  return isMac ? e.metaKey : e.ctrlKey;
}

export function keyOf(e: { key: string; code: string }): string {
  if (e.key.length > 1) return e.key;
  if (e.key > "\x7f") {
    if (e.code === "Comma") return ",";
    if (e.code.startsWith("Key")) return e.code.slice(3).toLowerCase();
  }
  return e.key.toLowerCase();
}
