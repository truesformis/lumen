import { memo } from "react";

import type { DisplayResult } from "../../types";

export type ActionId =
  | "open"
  | "admin"
  | "reveal"
  | "copyPath"
  | "copyFile"
  | "rename"
  | "delete";

interface ActionBarProps {
  result: DisplayResult;
  busy: boolean;
  onAction: (action: ActionId, result: DisplayResult) => void;
}

interface ActionButton {
  id: ActionId;
  label: string;
  title: string;
  danger?: boolean;
}

/** Compact contextual action row for the selected result. */
export const ActionBar = memo(function ActionBar({
  result,
  busy,
  onAction,
}: ActionBarProps) {
  const isApp = result.kind === "application";
  // Packaged apps and protocol handlers have no file on disk, so the reveal
  // action is hidden unless the backend supplied a real path.
  const canRevealApp = Boolean(result.realPath);
  const buttons: ActionButton[] = isApp
    ? [
        { id: "open", label: "Open", title: "Open (Enter)" },
        ...(result.canElevate
          ? [{ id: "admin" as const, label: "Run as admin", title: "Open as administrator" }]
          : []),
        ...(canRevealApp
          ? [{ id: "reveal" as const, label: "Show in folder", title: "Open file location" }]
          : []),
      ]
    : [
        { id: "open", label: "Open", title: "Open (Enter)" },
        { id: "reveal", label: "Show in folder", title: "Open containing folder" },
        { id: "copyPath", label: "Copy path", title: "Copy full path" },
        { id: "copyFile", label: "Copy file", title: "Copy file to clipboard" },
        { id: "rename", label: "Rename", title: "Rename this item" },
        {
          id: "delete",
          label: "Delete",
          title: "Move to Recycle Bin",
          danger: true,
        },
      ];

  return (
    <div
      className="action-bar relative z-10 flex items-center gap-1 px-4 py-1.5"
      role="toolbar"
      aria-label={`Actions for ${result.title}`}
      onMouseDown={(event) => event.preventDefault()}
    >
      {buttons.map((button) => (
        <button
          key={button.id}
          type="button"
          tabIndex={-1}
          disabled={busy}
          data-action={button.id}
          title={button.title}
          className={`action-button${button.danger ? " action-button--danger" : ""}`}
          onClick={(event) => {
            event.stopPropagation();
            onAction(button.id, result);
          }}
        >
          {button.label}
        </button>
      ))}
      <span className="action-bar-kind ml-auto shrink-0 text-[10px] font-semibold uppercase tracking-[0.08em] text-[var(--text-tertiary)] opacity-70">
        {result.kind === "folder" ? "Folder" : result.kind === "application" ? "Application" : result.meta}
      </span>
    </div>
  );
});
