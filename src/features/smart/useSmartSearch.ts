import { useEffect, useRef, useState } from "react";

import { smartQuery } from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import type { SmartResultBackend } from "../../types";

const DEBOUNCE_MS = 70;

interface SmartState {
  query: string;
  results: SmartResultBackend[];
}

/**
 * Local-only smart parsing (calculator, units, currency). The backend is
 * deterministic and fast; a small debounce merges fast keystrokes and the
 * sequence counter drops out-of-order answers. When the refresh key changes
 * (for example after exchange rates update) the previous answer stays visible
 * until the new answer arrives.
 */
export function useSmartSearch(
  query: string,
  active: boolean,
  refreshKey: number,
  locale: string,
): SmartResultBackend[] {
  const [state, setState] = useState<SmartState>({ query: "", results: [] });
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
      smartQuery(normalized, locale)
        .then((results) => {
          if (id === sequence.current) {
            setState({ query: normalized, results });
          }
        })
        .catch((error) => {
          console.error("Lumen: smart_query failed", error);
          if (id === sequence.current) {
            setState({ query: normalized, results: [] });
          }
        });
    }, DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [normalized, active, refreshKey, locale]);

  if (!normalized || !active) {
    return [];
  }
  return state.query === normalized ? state.results : [];
}
