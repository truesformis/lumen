import { WEB_PROVIDERS } from "../data/demoDataset";
import { documentIconForExtension } from "../lib/fileIcons";
import type {
  BackendSearchItem,
  DisplayResult,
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

const CONTENT_SECTION_TITLE = "In Documents";

const EMPTY_RESPONSE: SearchResponse = { sections: [], flat: [] };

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
    contentMatch: item.matchSource === "content",
    excerpt: item.excerpt ?? null,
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
  return { ...base, icon: documentIconForExtension(item.meta) };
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

  // Files that matched by name stay in "Files"; files found through their
  // contents get their own section after them so filename hits keep priority
  // and the two kinds of match stay visually distinct.
  const fileResults = localResults.filter((item) => item.kind === "file");
  const localGroups: Array<{
    id: string;
    kind: Exclude<ResultKind, "web">;
    title: string;
    items: SearchResult[];
  }> = [
    {
      id: "application",
      kind: "application",
      title: SECTION_TITLES.application,
      items: localResults.filter((item) => item.kind === "application"),
    },
    {
      id: "file",
      kind: "file",
      title: SECTION_TITLES.file,
      items: fileResults.filter((item) => !item.contentMatch),
    },
    {
      id: "content",
      kind: "file",
      title: CONTENT_SECTION_TITLE,
      items: fileResults.filter((item) => item.contentMatch),
    },
    {
      id: "folder",
      kind: "folder",
      title: SECTION_TITLES.folder,
      items: localResults.filter((item) => item.kind === "folder"),
    },
  ];
  for (const group of localGroups) {
    if (group.items.length === 0) {
      continue;
    }
    const results: DisplayResult[] = group.items.map((item) => ({
      ...item,
      index: index++,
    }));
    sections.push({ id: group.id, kind: group.kind, title: group.title, results });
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
      sections.push({ id: "web", kind: "web", title: SECTION_TITLES.web, results: webResults });
      index += webResults.length;
    }
  }

  return {
    sections,
    flat: sections.flatMap((section) => section.results),
  };
}
