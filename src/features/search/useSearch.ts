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

/**
 * Local search for an already debounced query. The query passed by App only
 * changes after the typing pause, so SQLite is queried once per pause. A
 * sequence number drops late answers from an older query.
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
  const normalized = query.trim().replace(/\s+/g, " ");

  useEffect(() => {
    sequence.current += 1;
    const id = sequence.current;

    if (!normalized || !active || !isTauriRuntime()) {
      setState({ query: normalized, refreshKey, results: [] });
      setLoading(false);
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
  }, [normalized, active, refreshKey]);

  const matches = state.query === normalized && state.refreshKey === refreshKey;
  return {
    localResults: normalized && active && matches ? state.results : [],
    loading:
      normalized && active && isTauriRuntime() ? !matches || loading : false,
  };
}
