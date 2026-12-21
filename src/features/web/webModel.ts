import type { SearchResult, WebResultBackend } from "../../types";

/** Convert a backend web result into a display row with a live favicon. */
export function mapWebResult(item: WebResultBackend): SearchResult {
  return {
    id: `web-${item.id}`,
    kind: "web",
    title: item.title,
    subtitle: item.description || item.url,
    meta: item.domain,
    target: item.url,
    icon: { type: "web", provider: "google" },
    faviconUrl: item.faviconUrl,
    thumbnailUrl: item.thumbnailUrl,
    domain: item.domain,
  };
}
