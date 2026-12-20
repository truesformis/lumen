import { useState, type CSSProperties } from "react";

import type { QuickLookPdfData, QuickLookPreview } from "../../../types";

const ZOOM_STEPS = [1, 1.5, 2];

export function PdfPreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookPdfData;
}) {
  const [zoomIndex, setZoomIndex] = useState(0);
  const zoom = ZOOM_STEPS[zoomIndex];
  const zoomed = zoom > 1;

  return (
    <div className="ql-stage ql-pdf-stage">
      <div className="ql-pdf-scroll">
        <img
          className={`ql-pdf-page${zoomed ? " is-zoomed" : ""}`}
          style={
            zoomed
              ? ({ "--ql-pdf-zoom": `${zoom * 100}%` } as CSSProperties)
              : undefined
          }
          src={data.dataUrl}
          alt={`First page of ${preview.name}`}
          draggable={false}
        />
      </div>
      <span className="ql-pdf-badge">
        Page 1 of {data.pageCount}
      </span>
      <div
        className="ql-zoom"
        role="group"
        aria-label="PDF zoom"
        onMouseDown={(event) => event.preventDefault()}
      >
        <button
          type="button"
          tabIndex={-1}
          disabled={zoomIndex === 0}
          aria-label="Zoom out"
          title="Zoom out"
          onClick={() => setZoomIndex((index) => Math.max(0, index - 1))}
        >
          −
        </button>
        <span className="ql-zoom-label">{Math.round(zoom * 100)}%</span>
        <button
          type="button"
          tabIndex={-1}
          disabled={zoomIndex === ZOOM_STEPS.length - 1}
          aria-label="Zoom in"
          title="Zoom in"
          onClick={() =>
            setZoomIndex((index) => Math.min(ZOOM_STEPS.length - 1, index + 1))
          }
        >
          +
        </button>
      </div>
    </div>
  );
}
