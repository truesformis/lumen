import { useEffect, type RefObject } from "react";

interface KeyboardNavigationOptions {
  active: boolean;
  itemCount: number;
  selectedIndex: number;
  inputRef: RefObject<HTMLInputElement | null>;
  onSelectIndex: (index: number) => void;
  onActivate: () => void;
  onEscape: () => void;
}

/**
 * Global keyboard behaviour for Lumen. Attached to the window so navigation
 * works while the search input owns focus, and so Ctrl+A still selects the
 * query even if focus was lost to the page chrome.
 */
export function useKeyboardNavigation({
  active,
  itemCount,
  selectedIndex,
  inputRef,
  onSelectIndex,
  onActivate,
  onEscape,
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

      if (key === "Escape") {
        event.preventDefault();
        onEscape();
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

      // Leave shortcut combinations to the browser/webview.
      if (event.altKey || event.ctrlKey || event.metaKey) {
        return;
      }

      if (key === "ArrowDown") {
        event.preventDefault();
        if (itemCount > 0) {
          onSelectIndex((selectedIndex + 1) % itemCount);
        }
        return;
      }

      if (key === "ArrowUp") {
        event.preventDefault();
        if (itemCount > 0) {
          onSelectIndex((selectedIndex - 1 + itemCount) % itemCount);
        }
        return;
      }

      if (key === "Enter") {
        // Buttons, if focused, keep their native activation.
        const target = event.target as HTMLElement | null;
        if (target?.tagName === "BUTTON") {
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
  ]);
}
