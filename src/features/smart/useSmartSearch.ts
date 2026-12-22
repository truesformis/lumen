import { useEffect, useRef, useState } from "react";

import { smartQuery } from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import type { SmartResultBackend } from "../../types";

interface SmartState {
  query: string;
  refreshKey: number;
  results: SmartResultBackend[];
  loading: boolean;
}

export interface SmartSearchState {
  results: SmartResultBackend[];
  loading: boolean;
}

/**
 * Local-only smart parsing (calculator, units, currency) for an already
 * debounced query. The sequence counter drops out-of-order answers. When the
 * refresh key changes (for example after exchange rates update) the query is
 * repeated for the same debounced text.
 */
export function useSmartSearch(
  query: string,
  active: boolean,
  refreshKey: number,
  locale: string,
): SmartSearchState {
  const [state, setState] = useState<SmartState>({
    query: "",
    refreshKey: -1,
    results: [],
    loading: false,
  });
  const sequence = useRef(0);
  const normalized = query.trim().replace(/\s+/g, " ");

  useEffect(() => {
    sequence.current += 1;
    const id = sequence.current;
    if (!normalized || !active || !isTauriRuntime()) {
      setState({ query: normalized, refreshKey, results: [], loading: false });
      return;
    }
    setState((previous) => ({
      query: normalized,
      refreshKey,
      results:
        previous.query === normalized && previous.refreshKey === refreshKey
          ? previous.results
          : [],
      loading: true,
    }));
    smartQuery(normalized, locale)
      .then((results) => {
        if (id === sequence.current) {
          setState({ query: normalized, refreshKey, results, loading: false });
        }
      })
      .catch((error) => {
        console.error("Lumen: smart_query failed", error);
        if (id === sequence.current) {
          setState({ query: normalized, refreshKey, results: [], loading: false });
        }
      });
  }, [normalized, active, refreshKey, locale]);

  if (!normalized || !active) {
    return { results: [], loading: false };
  }
  const matches = state.query === normalized && state.refreshKey === refreshKey;
  return {
    results: matches ? state.results : [],
    loading: !matches || state.loading,
  };
}
