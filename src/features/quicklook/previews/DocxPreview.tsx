import type { QuickLookDocxData, QuickLookPreview } from "../../../types";

export function DocxPreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookDocxData;
}) {
  return (
    <div className="ql-stage ql-docx-stage">
      <div
        className="ql-docx-scroll"
        aria-label={`Document preview of ${preview.name}`}
      >
        <div className="ql-docx-page">
          {data.paragraphs.length === 0 ? (
            <p className="ql-empty-note">
              This document has no readable text.
            </p>
          ) : (
            data.paragraphs.map((paragraph, index) => (
              <p key={index} className="ql-docx-p">
                {paragraph}
              </p>
            ))
          )}
          {data.truncated && data.paragraphs.length > 0 && (
            <div className="ql-docx-more">
              Preview limited to the beginning of this document.
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
