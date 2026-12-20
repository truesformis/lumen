import { memo } from "react";

interface SearchEmptyProps {
  query: string;
  loading: boolean;
  indexing: boolean;
  indexedCount: number;
}

/** Loading / empty result states for the results area. */
export const SearchEmptyState = memo(function SearchEmptyState({
  query,
  loading,
  indexing,
  indexedCount,
}: SearchEmptyProps) {
  const displayQuery = query.trim().replace(/\s+/g, " ");
  if (loading) {
    return (
      <div className="search-state flex h-[54px] items-center gap-3 px-5" role="status">
        <span className="lumen-spinner" aria-hidden="true" />
        <span className="min-w-0 truncate text-[12.5px] font-medium text-[var(--text-secondary)]">
          Searching for “{displayQuery}”…
        </span>
      </div>
    );
  }

  return (
    <div className="search-state flex h-[58px] items-center justify-between gap-4 px-5">
      <div className="min-w-0">
        <div className="truncate text-[13px] font-medium text-[var(--text-secondary)]">
          No results for “{displayQuery}”
        </div>
        <div className="mt-[3px] truncate text-[11px] text-[var(--text-tertiary)]">
          {indexing
            ? `Still indexing ${indexedCount.toLocaleString()} items in the background.`
            : "Try a partial name, an extension (pdf, jpg) or a filter like type:image."}
        </div>
      </div>
    </div>
  );
});
