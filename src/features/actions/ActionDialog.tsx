import { useEffect, useRef, useState } from "react";

import type { DisplayResult } from "../../types";

interface ActionDialogProps {
  mode: "rename" | "delete";
  result: DisplayResult;
  onCancel: () => void;
  /** Returns an error message, or null when the action succeeded. */
  onConfirm: (value: string) => Promise<string | null>;
}

/** Small in-panel confirmation / rename dialog. */
export function ActionDialog({
  mode,
  result,
  onCancel,
  onConfirm,
}: ActionDialogProps) {
  const [value, setValue] = useState(result.title);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (mode === "rename") {
      const input = inputRef.current;
      if (input) {
        input.focus({ preventScroll: true });
        const dot = result.title.lastIndexOf(".");
        input.setSelectionRange(0, dot > 0 ? dot : result.title.length);
      }
    } else {
      cancelRef.current?.focus({ preventScroll: true });
    }
  }, [mode, result.title]);

  const submit = async () => {
    if (busy) {
      return;
    }
    if (mode === "rename" && !value.trim()) {
      setError("The name cannot be empty.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const failure = await onConfirm(mode === "rename" ? value : "");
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

  return (
    <div
      className="action-overlay absolute inset-0 z-30 flex items-center justify-center rounded-[20px] px-4"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !busy) {
          onCancel();
        }
      }}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          if (!busy) {
            onCancel();
          }
        } else if (event.key === "Enter" && mode === "delete" && event.target === cancelRef.current) {
          // Native button activation handles Enter on buttons.
          return;
        }
      }}
    >
      <div
        className="action-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={mode === "rename" ? "Rename item" : "Delete item"}
      >
        <div className="action-dialog-title">
          {mode === "rename" ? "Rename" : "Move to Recycle Bin?"}
        </div>
        {mode === "rename" ? (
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
          </>
        ) : (
          <div className="action-dialog-detail">
            “{result.title}” will be moved to the Recycle Bin. You can restore it
            from there.
          </div>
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
            className={`dialog-button dialog-button--primary${
              mode === "delete" ? " dialog-button--danger" : ""
            }`}
            disabled={busy}
            onClick={() => void submit()}
          >
            {busy ? "Working…" : mode === "rename" ? "Rename" : "Delete"}
          </button>
        </div>
      </div>
    </div>
  );
}
