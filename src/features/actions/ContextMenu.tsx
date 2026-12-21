import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";

import type { DisplayResult } from "../../types";
import { ActionIcon } from "./ActionIcon";
import type { ActionId, ActionItem } from "./actionModel";

interface ContextMenuProps {
  result: DisplayResult;
  actions: ActionItem[];
  /** Pointer position relative to the Lumen panel. */
  x: number;
  y: number;
  shellRef: RefObject<HTMLDivElement | null>;
  onAction: (action: ActionId, result: DisplayResult) => void;
  onClose: (restoreFocus?: boolean) => void;
}

const EDGE = 8;

/** Right-click / More menu with clamped positioning and keyboard navigation. */
export function ContextMenu({
  result,
  actions,
  x,
  y,
  shellRef,
  onAction,
  onClose,
}: ContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ left: number; top: number } | null>(
    null,
  );
  const firstEnabled = actions.findIndex((action) => !action.disabled);
  const [activeIndex, setActiveIndex] = useState(firstEnabled >= 0 ? firstEnabled : 0);
  const activeIndexRef = useRef(activeIndex);
  activeIndexRef.current = activeIndex;
  const actionsRef = useRef(actions);
  actionsRef.current = actions;

  // Keep the highlighted item valid if availability arrives after opening
  // (for example app action availability fetched from the backend).
  useEffect(() => {
    const current = activeIndexRef.current;
    if (actions[current] && !actions[current].disabled) {
      return;
    }
    const next = actions.findIndex((action) => !action.disabled);
    setActiveIndex(next >= 0 ? next : 0);
  }, [actions]);

  useLayoutEffect(() => {
    const menu = menuRef.current;
    const shell = shellRef.current;
    if (!menu || !shell) {
      return;
    }
    const shellWidth = shell.clientWidth;
    const shellHeight = shell.clientHeight;
    const menuWidth = menu.offsetWidth;
    const menuHeight = menu.offsetHeight;
    let left = x - 6;
    let top = y + 4;
    if (left + menuWidth > shellWidth - EDGE) {
      left = Math.max(EDGE, x - menuWidth + 6);
    }
    if (left < EDGE) {
      left = EDGE;
    }
    if (top + menuHeight > shellHeight - EDGE) {
      top = Math.max(EDGE, y - menuHeight - 4);
    }
    if (top < EDGE) {
      top = EDGE;
    }
    setPosition((previous) =>
      previous && previous.left === left && previous.top === top
        ? previous
        : { left, top },
    );
  }, [actions, shellRef, x, y]);

  const enabledIndexes = actions
    .map((action, index) => (action.disabled ? -1 : index))
    .filter((index) => index >= 0);

  const move = (delta: number) => {
    if (enabledIndexes.length === 0) {
      return;
    }
    const current = enabledIndexes.indexOf(activeIndexRef.current);
    const next =
      (current + delta + enabledIndexes.length) % enabledIndexes.length;
    setActiveIndex(enabledIndexes[next]);
  };

  const execute = (index: number) => {
    const action = actionsRef.current[index];
    if (!action || action.disabled) {
      return;
    }
    const opensDialog =
      action.id === "rename" ||
      action.id === "delete" ||
      action.id === "deletePermanent";
    onClose(!opensDialog);
    onAction(action.id, result);
  };

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.keyCode === 229) {
        return;
      }
      const key = event.key;
      if (key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        onClose(true);
        return;
      }
      if (key === "Tab") {
        event.preventDefault();
        event.stopPropagation();
        onClose(true);
        return;
      }
      if (key === "ArrowDown") {
        event.preventDefault();
        event.stopPropagation();
        move(1);
        return;
      }
      if (key === "ArrowUp") {
        event.preventDefault();
        event.stopPropagation();
        move(-1);
        return;
      }
      if (key === "Home") {
        event.preventDefault();
        event.stopPropagation();
        if (enabledIndexes.length > 0) {
          setActiveIndex(enabledIndexes[0]);
        }
        return;
      }
      if (key === "End") {
        event.preventDefault();
        event.stopPropagation();
        if (enabledIndexes.length > 0) {
          setActiveIndex(enabledIndexes[enabledIndexes.length - 1]);
        }
        return;
      }
      if (key === "ArrowLeft" || key === "ArrowRight") {
        event.preventDefault();
        event.stopPropagation();
        onClose(true);
        return;
      }
      if (
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        (key === "Backspace" || key === "Delete" || key.length === 1)
      ) {
        // Typing / editing the query closes the menu and stays native.
        onClose(true);
        return;
      }
      if (key === "Enter") {
        event.preventDefault();
        event.stopPropagation();
        execute(activeIndexRef.current);
      }
    };
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [onClose, result]);

  useEffect(() => {
    const handlePointerDown = (event: PointerEvent) => {
      const menu = menuRef.current;
      if (menu && !menu.contains(event.target as Node)) {
        onClose(true);
      }
    };
    window.addEventListener("pointerdown", handlePointerDown, true);
    return () =>
      window.removeEventListener("pointerdown", handlePointerDown, true);
  }, [onClose]);

  useEffect(() => {
    const active = menuRef.current?.querySelector<HTMLElement>(
      ".context-menu-item.is-active",
    );
    active?.scrollIntoView({ block: "nearest" });
  }, [activeIndex, position]);

  return (
    <div
      ref={menuRef}
      className="context-menu absolute z-40"
      role="menu"
      aria-label={`Actions for ${result.title}`}
      data-context-menu="true"
      style={{
        left: position?.left ?? 0,
        top: position?.top ?? 0,
        visibility: position ? "visible" : "hidden",
      }}
      onContextMenu={(event) => event.preventDefault()}
    >
      <div className="context-menu-header">
        <span className="context-menu-target" title={result.target}>
          {result.title}
        </span>
        <span className="context-menu-kind">
          {result.kind === "application"
            ? "Application"
            : result.kind === "folder"
              ? "Folder"
              : result.meta || "File"}
        </span>
      </div>
      <div className="context-menu-divider" role="separator" />
      <div className="context-menu-list">
        {actions.map((action, index) => {
          const showSeparator = action.separatorBefore && index > 0;
          const active = index === activeIndex && !action.disabled;
          return (
            <div key={action.id}>
              {showSeparator && (
                <div className="context-menu-separator" role="separator" />
              )}
              <button
                type="button"
                role="menuitem"
                tabIndex={-1}
                disabled={action.disabled}
                aria-disabled={action.disabled}
                data-action={action.id}
                title={action.disabledReason}
                className={`context-menu-item${
                  active ? " is-active" : ""
                }${action.danger ? " context-menu-item--danger" : ""}`}
                onMouseDown={(event) => event.preventDefault()}
                onMouseEnter={() => {
                  if (!action.disabled) {
                    setActiveIndex(index);
                  }
                }}
                onClick={(event) => {
                  event.stopPropagation();
                  execute(index);
                }}
              >
                <span className="context-menu-icon">
                  <ActionIcon name={action.icon} className="h-[15px] w-[15px]" />
                </span>
                <span className="context-menu-label">{action.label}</span>
                {action.shortcut && (
                  <span className="context-menu-shortcut">{action.shortcut}</span>
                )}
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}
