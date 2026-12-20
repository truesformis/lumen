import type { DocumentIconSpec, ResultIconSpec } from "../types";

/** Extension colours keep the existing document-icon visual language. */
export function documentIconForExtension(ext: string): DocumentIconSpec {
  switch (ext.toLowerCase()) {
    case "pdf":
      return { type: "document", accent: "#ef4444", accentSoft: "#fee2e2" };
    case "doc":
    case "docx":
    case "odt":
    case "rtf":
      return { type: "document", accent: "#2563eb", accentSoft: "#dbeafe" };
    case "xls":
    case "xlsx":
    case "csv":
    case "ods":
      return { type: "document", accent: "#16a34a", accentSoft: "#dcfce7" };
    case "ppt":
    case "pptx":
    case "odp":
      return { type: "document", accent: "#ea580c", accentSoft: "#ffedd5" };
    case "png":
    case "jpg":
    case "jpeg":
    case "gif":
    case "webp":
    case "svg":
    case "bmp":
    case "heic":
    case "tif":
    case "tiff":
    case "ico":
      return { type: "document", accent: "#9333ea", accentSoft: "#f3e8ff" };
    case "mp4":
    case "mov":
    case "mkv":
    case "avi":
    case "wmv":
    case "webm":
      return { type: "document", accent: "#db2777", accentSoft: "#fce7f3" };
    case "mp3":
    case "wav":
    case "flac":
    case "m4a":
    case "aac":
    case "ogg":
      return { type: "document", accent: "#0891b2", accentSoft: "#cffafe" };
    case "zip":
    case "rar":
    case "7z":
    case "tar":
    case "gz":
      return { type: "document", accent: "#b45309", accentSoft: "#fef3c7" };
    case "exe":
    case "msi":
      return { type: "document", accent: "#475569", accentSoft: "#e2e8f0" };
    case "md":
    case "txt":
    case "log":
    case "json":
    case "xml":
    case "yaml":
    case "yml":
      return { type: "document", accent: "#0f766e", accentSoft: "#ccfbf1" };
    default:
      return { type: "document", accent: "#64748b", accentSoft: "#e2e8f0" };
  }
}

/** Icon spec for a folder entry or an arbitrary extension. */
export function iconForEntry(kind: string, extension: string): ResultIconSpec {
  if (kind === "folder") {
    return { type: "folder" };
  }
  return documentIconForExtension(extension);
}
