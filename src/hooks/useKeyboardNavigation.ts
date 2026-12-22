import { useEffect, type RefObject } from "react";

interface KeyboardNavigationOptions {
  active: boolean;
  itemCount: number;
  selectedIndex: number;
  inputRef: RefObject<HTMLInputElement | null>;
  onSelectIndex: (index: number) => void;
  onActivate: () => void;
  onEscape: () => void;
  /** True while the Quick Look preview is open. */
  quickLookOpen?: boolean;
  /** True when the selected result can open in Quick Look. */
  canPreviewSelected?: boolean;
  /** Open or close Quick Look (CTRL+SPACE). */
  onToggleQuickLook?: () => void;
  /** Close Quick Look only (ESC while it is open). */
  onCloseQuickLook?: () => void;
}

/**
 * Global keyboard behaviour for Lumen. Attached to the window so navigation
 * works while the search input owns focus, and so Ctrl+A still selects the
 * query even if focus was lost to the page chrome.
 *
 * Quick Look: CTRL+SPACE opens or closes the preview for the selected file or
 * folder and ESC closes it. Plain SPACE is never intercepted so the search
 * input can type multi-word queries. While the preview is open, arrow keys are
 * paused so the selection stays in sync with the preview; ENTER opens the file
 * normally.
 */
export function useKeyboardNavigation({
  active,
  itemCount,
  selectedIndex,
  inputRef,
  onSelectIndex,
  onActivate,
  onEscape,
  quickLookOpen = false,
  canPreviewSelected = false,
  onToggleQuickLook,
  onCloseQuickLook,
}: KeyboardNavigationOptions): void {
  useEffect(() => {
    if (!active) {
      return;
    }

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) {
        return;
      }

      // Never hijack keys while an IME composition is in progress.
      if (event.isComposing || event.keyCode === 229) {
        return;
      }

      const key = event.key;
      const target = event.target as HTMLElement | null;
      const onButton = target?.tagName === "BUTTON";

      if (key === "Escape") {
        event.preventDefault();
        if (quickLookOpen) {
          onCloseQuickLook?.();
        } else {
          onEscape();
        }
        return;
      }

      if (
        event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        key.toLowerCase() === "a"
      ) {
        event.preventDefault();
        const input = inputRef.current;
        if (input) {
          input.focus({ preventScroll: true });
          input.select();
        }
        return;
      }

      // CTRL+SPACE toggles Quick Look for the selected file or folder. It is
      // consumed only when Quick Look is open or a previewable result is
      // selected, so it never interferes with input methods or other shortcuts.
      if (
        event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        !event.shiftKey &&
        (event.code === "Space" || key === " ")
      ) {
        if (quickLookOpen) {
          event.preventDefault();
          if (!event.repeat) {
            onToggleQuickLook?.();
          }
          return;
        }
        if (canPreviewSelected) {
          event.preventDefault();
          if (!event.repeat) {
            onToggleQuickLook?.();
          }
          return;
        }
        return;
      }

      // Leave shortcut combinations to the browser/webview.
      if (event.altKey || event.ctrlKey || event.metaKey) {
        return;
      }

      // Plain SPACE is never intercepted here: the focused search input and
      // other controls keep their native space behaviour.

      if (key === "ArrowDown") {
        event.preventDefault();
        if (!quickLookOpen && itemCount > 0) {
          onSelectIndex((selectedIndex + 1) % itemCount);
        }
        return;
      }

      if (key === "ArrowUp") {
        event.preventDefault();
        if (!quickLookOpen && itemCount > 0) {
          onSelectIndex((selectedIndex - 1 + itemCount) % itemCount);
        }
        return;
      }

      if (key === "Enter") {
        // Buttons, if focused, keep their native activation.
        if (onButton) {
          return;
        }
        event.preventDefault();
        if (itemCount > 0) {
          onActivate();
        }
      }

      // BACKSPACE, text editing, Ctrl+arrow word jumps and all printable keys
      // are handled natively by the focused input.
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [
    active,
    itemCount,
    selectedIndex,
    inputRef,
    onSelectIndex,
    onActivate,
    onEscape,
    quickLookOpen,
    canPreviewSelected,
    onToggleQuickLook,
    onCloseQuickLook,
  ]);
}
