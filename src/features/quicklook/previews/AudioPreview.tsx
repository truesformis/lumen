import type { QuickLookAudioData, QuickLookPreview } from "../../../types";
import {
  extensionLabel,
  formatBytes,
  formatChannels,
  formatDuration,
  formatSampleRate,
} from "../format";

function MusicNoteIcon() {
  return (
    <svg
      viewBox="0 0 64 64"
      className="h-[58px] w-[58px]"
      fill="none"
      aria-hidden="true"
    >
      <path
        d="M25 44.5V17.2l24-5.2v25.5"
        stroke="currentColor"
        strokeWidth="3.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <ellipse cx="19.8" cy="45" rx="6.4" ry="4.8" fill="currentColor" />
      <ellipse cx="43.8" cy="38" rx="6.4" ry="4.8" fill="currentColor" />
    </svg>
  );
}

export function AudioPreview({
  preview,
  data,
}: {
  preview: QuickLookPreview;
  data: QuickLookAudioData;
}) {
  const baseName = preview.name.replace(/\.[^.]+$/, "") || preview.name;
  const displayTitle = data.title ?? baseName;
  const subtitle = [data.artist, data.album]
    .filter((value): value is string => Boolean(value))
    .join(" · ");
  const chips = [
    formatDuration(data.durationMs),
    data.bitrateKbps ? `${data.bitrateKbps} kbps` : null,
    formatSampleRate(data.sampleRateHz),
    formatChannels(data.channels),
    extensionLabel(preview.extension),
    formatBytes(preview.size),
  ].filter((value): value is string => Boolean(value));

  return (
    <div className="ql-stage ql-audio-stage">
      <div className="ql-audio">
        <div
          className={`ql-audio-art${data.coverDataUrl ? " has-cover" : ""}`}
          aria-hidden="true"
        >
          {data.coverDataUrl ? (
            <img src={data.coverDataUrl} alt="" draggable={false} />
          ) : (
            <MusicNoteIcon />
          )}
        </div>
        <div className="ql-audio-info">
          <div className="ql-audio-kicker">
            <span className="ql-eq" aria-hidden="true">
              <i />
              <i />
              <i />
              <i />
            </span>
            Audio
          </div>
          <div className="ql-audio-title">{displayTitle}</div>
          {subtitle ? (
            <div className="ql-audio-sub">{subtitle}</div>
          ) : (
            <div className="ql-audio-sub ql-audio-sub--muted">
              {data.title ? "No artist or album tags" : "No tags in this file"}
            </div>
          )}
          <div className="ql-chips">
            {chips.map((chip) => (
              <span key={chip} className="ql-chip">
                {chip}
              </span>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
