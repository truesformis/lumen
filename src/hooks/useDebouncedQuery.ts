import { useEffect, useState } from "react";

/** Quiet period after the last keystroke before a search starts. */
export const SEARCH_DEBOUNCE_MS = 900;

export interface DebouncedQueryState {
  /** Query that should be searched; stays at the previous value while typing. */
  query: string;
  /** True while a new keystroke is waiting for the debounce timer. */
  pending: boolean;
}

/**
 * Debounce only the search execution, never the text input. The input keeps
 * its own live state; this hook returns the last query whose timer elapsed.
 * The timer restarts on every keystroke and an empty input clears at once.
 */
export function useDebouncedQuery(
  query: string,
  delayMs: number = SEARCH_DEBOUNCE_MS,
): DebouncedQueryState {
  const [debounced, setDebounced] = useState("");
  const empty = query.trim().length === 0;

  useEffect(() => {
    if (empty) {
      setDebounced("");
      return;
    }
    const timer = window.setTimeout(() => {
      setDebounced(query);
    }, delayMs);
    return () => window.clearTimeout(timer);
  }, [query, delayMs, empty]);

  if (empty) {
    return { query: "", pending: false };
  }
  return { query: debounced, pending: debounced !== query };
}
