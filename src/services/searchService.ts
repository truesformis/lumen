import { documentIconForExtension } from "../lib/fileIcons";
import type {
  BackendSearchItem,
  DisplayResult,
  ResultKind,
  ResultSection,
  SearchResponse,
  SearchResult,
  SmartCategory,
} from "../types";

export interface ResponseLabels {
  applications: string;
  files: string;
  documents: string;
  web: string;
  calculator: string;
  conversion: string;
  currency: string;
  command: string;
}

const DEFAULT_LABELS: ResponseLabels = {
  applications: "Applications",
  files: "Files",
  documents: "In Documents",
  web: "Web",
  calculator: "Calculator",
  conversion: "Conversion",
  currency: "Currency",
  command: "Commands",
};

export interface ResponseExtras {
  smartResults?: SearchResult[];
  webResults?: SearchResult[];
  webHint?: string | null;
  labels?: Partial<ResponseLabels>;
}

const EMPTY_RESPONSE: SearchResponse = { sections: [], flat: [] };

const SMART_ORDER: SmartCategory[] = ["command", "calculator", "conversion", "currency"];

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
    size: item.size ?? null,
    modified: item.modified ?? null,
    created: item.created ?? null,
    hidden: item.hidden ?? false,
    matchReason: item.matchReason ?? null,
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
  const naturalLanguageWords = new Set([
    "modified", "modificati", "modificato", "modificata", "geändert", "geaendert",
    "created", "creati", "creato", "creata", "erstellt",
    "yesterday", "ieri", "gestern", "today", "oggi", "heute",
    "larger", "bigger", "smaller", "größer", "groesser", "kleiner", "più", "piu",
    "between", "zwischen", "last", "ultimi", "ultime", "letzten", "letzte", "letzter",
    "week", "settimana", "woche", "month", "mese", "monat", "year", "anno", "jahr",
    "files", "file", "datei", "dateien", "documents", "documenti", "dokumente",
    "images", "immagini", "bilder", "videos", "excel", "downloads", "folder",
    "cartella", "ordner", "hidden", "nascosti", "versteckte",
    "sort", "ordina", "sortiere", "contains", "containing", "contengono", "enthält",
  ]);
  return !tokens.some(
    (token) =>
      token.includes(":") ||
      naturalLanguageWords.has(token) ||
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
 * Combine local SQLite results with calculator/conversion results and live
 * web results. Smart results come first because they answer the whole query;
 * local sections keep the same structure as before.
 */
export function buildResponse(
  localResults: SearchResult[],
  rawQuery: string,
  extras: ResponseExtras = {},
): SearchResponse {
  const displayQuery = rawQuery.trim().replace(/\s+/g, " ");
  if (!displayQuery) {
    return EMPTY_RESPONSE;
  }
  const labels = { ...DEFAULT_LABELS, ...extras.labels };
  const sections: ResultSection[] = [];
  let index = 0;

  // Calculator, unit conversion and currency results.
  const smartResults = extras.smartResults ?? [];
  for (const category of SMART_ORDER) {
    const items = smartResults.filter((item) => item.smart?.category === category);
    if (items.length === 0) {
      continue;
    }
    const title =
      category === "command"
        ? labels.command
        : category === "calculator"
          ? labels.calculator
          : category === "conversion"
            ? labels.conversion
            : labels.currency;
    const results: DisplayResult[] = items.map((item) => ({
      ...item,
      index: index++,
    }));
    sections.push({ id: `smart-${category}`, kind: "smart", title, results });
  }

  // Three local sections: Applications, Files (files matched by name and
  // folders) and In Documents (body matches). Applications stay visually and
  // structurally separate from files even when both match the query.
  const fileResults = localResults.filter((item) => item.kind === "file");
  const localGroups: Array<{
    id: string;
    kind: Exclude<ResultKind, "web" | "smart">;
    title: string;
    items: SearchResult[];
  }> = [
    {
      id: "application",
      kind: "application",
      title: labels.applications,
      items: localResults.filter((item) => item.kind === "application"),
    },
    {
      id: "file",
      kind: "file",
      title: labels.files,
      items: localResults.filter(
        (item) => item.kind === "folder" || (item.kind === "file" && !item.contentMatch),
      ),
    },
    {
      id: "content",
      kind: "file",
      title: labels.documents,
      items: fileResults.filter((item) => item.contentMatch),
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

  // Live web results come from the configured provider only.
  const webResults = extras.webResults ?? [];
  if (webResults.length > 0) {
    const results: DisplayResult[] = webResults.map((item) => ({
      ...item,
      index: index++,
    }));
    sections.push({
      id: "web",
      kind: "web",
      title: labels.web,
      hint: extras.webHint ?? null,
      results,
    });
  }

  return {
    sections,
    flat: sections.flatMap((section) => section.results),
  };
}
