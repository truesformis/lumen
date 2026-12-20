import type { IndexStatus } from "../../types";

export function formatIndexedCount(count: number): string {
  return count.toLocaleString();
}

export function indexingSummary(status: IndexStatus): string {
  if (status.indexing) {
    const root = status.currentRoot ? ` · ${status.currentRoot}` : "";
    return `Indexing${root}`;
  }
  if (status.phase === "cancelled") {
    return "Indexing cancelled";
  }
  if (status.rootsTotal === 0) {
    return "No folders indexed";
  }
  return `${status.rootsReady} of ${status.rootsTotal} folders ready`;
}
