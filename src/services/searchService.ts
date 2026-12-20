import { WEB_PROVIDERS } from "../data/demoDataset";
import type {
  BackendSearchItem,
  DisplayResult,
  DocumentIconSpec,
  ResultKind,
  ResultSection,
  SearchResponse,
  SearchResult,
} from "../types";

const SECTION_TITLES: Record<ResultKind, string> = {
  application: "Applications",
  file: "Files",
  folder: "Folders",
  web: "Web Searches",
};

const LOCAL_KINDS: Array<Exclude<ResultKind, "web">> = [
  "application",
  "file",
  "folder",
];

const EMPTY_RESPONSE: SearchResponse = { sections: [], flat: [] };

/** Extension colours keep the existing document-icon visual language. */
function documentIcon(ext: string): DocumentIconSpec {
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
    default:
      return { type: "document", accent: "#64748b", accentSoft: "#e2e8f0" };
  }
}

/** Convert a backend search row into the existing UI result model. */
export function mapBackendItem(item: BackendSearchItem): SearchResult {
  const base = {
    id: item.id,
    kind: item.kind,
    title: item.title,
    subtitle: item.subtitle,
    meta: item.meta,
    target: item.target,
    iconData: item.appIcon,
    appId: item.appId,
    canElevate: item.canElevate,
    realPath: item.path,
  };
  if (item.kind === "application") {
    return {
      ...base,
      icon: {
        type: "tile",
        glyph: "gear",
        from: "#e8edf7",
        to: "#c8d3e6",
      },
    };
  }
  if (item.kind === "folder") {
    return { ...base, icon: { type: "folder" } };
  }
  return { ...base, icon: documentIcon(item.meta) };
}

/** Filter syntax tokens should not trigger web searches. */
export function isWebWorthyQuery(query: string): boolean {
  const tokens = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (tokens.length === 0) {
    return false;
  }
  return !tokens.some(
    (token) =>
      token.includes(":") ||
      token === "pdf" ||
      token === "jpg" ||
      token === "jpeg" ||
      token === "png" ||
      token === "gif" ||
      token === "mp4" ||
      token === "mov" ||
      token === "mkv" ||
      token === "avi" ||
      token === "mp3" ||
      token === "wav" ||
      token === "doc" ||
      token === "docx" ||
      token === "xls" ||
      token === "xlsx" ||
      token === "ppt" ||
      token === "pptx" ||
      token === "txt" ||
      token === "md" ||
      token === "csv" ||
      token === "zip" ||
      token === "exe",
  );
}

/**
 * Combine real local results from SQLite with the existing web providers.
 * Web rows appear immediately while the backend answers.
 */
export function buildResponse(
  localResults: SearchResult[],
  rawQuery: string,
): SearchResponse {
  const displayQuery = rawQuery.trim().replace(/\s+/g, " ");
  if (!displayQuery) {
    return EMPTY_RESPONSE;
  }
  const sections: ResultSection[] = [];
  let index = 0;

  for (const kind of LOCAL_KINDS) {
    const matching = localResults.filter((item) => item.kind === kind);
    if (matching.length === 0) {
      continue;
    }
    const results: DisplayResult[] = matching.map((item) => ({
      ...item,
      index: index++,
    }));
    sections.push({ kind, title: SECTION_TITLES[kind], results });
  }

  if (isWebWorthyQuery(displayQuery)) {
    const encodedQuery = encodeURIComponent(displayQuery);
    const providerCount = localResults.length > 0 ? 2 : WEB_PROVIDERS.length;
    const webResults: DisplayResult[] = WEB_PROVIDERS.slice(
      0,
      providerCount,
    ).map((provider, offset) => ({
      id: provider.id,
      kind: "web",
      title: provider.buildTitle(displayQuery),
      subtitle: provider.subtitle,
      meta: provider.meta,
      target: provider.buildUrl(encodedQuery),
      icon: { type: "web", provider: provider.provider },
      index: index + offset,
    }));
    if (webResults.length > 0) {
      sections.push({ kind: "web", title: SECTION_TITLES.web, results: webResults });
      index += webResults.length;
    }
  }

  return {
    sections,
    flat: sections.flatMap((section) => section.results),
  };
}
