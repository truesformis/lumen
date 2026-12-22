import { memo } from "react";

import type { AppActionInfo, DisplayResult } from "../../types";
import { ActionIcon } from "./ActionIcon";
import { buildActions, type ActionId, type ActionItem } from "./actionModel";

interface ActionBarProps {
  result: DisplayResult;
  appActions: AppActionInfo | null;
  clipboardHasFiles: boolean;
  busy: boolean;
  busyLabel: string | null;
  onAction: (action: ActionId, result: DisplayResult) => void;
  onMore: (point: { x: number; y: number }, result: DisplayResult) => void;
}

/** Compact contextual action row for the selected result. */
export const ActionBar = memo(function ActionBar({
  result,
  appActions,
  clipboardHasFiles,
  busy,
  busyLabel,
  onAction,
  onMore,
}: ActionBarProps) {
  const actions = buildActions({ result, appActions, clipboardHasFiles });
  const byId = new Map(actions.map((action) => [action.id, action]));
  const isApp = result.kind === "application";
  const quickIds: ActionId[] = isApp
    ? [
        "open",
        ...(result.canElevate ? (["admin"] as ActionId[]) : []),
        ...(appActions?.canReveal ? (["reveal"] as ActionId[]) : []),
      ]
    : ["open", "copy", "copyPath", "rename", "delete"];
  // Web and smart results only get the actions that work for them.
  const quickActions = (
    result.kind === "web" || result.kind === "smart"
      ? [{ id: "open", label: "Open", icon: "open", shortcut: "Enter" } as ActionItem]
      : quickIds.map((id) => byId.get(id)).filter((action): action is ActionItem => Boolean(action))
  );

  return (
    <div
      className="action-bar relative z-10 flex items-center gap-1 px-4 py-1.5"
      role="toolbar"
      aria-label={`Actions for ${result.title}`}
      onMouseDown={(event) => event.preventDefault()}
    >
      {quickActions.map((action) => (
        <button
          key={action.id}
          type="button"
          tabIndex={-1}
          disabled={busy}
          data-action={action.id}
          title={
            action.disabled
              ? action.disabledReason
              : action.shortcut
                ? `${action.label} (${action.shortcut})`
                : action.label
          }
          className={`action-button action-button--icon${
            action.danger ? " action-button--danger" : ""
          }`}
          onClick={(event) => {
            event.stopPropagation();
            onAction(action.id, result);
          }}
        >
          <ActionIcon name={action.icon} className="h-[13px] w-[13px]" />
          <span>{action.label}</span>
        </button>
      ))}
      <button
        type="button"
        tabIndex={-1}
        disabled={busy}
        data-action="more"
        aria-haspopup="menu"
        title="More actions"
        className="action-button action-button--icon action-button--more"
        onClick={(event) => {
          event.stopPropagation();
          const shell = event.currentTarget.closest<HTMLElement>(".lumen-panel");
          if (!shell) {
            return;
          }
          const buttonRect = event.currentTarget.getBoundingClientRect();
          const shellRect = shell.getBoundingClientRect();
          onMore(
            {
              x: buttonRect.right - shellRect.left,
              y: buttonRect.top - shellRect.top,
            },
            result,
          );
        }}
      >
        <span className="action-more-dots" aria-hidden="true">
          •••
        </span>
        <span>More</span>
      </button>
      {busy && busyLabel ? (
        <span className="action-bar-busy ml-auto flex shrink-0 items-center gap-1.5 text-[10.5px] font-medium text-[var(--text-secondary)]">
          <span className="lumen-spinner" aria-hidden="true" />
          {busyLabel}
        </span>
      ) : (
        <span className="action-bar-kind ml-auto shrink-0 text-[10px] font-semibold uppercase tracking-[0.08em] text-[var(--text-tertiary)] opacity-70">
          {result.kind === "folder"
            ? "Folder"
            : result.kind === "application"
              ? "Application"
              : result.meta}
        </span>
      )}
    </div>
  );
});
