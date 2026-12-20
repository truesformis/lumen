import { ResultIcon } from "../../../components/ResultIcon";
import { iconForEntry } from "../../../lib/fileIcons";
import type { DisplayResult, QuickLookPreview } from "../../../types";
import { extensionLabel, formatBytes, formatDate } from "../format";

export function UnsupportedPreview({
  preview,
  target,
  onOpen,
  onReveal,
}: {
  preview: QuickLookPreview;
  target: DisplayResult;
  onOpen: (target: DisplayResult) => void;
  onReveal: (target: DisplayResult) => void;
}) {
  return (
    <div className="ql-stage ql-center-stage">
      <div className="ql-center">
        <span className="ql-file-glyph">
          <ResultIcon spec={iconForEntry("file", preview.extension)} />
        </span>
        <div className="ql-file-name" title={preview.name}>
          {preview.name}
        </div>
        <div className="ql-file-detail">
          {preview.extension
            ? `${extensionLabel(preview.extension)} file`
            : "File"}{" "}
          · {formatBytes(preview.size)}
        </div>
        <div className="ql-file-detail">
          Modified {formatDate(preview.modified)}
        </div>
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
      </div>
    </div>
  );
}
