import { useEffect, useRef, useState } from "react";

import { AlertIcon } from "../../components/icons";
import type { DisplayResult } from "../../types";

export type DialogMode = "rename" | "delete" | "deletePermanent";

interface ActionDialogProps {
  mode: DialogMode;
  result: DisplayResult;
  onCancel: () => void;
  /** Returns an error message, or null when the action succeeded. */
  onConfirm: (value: string) => Promise<string | null>;
}

const RESERVED_NAMES = new Set([
  "CON",
  "PRN",
  "AUX",
  "NUL",
  "COM1",
  "COM2",
  "COM3",
  "COM4",
  "COM5",
  "COM6",
  "COM7",
  "COM8",
  "COM9",
  "LPT1",
  "LPT2",
  "LPT3",
  "LPT4",
  "LPT5",
  "LPT6",
  "LPT7",
  "LPT8",
  "LPT9",
]);

/** Client-side check that mirrors Windows filename rules for clear feedback. */
export function validateWindowsFileName(name: string): string | null {
  if (!name) {
    return "The name cannot be empty.";
  }
  if (name === "." || name === "..") {
    return "That name is not valid.";
  }
  if (/[<>:"/\\|?*\u0000-\u001f]/.test(name)) {
    return 'A name cannot contain < > : " / \\ | ? * or control characters.';
  }
  if (name.endsWith(" ") || name.endsWith(".")) {
    return "A name cannot end with a space or a period.";
  }
  const base = name.split(".")[0].toUpperCase();
  if (RESERVED_NAMES.has(base)) {
    return `“${base}” is a reserved Windows name.`;
  }
  if (name.length > 255) {
    return "The name is too long.";
  }
  return null;
}

/** Small in-panel confirmation / rename dialog. */
export function ActionDialog({
  mode,
  result,
  onCancel,
  onConfirm,
}: ActionDialogProps) {
  const isRename = mode === "rename";
  const isPermanent = mode === "deletePermanent";
  const isFolder = result.kind === "folder";
  const isZip = result.kind === "file" && /\.zip$/i.test(result.title);
  const [value, setValue] = useState(result.title);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (isRename) {
      const input = inputRef.current;
      if (input) {
        input.focus({ preventScroll: true });
        const dot = result.title.lastIndexOf(".");
        input.setSelectionRange(0, dot > 0 ? dot : result.title.length);
      }
    } else {
      cancelRef.current?.focus({ preventScroll: true });
    }
  }, [isRename, result.title]);

  // Escape closes the dialog from anywhere, even when a failed request left
  // focus on the page instead of inside the dialog.
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      if (!busy) {
        onCancel();
      }
    };
    window.addEventListener("keydown", handleKeyDown, true);
    return () => window.removeEventListener("keydown", handleKeyDown, true);
  }, [busy, onCancel]);

  // After a failed action the input or button was disabled while busy and
  // lost focus. Put keyboard focus back inside the dialog.
  useEffect(() => {
    if (busy || !error) {
      return;
    }
    if (isRename) {
      const input = inputRef.current;
      if (input) {
        input.focus({ preventScroll: true });
        const end = input.value.length;
        input.setSelectionRange(end, end);
      }
    } else {
      cancelRef.current?.focus({ preventScroll: true });
    }
  }, [busy, error, isRename]);

  const dot = result.title.lastIndexOf(".");
  const extension =
    !isFolder && dot > 0 && dot < result.title.length - 1
      ? result.title.slice(dot)
      : "";

  /** Keep the original extension when the user types only a base name. */
  const resolveFinalName = (raw: string): string => {
    const trimmed = raw.trim();
    if (extension && trimmed && !trimmed.includes(".")) {
      return `${trimmed}${extension}`;
    }
    return trimmed;
  };

  const submit = async () => {
    if (busy) {
      return;
    }
    let finalName = "";
    if (isRename) {
      finalName = resolveFinalName(value);
      const validation = validateWindowsFileName(finalName);
      if (validation) {
        setError(validation);
        return;
      }
      if (finalName === result.title) {
        setError("The item already has that name.");
        return;
      }
    }
    setBusy(true);
    setError(null);
    try {
      const failure = await onConfirm(isRename ? finalName : "");
      if (failure) {
        setError(failure);
      }
    } catch (submitError) {
      console.error("Lumen: dialog action failed", submitError);
      setError("The action could not be completed.");
    } finally {
      setBusy(false);
    }
  };

  const title = isRename
    ? "Rename"
    : isPermanent
      ? "Delete permanently?"
      : "Move to Recycle Bin?";

  return (
    <div
      className="action-overlay absolute inset-0 z-30 flex items-center justify-center rounded-[20px] px-4"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) {
          onCancel();
        }
      }}
    >
      <div
        className={`action-dialog${isPermanent ? " action-dialog--danger" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
      >
        <div className="action-dialog-heading">
          {!isRename && (
            <span
              className={`action-dialog-icon${
                isPermanent ? " action-dialog-icon--danger" : ""
              }`}
            >
              <AlertIcon className="h-4 w-4" />
            </span>
          )}
          <div className="action-dialog-title">{title}</div>
        </div>
        {isRename ? (
          <>
            <div className="action-dialog-detail truncate" title={result.target}>
              {result.target}
            </div>
            <input
              ref={inputRef}
              className="action-dialog-input"
              value={value}
              disabled={busy}
              spellCheck={false}
              autoComplete="off"
              aria-label="New name"
              aria-invalid={Boolean(error)}
              onChange={(event) => {
                setValue(event.target.value);
                setError(null);
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  event.stopPropagation();
                  void submit();
                }
              }}
            />
            {extension && (
              <div className="action-dialog-hint">
                The extension {extension} is kept when you type a new name.
              </div>
            )}
          </>
        ) : (
          <>
            <div className="action-dialog-target">{result.title}</div>
            {isPermanent ? (
              <div className="action-dialog-warning">
                <div>
                  “{result.title}” will be deleted permanently. It will not go to
                  the Recycle Bin and cannot be restored.
                </div>
                {(isFolder || isZip) && (
                  <div className="action-dialog-warning-strong">
                    {isFolder
                      ? "Everything inside this folder will be deleted too."
                      : "Everything inside this archive will be deleted too."}
                  </div>
                )}
              </div>
            ) : (
              <div className="action-dialog-detail">
                “{result.title}”{isFolder ? " and everything inside it" : ""} will
                be moved to the Recycle Bin. You can restore it from there.
              </div>
            )}
          </>
        )}

        {error && (
          <div className="action-dialog-error" role="alert">
            {error}
          </div>
        )}

        <div className="action-dialog-buttons">
          <button
            ref={cancelRef}
            type="button"
            className="dialog-button"
            disabled={busy}
            onClick={onCancel}
          >
            Cancel
          </button>
          <button
            type="button"
            data-dialog-confirm={mode}
            className={`dialog-button dialog-button--primary${
              isPermanent ? " dialog-button--danger" : ""
            }`}
            disabled={busy}
            onClick={() => void submit()}
          >
            {busy
              ? "Working…"
              : isRename
                ? "Rename"
                : isPermanent
                  ? "Delete permanently"
                  : "Move to Recycle Bin"}
          </button>
        </div>
      </div>
    </div>
  );
}
