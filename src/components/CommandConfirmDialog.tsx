import { useEffect, useRef } from "react";

import { useI18n } from "../i18n";
import type { DisplayResult } from "../types";
import { AlertIcon } from "./icons";

interface CommandConfirmDialogProps {
  result: DisplayResult;
  busy: boolean;
  error: string | null;
  onRun: () => void;
  onCancel: () => void;
}

/**
 * Explicit confirmation for disruptive commands (shutdown, restart, sleep,
 * empty Recycle Bin). Focus starts on Cancel so Enter never runs the action.
 */
export function CommandConfirmDialog({
  result,
  busy,
  error,
  onRun,
  onCancel,
}: CommandConfirmDialogProps) {
  const { t } = useI18n();
  const cancelRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    cancelRef.current?.focus({ preventScroll: true });
  }, []);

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
        className="action-dialog action-dialog--danger"
        role="alertdialog"
        aria-modal="true"
        aria-label={t("command.confirmTitle")}
        data-command-confirm={result.smart?.command?.id ?? "command"}
      >
        <div className="action-dialog-heading">
          <span className="action-dialog-icon action-dialog-icon--danger">
            <AlertIcon className="h-4 w-4" />
          </span>
          <div className="action-dialog-title">{t("command.confirmTitle")}</div>
        </div>
        <div className="action-dialog-target">{result.title}</div>
        <div className="action-dialog-detail">{result.subtitle}</div>
        <div className="action-dialog-warning">{t("command.confirmBody")}</div>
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
            {t("command.cancel")}
          </button>
          <button
            type="button"
            className="dialog-button dialog-button--primary dialog-button--danger"
            disabled={busy}
            onClick={onRun}
          >
            {busy ? t("command.running") : t("command.run")}
          </button>
        </div>
      </div>
    </div>
  );
}
