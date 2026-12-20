import type { QuickLookPreview, QuickLookVideoData } from "../../../types";
import { joinMeta, formatDuration, formatResolution } from "../format";

function VideoGlyph() {
  return (
    <svg
      viewBox="0 0 48 48"
      className="h-12 w-12"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <rect x="5" y="10" width="38" height="28" rx="6" />
      <path d="M21 18.5v11l9-5.5-9-5.5Z" fill="currentColor" stroke="none" />
    </svg>
  );
}

export function VideoPreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookVideoData;
}) {
  const details = joinMeta([
    formatDuration(data.durationMs),
    formatResolution(data.width, data.height),
  ]);

  if (data.thumbnailDataUrl) {
    return (
      <div className="ql-stage ql-video-stage">
        <img
          className="ql-video-thumb"
          src={data.thumbnailDataUrl}
          alt={`Frame from ${preview.name}`}
          draggable={false}
        />
      </div>
    );
  }

  return (
    <div className="ql-stage ql-video-stage ql-video-stage--fallback">
      <div className="ql-video-fallback">
        <span className="ql-video-icon">
          <VideoGlyph />
        </span>
        <span className="ql-video-fallback-title">Frame preview unavailable</span>
        <span className="ql-video-fallback-sub">
          {details ? `${details} · ` : ""}Open to play in your default player.
        </span>
      </div>
    </div>
  );
}
