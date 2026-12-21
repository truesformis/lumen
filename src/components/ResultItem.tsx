import { motion } from "framer-motion";
import { memo, useMemo, useState } from "react";

import { highlightSegments } from "../features/search/highlight";
import { useI18n, type StringKey } from "../i18n";
import { EASE_OUT, SELECTION_SPRING } from "../lib/motion";
import { formatBytes } from "../features/quicklook/format";
import type { DisplayResult, SmartInfo } from "../types";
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

function WebThumb({ url }: { url: string }) {
  const [failed, setFailed] = useState(false);
  if (failed) {
    return null;
  }
  return (
    <img
      src={url}
      alt=""
      draggable={false}
      loading="lazy"
      className="result-thumb"
      onError={() => setFailed(true)}
    />
  );
}

function currencyStatusKey(smart: SmartInfo): StringKey {
  switch (smart.status) {
    case "current":
      return "currency.status.current";
    case "cached":
      return "currency.status.cached";
    case "failed":
      return "currency.status.failed";
    default:
      return "currency.status.unavailable";
  }
}

const MATCH_REASON_KEYS: Record<string, StringKey> = {
  exact: "search.match.exact",
  prefix: "search.match.prefix",
  token: "search.match.token",
  name: "search.match.name",
  folder: "search.match.folder",
  content: "search.match.content",
  filter: "search.match.filter",
  application: "search.match.application",
};

function formatModifiedDate(value: number | null | undefined, locale: string): string | null {
  if (!value) {
    return null;
  }
  try {
    return new Intl.DateTimeFormat(locale, {
      day: "2-digit",
      month: "short",
      year: "numeric",
    }).format(new Date(value * 1000));
  } catch {
    return new Date(value * 1000).toLocaleDateString();
  }
}

function formatStamp(value: number | null, locale: string): string | null {
  if (!value) {
    return null;
  }
  try {
    return new Intl.DateTimeFormat(locale, {
      day: "2-digit",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    }).format(new Date(value * 1000));
  } catch {
    return new Date(value * 1000).toLocaleString();
  }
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
  const { t, locale } = useI18n();
  const isApp = result.kind === "application";
  const isSmart = result.kind === "smart";
  const isWeb = result.kind === "web";
  const smart = isSmart ? (result.smart ?? null) : null;
  const smartError = smart?.status === "error";
  const title =
    isSmart && smartError
      ? smart?.category === "calculator"
        ? t("smart.invalid")
        : t("smart.invalidConversion")
      : result.title;
  const subtitle =
    isSmart && smartError ? (smart?.detail ?? result.subtitle) : result.subtitle;
  const rowTerms = isSmart ? [] : terms;
  const contentExcerpt =
    !isSmart && !isWeb && result.contentMatch && result.excerpt
      ? result.excerpt
      : null;

  const isLocalFile = !isApp && !isSmart && !isWeb && (result.kind === "file" || result.kind === "folder");
  const fileExtraParts: string[] = [];
  if (isLocalFile) {
    if (result.kind === "file" && result.size != null) {
      fileExtraParts.push(formatBytes(result.size));
    }
    const modifiedLabel = formatModifiedDate(result.modified, locale);
    if (modifiedLabel) {
      fileExtraParts.push(modifiedLabel);
    }
    if (result.hidden) {
      fileExtraParts.push(t("search.match.hidden"));
    }
  }
  const reasonKey = result.matchReason ? MATCH_REASON_KEYS[result.matchReason] : undefined;
  const reasonLabel =
    isLocalFile && reasonKey && !(contentExcerpt && result.matchReason === "content")
      ? t(reasonKey)
      : null;

  const smartInfoParts: string[] = [];
  if (smart && smart.category === "currency" && !smartError) {
    if (smart.provider) {
      smartInfoParts.push(smart.provider);
    }
    if (smart.rateDate) {
      smartInfoParts.push(
        t("currency.ratesPublished", { date: smart.rateDate }),
      );
    }
    const fetched = formatStamp(smart.lastSuccessAt, locale);
    if (fetched) {
      smartInfoParts.push(t("currency.fetched", { time: fetched }));
    }
  }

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

  return (
    <motion.div
      id={`lumen-result-${result.id}`}
      role="option"
      aria-selected={selected}
      data-selected={selected}
      data-kind={result.kind}
      data-match-source={contentExcerpt ? "content" : undefined}
      data-result-index={result.index}
      data-result-title={title}
      className={`result-item relative flex cursor-default items-center gap-3 rounded-[12px] px-3 ${
        isSmart
          ? "result-item--smart"
          : contentExcerpt
            ? "result-item--content"
            : "h-12"
      } ${isWeb ? "result-item--web" : ""}`}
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

      <ResultIcon
        spec={result.icon}
        imageSrc={result.iconData}
        faviconUrl={result.faviconUrl}
      />

      <span className="relative z-10 flex min-w-0 flex-1 flex-col justify-center gap-[2px]">
        <span className="result-title truncate text-[14.5px] font-medium leading-[19px] tracking-[-0.009em] text-[var(--text-primary)]">
          <HighlightedText text={title} terms={rowTerms} />
        </span>
        {contentExcerpt && (
          <span className="result-excerpt" title={contentExcerpt}>
            <HighlightedText text={contentExcerpt} terms={terms} />
          </span>
        )}
        <span
          className="result-subtitle truncate text-[12px] font-normal leading-[16px] text-[var(--text-secondary)]"
          title={result.realPath ?? subtitle}
        >
          <HighlightedText text={subtitle} terms={rowTerms} />
        </span>
        {smart && !smartError && smart.category === "currency" && (
          <span className="smart-footer">
            <span
              className={`smart-status smart-status--${smart.status ?? "unavailable"}`}
            >
              {t(currencyStatusKey(smart))}
            </span>
            {smartInfoParts.length > 0 && (
              <span className="smart-info truncate">
                {smartInfoParts.join(" · ")}
              </span>
            )}
          </span>
        )}
        {smart && !smartError && smart.category === "command" && (
          <span className="smart-hint">
            {t(
              smart.command?.severity === "info"
                ? "command.hintCopy"
                : smart.command?.requiresConfirmation
                  ? "command.hintConfirm"
                  : "command.hintRun",
            )}
          </span>
        )}
        {smart && !smartError && smart.category !== "currency" && smart.category !== "command" && smart.copyValue && (
          <span className="smart-hint">{t("smart.enterCopies")}</span>
        )}
      </span>

      <span className="relative z-10 flex shrink-0 items-center gap-2.5">
        {isWeb && result.thumbnailUrl && (
          <WebThumb key={result.thumbnailUrl} url={result.thumbnailUrl} />
        )}
        <span className="flex flex-col items-end gap-[4px]">
          {(contentExcerpt || reasonLabel) && (
            <span className="result-match-badge">
              {contentExcerpt ? t("search.match.content") : reasonLabel}
            </span>
          )}
          <span className="result-meta">{result.meta}</span>
          {fileExtraParts.length > 0 && (
            <span className="result-file-meta">{fileExtraParts.join(" · ")}</span>
          )}
        </span>
      </span>
    </motion.div>
  );
});
