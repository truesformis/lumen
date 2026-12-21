import type { AppActionInfo, DisplayResult } from "../../types";

export type ActionId =
  | "open"
  | "openWith"
  | "reveal"
  | "containingFolder"
  | "terminal"
  | "copy"
  | "cut"
  | "paste"
  | "duplicate"
  | "rename"
  | "shortcut"
  | "compress"
  | "extract"
  | "copyPath"
  | "copyFilename"
  | "properties"
  | "delete"
  | "deletePermanent"
  | "admin"
  | "copyExecutablePath"
  | "appProperties";

export type ActionIconName =
  | "open"
  | "openWith"
  | "reveal"
  | "folder"
  | "terminal"
  | "copy"
  | "cut"
  | "paste"
  | "duplicate"
  | "rename"
  | "shortcut"
  | "compress"
  | "extract"
  | "copyPath"
  | "copyFilename"
  | "properties"
  | "delete"
  | "deletePermanent"
  | "launch"
  | "admin"
  | "executable";

export interface ActionItem {
  id: ActionId;
  label: string;
  icon: ActionIconName;
  shortcut?: string;
  disabled?: boolean;
  disabledReason?: string;
  danger?: boolean;
  separatorBefore?: boolean;
}

interface BuildActionsInput {
  result: DisplayResult;
  appActions: AppActionInfo | null;
  clipboardHasFiles: boolean;
}

export function isZipResult(result: DisplayResult): boolean {
  if (result.kind !== "file") {
    return false;
  }
  const source = (result.realPath ?? result.target ?? result.title).toLowerCase();
  return source.endsWith(".zip");
}

/** Build the context-aware action list used by the context menu and action bar. */
export function buildActions({
  result,
  appActions,
  clipboardHasFiles,
}: BuildActionsInput): ActionItem[] {
  if (result.kind === "application") {
    const actions: ActionItem[] = [
      {
        id: "open",
        label: "Launch",
        icon: "launch",
        shortcut: "Enter",
      },
    ];
    if (result.canElevate) {
      actions.push({
        id: "admin",
        label: "Run as administrator",
        icon: "admin",
      });
    }
    if (appActions?.canReveal) {
      actions.push({
        id: "reveal",
        label: "Open file location",
        icon: "reveal",
        separatorBefore: true,
      });
    }
    if (appActions?.canCopyExecutablePath) {
      actions.push({
        id: "copyExecutablePath",
        label: "Copy executable path",
        icon: "executable",
        shortcut: "Ctrl+Shift+C",
        separatorBefore: !appActions?.canReveal,
      });
    }
    if (appActions?.canShowProperties) {
      actions.push({
        id: "appProperties",
        label: "Properties",
        icon: "properties",
        shortcut: "Alt+Enter",
        separatorBefore: !appActions?.canReveal && !appActions?.canCopyExecutablePath,
      });
    }
    return actions;
  }

  if (result.kind === "web" || result.kind === "smart") {
    return [];
  }

  const isFolder = result.kind === "folder";
  const isZip = isZipResult(result);
  const pasteDisabled = !clipboardHasFiles;

  return [
    { id: "open", label: "Open", icon: "open", shortcut: "Enter" },
    ...(!isFolder
      ? [{ id: "openWith" as const, label: "Open with…", icon: "openWith" as const }]
      : []),
    { id: "reveal", label: "Show in folder", icon: "reveal" },
    {
      id: "containingFolder",
      label: "Open containing folder",
      icon: "folder",
    },
    {
      id: "terminal",
      label: isFolder ? "Open terminal here" : "Open terminal in containing folder",
      icon: "terminal",
    },
    {
      id: "copy",
      label: "Copy",
      icon: "copy",
      shortcut: "Ctrl+C",
      separatorBefore: true,
    },
    { id: "cut", label: "Cut", icon: "cut", shortcut: "Ctrl+X" },
    {
      id: "paste",
      label: "Paste",
      icon: "paste",
      shortcut: "Ctrl+V",
      disabled: pasteDisabled,
      disabledReason: pasteDisabled ? "The clipboard has no files." : undefined,
    },
    { id: "duplicate", label: "Duplicate", icon: "duplicate" },
    { id: "rename", label: "Rename", icon: "rename", shortcut: "F2" },
    { id: "shortcut", label: "Create shortcut", icon: "shortcut" },
    {
      id: "compress",
      label: "Compress to ZIP",
      icon: "compress",
      separatorBefore: true,
    },
    ...(!isFolder
      ? [
          {
            id: "extract" as const,
            label: "Extract ZIP",
            icon: "extract" as const,
            disabled: !isZip,
            disabledReason: !isZip ? "Only ZIP archives can be extracted." : undefined,
          },
        ]
      : []),
    {
      id: "copyPath",
      label: "Copy full path",
      icon: "copyPath",
      shortcut: "Ctrl+Shift+C",
      separatorBefore: true,
    },
    {
      id: "copyFilename",
      label: "Copy filename",
      icon: "copyFilename",
    },
    {
      id: "properties",
      label: "Properties",
      icon: "properties",
      shortcut: "Alt+Enter",
      separatorBefore: true,
    },
    {
      id: "delete",
      label: "Delete to Recycle Bin",
      icon: "delete",
      shortcut: "Delete",
      danger: true,
    },
    {
      id: "deletePermanent",
      label: "Delete permanently",
      icon: "deletePermanent",
      shortcut: "Shift+Delete",
      danger: true,
    },
  ];
}
