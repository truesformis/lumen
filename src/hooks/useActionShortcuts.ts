import { useEffect, type RefObject } from "react";

import type { ActionId } from "../features/actions/actionModel";
import type { DisplayResult } from "../types";

interface ActionShortcutsOptions {
  active: boolean;
  selected: DisplayResult | null;
  inputRef: RefObject<HTMLInputElement | null>;
  clipboardHasFiles: boolean;
  appCanCopyExecutablePath: boolean;
  appCanShowProperties: boolean;
  onAction: (action: ActionId, result: DisplayResult) => void;
}

/**
 * Context-aware action shortcuts. Registered as a capture listener so it runs
 * before the search navigation hook and can leave text editing untouched.
 */
export function useActionShortcuts({
  active,
  selected,
  inputRef,
  clipboardHasFiles,
  appCanCopyExecutablePath,
  appCanShowProperties,
  onAction,
}: ActionShortcutsOptions): void {
  useEffect(() => {
    if (!active) {
      return;
    }

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.keyCode === 229) {
        return;
      }
      const result = selected;
      if (!result || result.kind === "web" || result.kind === "smart") {
        return;
      }

      const key = event.key;
      const lower = key.toLowerCase();
      const input = inputRef.current;
      const target = event.target as HTMLElement | null;
      const editingElsewhere =
        Boolean(target?.closest("input, textarea, [contenteditable='true']")) &&
        target !== input;
      if (editingElsewhere) {
        return;
      }

      const inputFocused = Boolean(input && target === input);
      const selectionStart = input?.selectionStart ?? 0;
      const selectionEnd = input?.selectionEnd ?? 0;
      const hasTextSelection = inputFocused && selectionStart !== selectionEnd;
      const caretAtEnd = selectionStart === selectionEnd && selectionEnd === input?.value.length;
      // Delete / Shift+Delete stay native while editing inside the query, but
      // at the end of the query they act on the selected result (where native
      // Delete would otherwise do nothing).
      const canUseDeleteKey = !inputFocused || caretAtEnd;
      const isApp = result.kind === "application";

      const run = (action: ActionId) => {
        event.preventDefault();
        event.stopPropagation();
        onAction(action, result);
      };

      // Ctrl+Shift+C / Ctrl+Shift+P first (Ctrl combinations below ignore them).
      if (event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey) {
        if (lower === "c") {
          if (isApp) {
            if (appCanCopyExecutablePath) {
              run("copyExecutablePath");
            }
          } else {
            run("copyPath");
          }
          return;
        }
        if (lower === "p") {
          if (isApp) {
            if (appCanShowProperties) {
              run("appProperties");
            }
          } else {
            run("properties");
          }
          return;
        }
      }

      if (event.altKey && !event.metaKey && key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        if (isApp) {
          if (appCanShowProperties) {
            onAction("appProperties", result);
          }
        } else {
          onAction("properties", result);
        }
        return;
      }

      if (!event.altKey && !event.ctrlKey && !event.metaKey) {
        if (key === "F2") {
          if (!isApp) {
            run("rename");
          }
          return;
        }
        if (key === "Delete") {
          if (!isApp && canUseDeleteKey) {
            run(event.shiftKey ? "deletePermanent" : "delete");
          }
          return;
        }
      }

      if (event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey) {
        if (isApp) {
          return;
        }
        if (lower === "c") {
          if (hasTextSelection) {
            return;
          }
          run("copy");
          return;
        }
        if (lower === "x") {
          if (hasTextSelection) {
            return;
          }
          run("cut");
          return;
        }
        if (lower === "v") {
          if (!clipboardHasFiles) {
            return;
          }
          run("paste");
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [
    active,
    selected,
    inputRef,
    clipboardHasFiles,
    appCanCopyExecutablePath,
    appCanShowProperties,
    onAction,
  ]);
}
