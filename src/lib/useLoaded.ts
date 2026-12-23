import { useEffect, useState } from "react";
import { errorText } from "./api";

export interface Loaded<V> {
  value: V | null;
  error: string | null;
  loading: boolean;
}

export function useLoaded<V>(load: () => Promise<V> | null, deps: unknown[]): Loaded<V> {
  const [state, setState] = useState<Loaded<V>>({ value: null, error: null, loading: true });
  useEffect(() => {
    let current = true;
    const asked = load();
    if (!asked) return;
    setState((s) => ({ ...s, loading: true }));
    asked.then(
      (value) => current && setState({ value, error: null, loading: false }),
      (e) => current && setState({ value: null, error: errorText(e), loading: false }),
    );
    return () => {
      current = false;
    };
  }, deps);
  return state;
}
