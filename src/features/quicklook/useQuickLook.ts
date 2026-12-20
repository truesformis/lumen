import { useCallback, useRef, useState } from "react";

import type {
  DisplayResult,
  QuickLookError,
  QuickLookPreview,
} from "../../types";
import {
  fetchQuickLookPreview,
  normalizeQuickLookError,
} from "./quicklookService";

export type QuickLookState =
  | { status: "loading"; target: DisplayResult }
  | { status: "ready"; target: DisplayResult; preview: QuickLookPreview }
  | { status: "error"; target: DisplayResult; error: QuickLookError };

/** Only indexed files and folders can be previewed (not apps or web rows). */
export function canPreviewResult(
  result: DisplayResult | null | undefined,
): result is DisplayResult {
  if (!result) {
    return false;
  }
  if (result.kind !== "file" && result.kind !== "folder") {
    return false;
  }
  return Boolean(result.realPath ?? result.target);
}

/**
 * Quick Look state. Each request gets a sequence number so slow responses for
 * an earlier item can never replace a newer preview.
 */
export function useQuickLook() {
  const [state, setState] = useState<QuickLookState | null>(null);
  const sequence = useRef(0);

  const close = useCallback(() => {
    sequence.current += 1;
    setState(null);
  }, []);

  const open = useCallback((target: DisplayResult) => {
    const path = target.realPath ?? target.target;
    if (!path) {
      return;
    }
    sequence.current += 1;
    const id = sequence.current;
    setState({ status: "loading", target });
    fetchQuickLookPreview(path)
      .then((preview) => {
        if (sequence.current !== id) {
          return;
        }
        setState({ status: "ready", target, preview });
      })
      .catch((error: unknown) => {
        if (sequence.current !== id) {
          return;
        }
        setState({
          status: "error",
          target,
          error: normalizeQuickLookError(error),
        });
      });
  }, []);

  return { state, open, close, isOpen: state !== null };
}
