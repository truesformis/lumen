import type { QuickLookImageData, QuickLookPreview } from "../../../types";

export function ImagePreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookImageData;
}) {
  return (
    <div className="ql-stage ql-image-stage">
      <img
        className="ql-image"
        src={data.dataUrl}
        alt={preview.name}
        draggable={false}
      />
    </div>
  );
}
