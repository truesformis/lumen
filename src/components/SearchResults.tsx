import { LayoutGroup } from "framer-motion";
import { memo, useEffect, useRef } from "react";

import type { DisplayResult, ResultSection } from "../types";
import { ResultItem } from "./ResultItem";

interface SearchResultsProps {
  sections: ResultSection[];
  selectedIndex: number;
  highlightTerms: string[];
  onSelect: (index: number) => void;
  onOpen: (result: DisplayResult) => void;
  onContextMenu: (result: DisplayResult, clientX: number, clientY: number) => void;
  /** Compact scrolling list while Quick Look is open. */
  compact?: boolean;
  /** Hover-to-select is paused while Quick Look shows a fixed item. */
  interactive?: boolean;
}

/**
 * Grouped result list in the spirit of Spotlight: quiet section headers,
 * compact rows and one shared selection pill that glides between items.
 */
export const SearchResults = memo(function SearchResults({
  sections,
  selectedIndex,
  highlightTerms,
  onSelect,
  onOpen,
  onContextMenu,
  compact = false,
  interactive = true,
}: SearchResultsProps) {
  const lastPointer = useRef<{ x: number; y: number } | null>(null);
  const selectedResult =
    sections.flatMap((section) => section.results).find(
      (result) => result.index === selectedIndex,
    ) ?? null;

  // The list scrolls when it is compact or longer than the panel; keep the
  // highlighted row in view without moving rows that are already visible.
  useEffect(() => {
    if (!selectedResult) {
      return;
    }
    const frame = window.requestAnimationFrame(() => {
      const row = document.getElementById(`lumen-result-${selectedResult.id}`);
      row?.scrollIntoView({ block: "nearest" });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [compact, selectedIndex, selectedResult?.id]);

  return (
    <div
      id="lumen-results"
      role="listbox"
      aria-label="Search results"
      className="results-panel"
      onMouseDown={(event) => event.preventDefault()}
      onMouseLeave={() => {
        lastPointer.current = null;
      }}
      onMouseMove={(event) => {
        if (!interactive) {
          return;
        }
        // Follow the pointer only on real mouse movement. Chromium can emit a
        // synthetic mousemove when the window grows under a still cursor, so
        // compare screen coordinates: they change only when the pointer moves.
        // The first sample inside the panel sets a baseline and selects nothing.
        const previous = lastPointer.current;
        const point = { x: event.screenX, y: event.screenY };
        if (previous && previous.x === point.x && previous.y === point.y) {
          return;
        }
        lastPointer.current = point;
        if (!previous) {
          return;
        }
        const row = (event.target as HTMLElement).closest<HTMLElement>(
          "[data-result-index]",
        );
        if (!row) {
          return;
        }
        const index = Number(row.dataset.resultIndex);
        if (Number.isInteger(index) && index !== selectedIndex) {
          onSelect(index);
        }
      }}
    >
      <LayoutGroup id="lumen-results">
        {sections.map((section) => {
          const headingId = `lumen-section-${section.id}`;
          return (
            <div
              key={section.id}
              role="group"
              aria-labelledby={headingId}
              className="result-section"
            >
              <div id={headingId} className="section-header">
                <span>{section.title}</span>
                {section.hint && (
                  <span className="section-hint">{section.hint}</span>
                )}
              </div>
              {section.results.map((result) => (
                <ResultItem
                  key={result.id}
                  result={result}
                  selected={result.index === selectedIndex}
                  highlightTerms={highlightTerms}
                  onSelect={onSelect}
                  onOpen={onOpen}
                  onContextMenu={onContextMenu}
                />
              ))}
            </div>
          );
        })}
      </LayoutGroup>
    </div>
  );
});
