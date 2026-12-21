import { motion } from "framer-motion";
import { memo, useMemo } from "react";

import { highlightSegments } from "../features/search/highlight";
import { EASE_OUT, SELECTION_SPRING } from "../lib/motion";
import type { DisplayResult } from "../types";
import { ResultIcon } from "./ResultIcon";

interface ResultItemProps {
  result: DisplayResult;
  selected: boolean;
  highlightTerms: string[];
  onSelect: (index: number) => void;
  onOpen: (result: DisplayResult) => void;
  onContextMenu: (result: DisplayResult, clientX: number, clientY: number) => void;
}

function HighlightedText({ text, terms }: { text: string; terms: string[] }) {
  const segments = useMemo(() => highlightSegments(text, terms), [text, terms]);
  return (
    <>
      {segments.map((segment, index) =>
        segment.match ? (
          <mark key={index} className="result-highlight">
            {segment.text}
          </mark>
        ) : (
          <span key={index}>{segment.text}</span>
        ),
      )}
    </>
  );
}

/**
 * One result row. Rows never take focus: the search input stays focused so
 * typing, Backspace and Ctrl+A keep working during arrow-key navigation.
 */
export const ResultItem = memo(function ResultItem({
  result,
  selected,
  highlightTerms: terms,
  onSelect,
  onOpen,
  onContextMenu,
}: ResultItemProps) {
  const isApp = result.kind === "application";
  const handleClick = () => {
    if (isApp) {
      // Single click selects an application; double click launches it.
      onSelect(result.index);
      return;
    }
    onOpen(result);
  };
  const handleDoubleClick = () => {
    if (isApp) {
      onOpen(result);
    }
  };
  const contentExcerpt =
    result.contentMatch && result.excerpt ? result.excerpt : null;
  return (
    <motion.div
      id={`lumen-result-${result.id}`}
      role="option"
      aria-selected={selected}
      data-selected={selected}
      data-kind={result.kind}
      data-match-source={contentExcerpt ? "content" : undefined}
      data-result-index={result.index}
      data-result-title={result.title}
      className={`result-item relative flex cursor-default items-center gap-3 rounded-[12px] px-3 ${
        contentExcerpt ? "result-item--content" : "h-12"
      }`}
      initial={{ opacity: 0, y: 5 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{
        duration: 0.16,
        delay: Math.min(result.index, 6) * 0.014,
        ease: EASE_OUT,
      }}
      onClick={handleClick}
      onDoubleClick={handleDoubleClick}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onContextMenu(result, event.clientX, event.clientY);
      }}
    >
      {selected && (
        <motion.span
          layoutId="lumen-result-selection"
          className="result-selection pointer-events-none absolute inset-0 rounded-[12px]"
          transition={SELECTION_SPRING}
        />
      )}

      <ResultIcon spec={result.icon} imageSrc={result.iconData} />

      <span className="relative z-10 flex min-w-0 flex-1 flex-col justify-center gap-[2px]">
        <span className="result-title truncate text-[14.5px] font-medium leading-[19px] tracking-[-0.009em] text-[var(--text-primary)]">
          <HighlightedText text={result.title} terms={terms} />
        </span>
        {contentExcerpt && (
          <span className="result-excerpt" title={contentExcerpt}>
            <HighlightedText text={contentExcerpt} terms={terms} />
          </span>
        )}
        <span
          className="result-subtitle truncate text-[12px] font-normal leading-[16px] text-[var(--text-secondary)]"
          title={result.realPath ?? result.subtitle}
        >
          <HighlightedText text={result.subtitle} terms={terms} />
        </span>
      </span>

      <span className="relative z-10 flex shrink-0 flex-col items-end gap-[5px]">
        {contentExcerpt && <span className="result-match-badge">Content</span>}
        <span className="result-meta">{result.meta}</span>
      </span>
    </motion.div>
  );
});
