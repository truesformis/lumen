import { LayoutGroup } from "framer-motion";
import { memo, useRef } from "react";

import type { DisplayResult, ResultSection } from "../types";
import { ResultItem } from "./ResultItem";

interface SearchResultsProps {
  sections: ResultSection[];
  selectedIndex: number;
  highlightTerms: string[];
  onSelect: (index: number) => void;
  onOpen: (result: DisplayResult) => void;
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
}: SearchResultsProps) {
  const lastPointer = useRef<{ x: number; y: number } | null>(null);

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
          const headingId = `lumen-section-${section.kind}`;
          return (
            <div
              key={section.kind}
              role="group"
              aria-labelledby={headingId}
              className="result-section"
            >
              <div id={headingId} className="section-header">
                {section.title}
              </div>
              {section.results.map((result) => (
                <ResultItem
                  key={result.id}
                  result={result}
                  selected={result.index === selectedIndex}
                  highlightTerms={highlightTerms}
                  onOpen={onOpen}
                />
              ))}
            </div>
          );
        })}
      </LayoutGroup>
    </div>
  );
});
