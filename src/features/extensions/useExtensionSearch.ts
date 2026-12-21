import { useEffect, useRef, useState } from "react";

import { extensionsSearch } from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import type { WebSearchResponse } from "../../types";

const DEBOUNCE_MS = 220;

interface ExtensionState {
  query: string;
  results: WebSearchResponse["results"];
}

/**
 * Declarative extension search providers. Only extensions whose manifest
 * trigger matches the query return results, so ordinary searches stay empty.
 */
export function useExtensionSearch(
  query: string,
  active: boolean,
  locale: string,
): WebSearchResponse["results"] {
  const [state, setState] = useState<ExtensionState>({ query: "", results: [] });
  const sequence = useRef(0);
  const normalized = query.trim().replace(/\s+/g, " ");

  useEffect(() => {
    sequence.current += 1;
    const id = sequence.current;
    if (!normalized || !active || !isTauriRuntime()) {
      setState({ query: normalized, results: [] });
      return;
    }
    const timer = window.setTimeout(() => {
      if (id !== sequence.current) {
        return;
      }
      extensionsSearch(normalized, locale)
        .then((results) => {
          if (id === sequence.current) {
            setState({ query: normalized, results });
          }
        })
        .catch((error) => {
          console.error("Lumen: extensions_search failed", error);
          if (id === sequence.current) {
            setState({ query: normalized, results: [] });
          }
        });
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [normalized, active, locale]);

  if (!normalized || !active) {
    return [];
  }
  return state.query === normalized ? state.results : [];
}
