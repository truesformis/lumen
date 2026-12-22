import { useEffect, useRef, useState } from "react";

import { extensionsSearch } from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import type { WebSearchResponse } from "../../types";

interface ExtensionState {
  query: string;
  results: WebSearchResponse["results"];
  loading: boolean;
}

export interface ExtensionSearchState {
  results: WebSearchResponse["results"];
  loading: boolean;
}

/**
 * Declarative extension search providers for an already debounced query. Only
 * extensions whose manifest trigger matches the query return results, so
 * ordinary searches stay empty.
 */
export function useExtensionSearch(
  query: string,
  active: boolean,
  locale: string,
): ExtensionSearchState {
  const [state, setState] = useState<ExtensionState>({
    query: "",
    results: [],
    loading: false,
  });
  const sequence = useRef(0);
  const normalized = query.trim().replace(/\s+/g, " ");

  useEffect(() => {
    sequence.current += 1;
    const id = sequence.current;
    if (!normalized || !active || !isTauriRuntime()) {
      setState({ query: normalized, results: [], loading: false });
      return;
    }
    setState((previous) => ({
      query: normalized,
      results: previous.query === normalized ? previous.results : [],
      loading: true,
    }));
    extensionsSearch(normalized, locale)
      .then((results) => {
        if (id === sequence.current) {
          setState({ query: normalized, results, loading: false });
        }
      })
      .catch((error) => {
        console.error("Lumen: extensions_search failed", error);
        if (id === sequence.current) {
          setState({ query: normalized, results: [], loading: false });
        }
      });
  }, [normalized, active, locale]);

  if (!normalized || !active) {
    return { results: [], loading: false };
  }
  const matches = state.query === normalized;
  return {
    results: matches ? state.results : [],
    loading: !matches || state.loading,
  };
}
