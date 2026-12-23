import { useEffect, useState } from "react";
import { api, errorText } from "./api";
import type { Detail } from "./types";
import type { Loaded } from "./useLoaded";

const cache = new Map<number, { rev: number; detail: Detail | null }>();
const CACHE_SIZE = 24;

function remember(id: number, rev: number, detail: Detail | null) {
  cache.delete(id);
  cache.set(id, { rev, detail });
  while (cache.size > CACHE_SIZE) cache.delete(cache.keys().next().value!);
}

export function forgetDetails() {
  cache.clear();
}

export function useDetail(id: number, rev: number | undefined): Loaded<Detail> {
  const nothing = { id, value: null, loading: true, error: null };
  const [state, setState] = useState<Loaded<Detail> & { id: number }>(nothing);

  useEffect(() => {
    const hit = cache.get(id);
    if (hit && rev != null && hit.rev >= rev) {
      setState({ id, value: hit.detail, loading: false, error: null });
      return;
    }
    setState((s) => ({
      id,
      value: s.id === id ? s.value : (hit?.detail ?? null),
      loading: true,
      error: null,
    }));
    let cancelled = false;
    const timer = setTimeout(
      async () => {
        try {
          const d = await api.detail(id);
          if (cancelled) return;
          remember(id, d?.summary.rev ?? rev ?? 0, d);
          setState({ id, value: d, loading: false, error: null });
        } catch (e) {
          if (!cancelled) setState({ id, value: null, loading: false, error: errorText(e) });
        }
      },
      hit ? 0 : 60,
    );
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [id, rev]);

  return state.id === id ? state : nothing;
}
