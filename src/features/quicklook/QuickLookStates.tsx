import { ResultIcon } from "../../components/ResultIcon";
import type { DisplayResult, QuickLookError } from "../../types";

export function QuickLookLoading({ target }: { target: DisplayResult }) {
  return (
    <div className="ql-stage ql-center-stage" role="status" aria-live="polite">
      <div className="ql-loading">
        <span className="lumen-spinner ql-spinner" aria-hidden="true" />
        <span className="ql-loading-title">Preparing preview…</span>
        <span className="ql-loading-sub">{target.meta || target.title}</span>
      </div>
    </div>
  );
}

const NO_ACTION_CODES = new Set([
  "not_found",
  "forbidden",
  "cancelled",
  "unavailable",
]);

export function QuickLookErrorState({
  target,
  error,
  onOpen,
  onReveal,
}: {
  target: DisplayResult;
  error: QuickLookError;
  onOpen: (target: DisplayResult) => void;
  onReveal: (target: DisplayResult) => void;
}) {
  const showActions = !NO_ACTION_CODES.has(error.code);

  return (
    <div className="ql-stage ql-center-stage" role="alert">
      <div className="ql-center">
        <span className="ql-file-glyph">
          <ResultIcon spec={target.icon} />
        </span>
        <div className="ql-file-name" title={target.title}>
          {target.title}
        </div>
        <div className="ql-file-detail ql-file-detail--error">
          {error.message}
        </div>
        {target.meta && (
          <div className="ql-file-detail ql-file-detail--muted">
            {target.meta}
          </div>
        )}
        {showActions && (
          <div className="ql-actions">
            <button
              type="button"
              tabIndex={-1}
              className="ql-button ql-button--primary"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onOpen(target)}
            >
              Open
            </button>
            <button
              type="button"
              tabIndex={-1}
              className="ql-button"
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onReveal(target)}
            >
              Show in folder
            </button>
          </div>
        )}
      </div>
    </div>
  );
}
