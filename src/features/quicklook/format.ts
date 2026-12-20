import type { QuickLookPreview } from "../../types";

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) {
    return "—";
  }
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[unit]}`;
}

export function formatDate(unixSeconds: number | null | undefined): string {
  if (!unixSeconds) {
    return "—";
  }
  try {
    return new Date(unixSeconds * 1000).toLocaleString(undefined, {
      year: "numeric",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return "—";
  }
}

export function formatDuration(ms: number | null | undefined): string | null {
  if (ms == null || !Number.isFinite(ms) || ms <= 0) {
    return null;
  }
  const total = Math.round(ms / 1000);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function formatResolution(
  width: number | null | undefined,
  height: number | null | undefined,
): string | null {
  if (!width || !height) {
    return null;
  }
  return `${width} × ${height}`;
}

export function formatSampleRate(hz: number | null | undefined): string | null {
  if (!hz) {
    return null;
  }
  const khz = hz / 1000;
  return `${Number.isInteger(khz) ? khz : khz.toFixed(1)} kHz`;
}

export function formatChannels(channels: number | null | undefined): string | null {
  if (!channels) {
    return null;
  }
  if (channels === 1) {
    return "Mono";
  }
  if (channels === 2) {
    return "Stereo";
  }
  return `${channels} channels`;
}

export function extensionLabel(extension: string | null | undefined): string {
  const clean = (extension ?? "").trim().toUpperCase();
  return clean || "FILE";
}

export function joinMeta(parts: Array<string | null | undefined | false>): string {
  return parts.filter((part): part is string => Boolean(part)).join(" · ");
}

/** One-line summary used in the Quick Look header. */
export function previewSummary(preview: QuickLookPreview): string {
  const { data, extension, size } = preview;
  switch (data.type) {
    case "image":
      return joinMeta([
        `${data.width} × ${data.height}`,
        extensionLabel(extension),
        formatBytes(size),
      ]);
    case "pdf":
      return joinMeta([
        `${data.pageCount} ${data.pageCount === 1 ? "page" : "pages"}`,
        formatBytes(size),
      ]);
    case "video":
      return joinMeta([
        formatDuration(data.durationMs),
        formatResolution(data.width, data.height),
        extensionLabel(extension),
        formatBytes(size),
      ]);
    case "audio":
      return joinMeta([
        extensionLabel(extension),
        formatDuration(data.durationMs),
        formatBytes(size),
      ]);
    case "text":
      return joinMeta([
        `${extensionLabel(extension)} text`,
        `${data.linesShown} ${data.linesShown === 1 ? "line" : "lines"}`,
        formatBytes(size),
      ]);
    case "docx":
      return joinMeta(["Word document", formatBytes(size)]);
    case "folder":
      return joinMeta([
        `${data.totalFiles} ${data.totalFiles === 1 ? "file" : "files"}`,
        `${data.totalFolders} ${data.totalFolders === 1 ? "folder" : "folders"}`,
        formatBytes(data.totalSize),
      ]);
    case "unsupported":
      return joinMeta([
        extension ? `${extensionLabel(extension)} file` : "File",
        formatBytes(size),
      ]);
  }
}
