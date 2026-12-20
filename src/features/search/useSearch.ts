import { useEffect, useRef, useState } from "react";

import { searchLocal } from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import type { SearchResult } from "../../types";

interface SearchState {
  query: string;
  refreshKey: number;
  results: SearchResult[];
}

export interface LocalSearchState {
  /** Results that belong to the current normalized query. */
  localResults: SearchResult[];
  /** True while the backend request for the current query is running. */
  loading: boolean;
}

const DEBOUNCE_MS = 85;

/**
 * Debounced local search. Results from an older query are never shown for the
 * new query; web rows still update immediately in the UI.
 */
export function useLocalSearch(
  query: string,
  active: boolean,
  refreshKey: number,
  onError: (message: string) => void,
): LocalSearchState {
  const [state, setState] = useState<SearchState>({ query: "", refreshKey: -1, results: [] });
  const [loading, setLoading] = useState(false);
  const sequence = useRef(0);
  const errorRef = useRef(onError);
  errorRef.current = onError;

  useEffect(() => {
    const normalized = query.trim().replace(/\s+/g, " ");
    sequence.current += 1;
    const id = sequence.current;

    if (!normalized || !active || !isTauriRuntime()) {
      setState({ query: normalized, refreshKey, results: [] });
      setLoading(false);
      return;
    }

    // Keep previous rows marked stale (query mismatch hides them) and wait
    // for a short quiet period before asking SQLite.
    setLoading(false);
    const timer = window.setTimeout(() => {
      if (id !== sequence.current) {
        return;
      }
      setLoading(true);
      searchLocal(normalized)
        .then((results) => {
          if (id !== sequence.current) {
            return;
          }
          setState({ query: normalized, refreshKey, results });
        })
        .catch((error) => {
          console.error("Lumen: search_local failed", error);
          if (id === sequence.current) {
            setState({ query: normalized, refreshKey, results: [] });
            errorRef.current("Local search failed. Try again.");
          }
        })
        .finally(() => {
          if (id === sequence.current) {
            setLoading(false);
          }
        });
    }, DEBOUNCE_MS);

    return () => window.clearTimeout(timer);
  }, [query, active, refreshKey]);

  const normalized = query.trim().replace(/\s+/g, " ");
  return {
    localResults:
      state.query === normalized && state.refreshKey === refreshKey
        ? state.results
        : [],
    loading,
  };
}
