import { AnimatePresence, motion } from "framer-motion";
import { memo, type RefObject } from "react";

import { useI18n } from "../i18n";
import type { ThemePreference } from "../types";
import {
  AppGlyphIcon,
  ClipboardIcon,
  CloseIcon,
  MoonIcon,
  SearchIcon,
  SunIcon,
  SystemThemeIcon,
} from "./icons";

interface SearchBarProps {
  query: string;
  onQueryChange: (value: string) => void;
  inputRef: RefObject<HTMLInputElement | null>;
  activeResultId?: string;
  themePreference: ThemePreference;
  themeLabel: string;
  nextThemeLabel: string;
  onCycleTheme: () => void;
  loading: boolean;
  settingsOpen: boolean;
  onToggleSettings: () => void;
  clipboardOpen: boolean;
  onToggleClipboard: () => void;
}

const ICON_SWAP = { duration: 0.15, ease: "easeOut" } as const;

export const SearchBar = memo(function SearchBar({
  query,
  onQueryChange,
  inputRef,
  activeResultId,
  themePreference,
  themeLabel,
  nextThemeLabel,
  onCycleTheme,
  loading,
  settingsOpen,
  onToggleSettings,
  clipboardOpen,
  onToggleClipboard,
}: SearchBarProps) {
  const { t } = useI18n();
  const ThemeIcon =
    themePreference === "system"
      ? SystemThemeIcon
      : themePreference === "light"
        ? SunIcon
        : MoonIcon;

  const themeTitle = t("toolbar.theme", {
    label: themeLabel,
    next: nextThemeLabel,
  });
  const settingsTitle = settingsOpen
    ? t("toolbar.settingsActive")
    : t("toolbar.settings");
  const clipboardTitle = clipboardOpen
    ? t("toolbar.clipboardActive")
    : t("toolbar.clipboard");

  return (
    <div className="search-row relative z-10 flex h-16 items-center gap-3.5 pl-[22px] pr-[15px]">
      <SearchIcon className="h-[22px] w-[22px] shrink-0 text-[var(--icon-muted)]" />

      <input
        ref={inputRef}
        id="lumen-search-input"
        className="search-input h-full min-w-0 flex-1 bg-transparent pr-1 text-[23px] font-normal leading-none tracking-[-0.018em] text-[var(--text-primary)] outline-none placeholder:text-[var(--placeholder)]"
        type="text"
        value={query}
        onChange={(event) => onQueryChange(event.target.value)}
        placeholder={t("search.placeholder")}
        aria-label={t("search.aria")}
        role="combobox"
        aria-expanded={Boolean(activeResultId)}
        aria-controls="lumen-results"
        aria-autocomplete="list"
        aria-activedescendant={activeResultId}
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
        enterKeyHint="go"
      />

      <div className="flex shrink-0 items-center gap-1">
        <AnimatePresence initial={false}>
          {loading && (
            <motion.span
              key="search-loading"
              role="status"
              aria-label={t("search.loading")}
              className="flex h-8 w-5 items-center justify-center"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.12, ease: "easeOut" }}
            >
              <span className="lumen-spinner" aria-hidden="true" />
            </motion.span>
          )}
        </AnimatePresence>

        <AnimatePresence initial={false}>
          {query.length > 0 && (
            <motion.button
              key="clear"
              type="button"
              tabIndex={-1}
              aria-label={t("search.clear")}
              title={t("search.clear")}
              className="clear-button flex h-6 w-6 items-center justify-center rounded-full text-[var(--control-text)]"
              initial={{ opacity: 0, scale: 0.72 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.72 }}
              transition={{ duration: 0.14, ease: "easeOut" }}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onQueryChange("")}
            >
              <CloseIcon className="h-[11px] w-[11px]" />
            </motion.button>
          )}
        </AnimatePresence>

        <button
          type="button"
          tabIndex={-1}
          className={`theme-button toolbar-button flex h-8 w-8 items-center justify-center rounded-full text-[var(--control-text)] ${
            clipboardOpen ? "is-active" : ""
          }`}
          aria-label={clipboardTitle}
          aria-pressed={clipboardOpen}
          title={clipboardTitle}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onToggleClipboard}
        >
          <ClipboardIcon className="h-[17px] w-[17px]" />
        </button>

        <button
          type="button"
          tabIndex={-1}
          className={`theme-button toolbar-button flex h-8 w-8 items-center justify-center rounded-full text-[var(--control-text)] ${
            settingsOpen ? "is-active" : ""
          }`}
          aria-label={settingsTitle}
          aria-pressed={settingsOpen}
          title={settingsTitle}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onToggleSettings}
        >
          <AppGlyphIcon name="gear" className="h-[17px] w-[17px]" />
        </button>

        <button
          type="button"
          tabIndex={-1}
          className="theme-button toolbar-button flex h-8 w-8 items-center justify-center rounded-full text-[var(--control-text)]"
          aria-label={themeTitle}
          title={themeTitle}
          onMouseDown={(event) => event.preventDefault()}
          onClick={onCycleTheme}
        >
          <AnimatePresence mode="wait" initial={false}>
            <motion.span
              key={themePreference}
              className="flex items-center justify-center"
              initial={{ opacity: 0, rotate: -28, scale: 0.8 }}
              animate={{ opacity: 1, rotate: 0, scale: 1 }}
              exit={{ opacity: 0, rotate: 28, scale: 0.8 }}
              transition={ICON_SWAP}
            >
              <ThemeIcon className="h-[17px] w-[17px]" />
            </motion.span>
          </AnimatePresence>
        </button>
      </div>
    </div>
  );
});
