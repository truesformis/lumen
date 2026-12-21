import { useEffect, useRef, useState } from "react";

import { webSearch } from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import { isWebWorthyQuery } from "../../services/searchService";
import type { WebSearchResponse } from "../../types";

const DEBOUNCE_MS = 480;

interface WebState {
  query: string;
  refreshKey: number;
  loading: boolean;
  response: WebSearchResponse | null;
}

export interface WebSearchState {
  loading: boolean;
  response: WebSearchResponse | null;
  /** True when the current query is eligible for a web lookup. */
  eligible: boolean;
}

/**
 * Live web search with debounce + backend cache. A request is sent only after
 * typing pauses, and the sequence counter ignores stale answers.
 */
export function useWebSearch(
  query: string,
  active: boolean,
  refreshKey: number,
): WebSearchState {
  const [state, setState] = useState<WebState>({
    query: "",
    refreshKey: -1,
    loading: false,
    response: null,
  });
  const sequence = useRef(0);
  const normalized = query.trim().replace(/\s+/g, " ");
  const eligible =
    active &&
    isTauriRuntime() &&
    normalized.length >= 2 &&
    isWebWorthyQuery(normalized);

  useEffect(() => {
    sequence.current += 1;
    const id = sequence.current;
    if (!eligible) {
      setState({ query: normalized, refreshKey, loading: false, response: null });
      return;
    }
    setState((previous) => ({
      query: normalized,
      refreshKey,
      loading: true,
      response:
        previous.query === normalized && previous.refreshKey === refreshKey
          ? previous.response
          : null,
    }));
    const timer = window.setTimeout(() => {
      if (id !== sequence.current) {
        return;
      }
      webSearch(normalized)
        .then((response) => {
          if (id === sequence.current) {
            setState({ query: normalized, refreshKey, loading: false, response });
          }
        })
        .catch((error) => {
          console.error("Lumen: web_search failed", error);
          if (id === sequence.current) {
            setState({
              query: normalized,
              refreshKey,
              loading: false,
              response: {
                status: "error",
                message: null,
                provider: "",
                providerLabel: "",
                results: [],
                fetchedAt: null,
                cached: false,
                language: "en",
              },
            });
          }
        });
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [normalized, eligible, refreshKey]);

  if (!eligible) {
    return { loading: false, response: null, eligible: false };
  }
  if (state.query !== normalized || state.refreshKey !== refreshKey) {
    return { loading: true, response: null, eligible: true };
  }
  return { loading: state.loading, response: state.response, eligible: true };
}
