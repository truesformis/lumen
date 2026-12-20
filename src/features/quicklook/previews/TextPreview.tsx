import type { QuickLookPreview, QuickLookTextData } from "../../../types";
import { highlightContent } from "../highlight";

export function TextPreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookTextData;
}) {
  if (!data.content.trim()) {
    return (
      <div className="ql-stage ql-center-stage">
        <div className="ql-empty-note">This file is empty.</div>
      </div>
    );
  }

  return (
    <div className="ql-stage ql-text-stage">
      <pre
        className="ql-text-pre"
        aria-label={`Text preview of ${preview.name}`}
      >
        {highlightContent(data.language, data.content)}
      </pre>
      {data.truncated && (
        <span className="ql-corner-note">
          Limited preview · first {data.linesShown.toLocaleString()} lines
        </span>
      )}
    </div>
  );
}
