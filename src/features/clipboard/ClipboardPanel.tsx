import { useCallback, useEffect, useRef, useState } from "react";

import { AppGlyphIcon, CloseIcon, CopyIcon, PinIcon, SearchIcon, TrashIcon } from "../../components/icons";
import { useI18n, type StringKey } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import { isTauriRuntime, listenToClipboardUpdated } from "../../services/windowService";
import type { ClipboardEntry, ClipboardSettings, ToastMessage } from "../../types";

interface ClipboardPanelProps {
  onClose: () => void;
  onOpenSettings: () => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

function kindLabel(kind: string, t: (key: StringKey) => string): string {
  if (kind === "image") return t("clipboard.kind.image");
  if (kind === "files") return t("clipboard.kind.files");
  return t("clipboard.kind.text");
}

function glyphFor(kind: string): "notepad" | "photos" | "folder" {
  if (kind === "image") return "photos";
  if (kind === "files") return "folder";
  return "notepad";
}

function baseName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

function relativeTime(
  seconds: number,
  locale: string,
  t: (key: StringKey, vars?: Record<string, string | number>) => string,
): string {
  const now = Math.floor(Date.now() / 1000);
  const diff = Math.max(0, now - seconds);
  if (diff < 60) return t("clipboard.justNow");
  if (diff < 3600) return t("clipboard.minutesAgo", { n: Math.floor(diff / 60) });
  if (diff < 86400) return t("clipboard.hoursAgo", { n: Math.floor(diff / 3600) });
  if (diff < 7 * 86400) return t("clipboard.daysAgo", { n: Math.floor(diff / 86400) });
  try {
    return new Intl.DateTimeFormat(locale, { day: "2-digit", month: "short" }).format(
      new Date(seconds * 1000),
    );
  } catch {
    return new Date(seconds * 1000).toLocaleDateString();
  }
}

/**
 * Clipboard History panel. It replaces the results area while open and stays
 * inside the same Lumen window (clicks here never close Lumen). All data is
 * read from the local SQLite history.
 */
export function ClipboardPanel({
  onClose,
  onOpenSettings,
  onToast,
}: ClipboardPanelProps) {
  const { t, locale } = useI18n();
  const tauri = isTauriRuntime();
  const [filter, setFilter] = useState("");
  const [entries, setEntries] = useState<ClipboardEntry[]>([]);
  const [settings, setSettings] = useState<ClipboardSettings | null>(null);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [images, setImages] = useState<Record<number, string>>({});
  const [loading, setLoading] = useState(tauri);
  const [busy, setBusy] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const filterRef = useRef<HTMLInputElement>(null);
  const sequence = useRef(0);
  const confirmTimer = useRef<number | null>(null);

  const load = useCallback(
    async (activeFilter: string) => {
      if (!tauri) {
        setLoading(false);
        return;
      }
      sequence.current += 1;
      const id = sequence.current;
      try {
        const query = activeFilter.trim();
        const [list, nextSettings] = await Promise.all([
          lumenApi.clipboardHistoryList(query || undefined),
          lumenApi.clipboardGetSettings(),
        ]);
        if (id !== sequence.current) {
          return;
        }
        setEntries(list);
        setSettings(nextSettings);
        setLoading(false);
        setSelectedId((current) =>
          current != null && list.some((entry) => entry.id === current)
            ? current
            : (list[0]?.id ?? null),
        );
      } catch (error) {
        console.error("Lumen: clipboard history load failed", error);
        if (id === sequence.current) {
          setLoading(false);
        }
      }
    },
    [tauri],
  );

  // Focus the filter field as soon as the panel opens.
  useEffect(() => {
    const frame = window.requestAnimationFrame(() => {
      filterRef.current?.focus({ preventScroll: true });
    });
    return () => window.cancelAnimationFrame(frame);
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => void load(filter), 100);
    return () => window.clearTimeout(timer);
  }, [filter, load]);

  // Live updates: new captures, pins, deletes or setting changes.
  useEffect(() => {
    if (!tauri) {
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenToClipboardUpdated(() => {
      void load(filter);
    }).then((off) => {
      if (disposed) {
        off();
      } else {
        unlisten = off;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [tauri, filter, load]);

  useEffect(
    () => () => {
      if (confirmTimer.current !== null) {
        window.clearTimeout(confirmTimer.current);
      }
    },
    [],
  );

  const selected = entries.find((entry) => entry.id === selectedId) ?? null;

  // Decode the PNG of the selected image entry on demand.
  useEffect(() => {
    if (!tauri || !selected || selected.kind !== "image" || !selected.hasImage) {
      return;
    }
    const id = selected.id;
    if (images[id] !== undefined) {
      return;
    }
    let cancelled = false;
    lumenApi
      .clipboardEntryImage(id)
      .then((url) => {
        if (!cancelled && url) {
          setImages((previous) => ({ ...previous, [id]: url }));
        }
      })
      .catch((error) => console.warn("Lumen: clipboard image failed", error));
    return () => {
      cancelled = true;
    };
  }, [tauri, selected, images]);

  const copySelected = useCallback(
    async (entry: ClipboardEntry | null) => {
      if (!entry || busy) {
        return;
      }
      if (!tauri) {
        onToast("info", t("clipboard.nativeOnly"));
        return;
      }
      setBusy(true);
      try {
        const outcome = await lumenApi.clipboardEntryCopy(entry.id);
        if (outcome.ok) {
          onToast("info", t("clipboard.copied"));
          void load(filter);
        } else {
          onToast("warning", outcome.message ?? t("clipboard.copyFailed"));
        }
      } catch (error) {
        console.error("Lumen: clipboard copy failed", error);
        onToast("warning", t("clipboard.copyFailed"));
      } finally {
        setBusy(false);
      }
    },
    [busy, filter, load, onToast, t, tauri],
  );

  const togglePin = useCallback(
    async (entry: ClipboardEntry) => {
      if (!tauri) {
        return;
      }
      try {
        await lumenApi.clipboardEntrySetPinned(entry.id, !entry.pinned);
        setEntries((previous) =>
          previous.map((item) =>
            item.id === entry.id ? { ...item, pinned: !item.pinned } : item,
          ),
        );
        void load(filter);
      } catch (error) {
        console.error("Lumen: clipboard pin failed", error);
        onToast("warning", t("clipboard.pinFailed"));
      }
    },
    [filter, load, onToast, t, tauri],
  );

  const removeEntry = useCallback(
    async (entry: ClipboardEntry) => {
      if (!tauri) {
        return;
      }
      try {
        await lumenApi.clipboardEntryDelete(entry.id);
        onToast("info", t("clipboard.deleted"));
        void load(filter);
      } catch (error) {
        console.error("Lumen: clipboard delete failed", error);
        onToast("warning", t("clipboard.deleteFailed"));
      }
    },
    [filter, load, onToast, t, tauri],
  );

  const clearAll = useCallback(async () => {
    if (!tauri) {
      return;
    }
    if (!confirmClear) {
      setConfirmClear(true);
      if (confirmTimer.current !== null) {
        window.clearTimeout(confirmTimer.current);
      }
      confirmTimer.current = window.setTimeout(() => setConfirmClear(false), 3500);
      return;
    }
    setConfirmClear(false);
    try {
      await lumenApi.clipboardHistoryClear();
      setEntries([]);
      setSelectedId(null);
      setImages({});
      onToast("info", t("clipboard.cleared"));
      void load(filter);
    } catch (error) {
      console.error("Lumen: clipboard clear failed", error);
      onToast("warning", t("clipboard.clearFailed"));
    }
  }, [confirmClear, filter, load, onToast, t, tauri]);

  // Keyboard: arrows move the selection, Enter copies, Escape closes the panel.
  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.keyCode === 229) {
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }
      const target = event.target as HTMLElement | null;
      const inFilter = target === filterRef.current;
      const inField = Boolean(
        target?.closest("input, textarea, [contenteditable='true']"),
      );
      if (inField && !inFilter) {
        return;
      }
      if ((event.key === "ArrowDown" || event.key === "ArrowUp") && entries.length > 0) {
        event.preventDefault();
        const index = entries.findIndex((entry) => entry.id === selectedId);
        const next =
          event.key === "ArrowDown"
            ? Math.min(entries.length - 1, (index < 0 ? -1 : index) + 1)
            : Math.max(0, index - 1);
        setSelectedId(entries[next].id);
        return;
      }
      if (event.key === "Enter" && !(target?.tagName === "BUTTON")) {
        event.preventDefault();
        void copySelected(selected);
      }
    };
    window.addEventListener("keydown", handleKey, true);
    return () => window.removeEventListener("keydown", handleKey, true);
  }, [entries, selectedId, selected, copySelected, onClose]);

  const monitoringOff = tauri && settings !== null && !settings.enabled;

  const renderDetail = (entry: ClipboardEntry) => {
    const sourceText = entry.sourceApp
      ? t("clipboard.sourceApp", { app: entry.sourceApp })
      : null;
    const stamp = relativeTime(entry.createdAt, locale, t);
    const metaParts = [kindLabel(entry.kind, t), sourceText, stamp].filter(Boolean);
    return (
      <div className="clipboard-detail" aria-label={t("clipboard.detailTitle")}>
        <div className="clipboard-detail-head">
          <span className="clipboard-detail-meta">{metaParts.join(" · ")}</span>
        </div>
        <div className="clipboard-preview">
          {entry.kind === "image" ? (
            images[entry.id] ? (
              <img
                className="clipboard-image"
                src={images[entry.id]}
                alt={t("clipboard.imageAlt")}
                draggable={false}
              />
            ) : (
              <span className="lumen-spinner" aria-hidden="true" />
            )
          ) : entry.kind === "files" ? (
            <ul className="clipboard-files">
              {entry.filePaths.map((path) => (
                <li key={path} title={path}>
                  <AppGlyphIcon name="folder" className="h-[14px] w-[14px]" />
                  <span className="truncate">{baseName(path)}</span>
                </li>
              ))}
            </ul>
          ) : (
            <pre className="clipboard-text">{entry.text ?? entry.preview}</pre>
          )}
        </div>
        <div className="clipboard-actions">
          <button
            type="button"
            tabIndex={-1}
            className="clipboard-action clipboard-action--primary"
            disabled={busy}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => void copySelected(entry)}
          >
            <CopyIcon className="h-[14px] w-[14px]" />
            {t("clipboard.copy")}
          </button>
          <button
            type="button"
            tabIndex={-1}
            className={`clipboard-action ${entry.pinned ? "is-active" : ""}`}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => void togglePin(entry)}
          >
            <PinIcon filled={entry.pinned} className="h-[14px] w-[14px]" />
            {entry.pinned ? t("clipboard.unpin") : t("clipboard.pin")}
          </button>
          <button
            type="button"
            tabIndex={-1}
            className="clipboard-action clipboard-action--danger"
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => void removeEntry(entry)}
          >
            <TrashIcon className="h-[14px] w-[14px]" />
            {t("clipboard.delete")}
          </button>
        </div>
      </div>
    );
  };

  return (
    <div
      className="clipboard-panel relative z-10 flex flex-col"
      role="dialog"
      aria-label={t("clipboard.title")}
    >
      <div className="clipboard-toolbar flex items-center gap-2 px-4 pb-2 pt-2.5">
        <div className="clipboard-search flex h-8 min-w-0 flex-1 items-center gap-2 rounded-[9px] px-2.5">
          <SearchIcon className="h-[14px] w-[14px] shrink-0 text-[var(--icon-muted)]" />
          <input
            ref={filterRef}
            id="lumen-clipboard-filter"
            className="clipboard-filter h-full min-w-0 flex-1 bg-transparent text-[12.5px] text-[var(--text-primary)] outline-none placeholder:text-[var(--placeholder)]"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder={t("clipboard.searchPlaceholder")}
            aria-label={t("clipboard.filterAria")}
            spellCheck={false}
            autoComplete="off"
          />
          {filter.length > 0 && (
            <button
              type="button"
              tabIndex={-1}
              className="clipboard-filter-clear flex h-5 w-5 items-center justify-center rounded-full"
              aria-label={t("search.clear")}
              title={t("search.clear")}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => {
                setFilter("");
                filterRef.current?.focus({ preventScroll: true });
              }}
            >
              <CloseIcon className="h-[9px] w-[9px]" />
            </button>
          )}
        </div>
        <button
          type="button"
          tabIndex={-1}
          className={`clipboard-clear ${confirmClear ? "is-confirm" : ""}`}
          disabled={!tauri || entries.length === 0}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => void clearAll()}
        >
          {confirmClear ? t("clipboard.confirmClear") : t("clipboard.clearAll")}
        </button>
      </div>

      {monitoringOff && (
        <div className="clipboard-banner">
          <span className="min-w-0 flex-1">{t("clipboard.monitoringOff")}</span>
          <button
            type="button"
            tabIndex={-1}
            className="settings-link"
            onMouseDown={(event) => event.preventDefault()}
            onClick={onOpenSettings}
          >
            {t("clipboard.settings")}
          </button>
        </div>
      )}

      {!tauri ? (
        <div className="clipboard-empty">{t("clipboard.nativeOnly")}</div>
      ) : loading ? (
        <div className="clipboard-empty" role="status">
          <span className="lumen-spinner" aria-hidden="true" />
          <span>{t("clipboard.loading")}</span>
        </div>
      ) : entries.length === 0 ? (
        <div className="clipboard-empty">
          {filter.trim() ? t("clipboard.noMatches") : t("clipboard.empty")}
        </div>
      ) : (
        <div className="clipboard-content flex min-h-0">
          <div
            className="clipboard-list"
            role="listbox"
            aria-label={t("clipboard.title")}
          >
            {entries.map((entry) => {
              const source = entry.sourceApp
                ? t("clipboard.sourceApp", { app: entry.sourceApp })
                : null;
              const subParts = [
                kindLabel(entry.kind, t),
                source,
                relativeTime(entry.updatedAt, locale, t),
              ].filter(Boolean);
              const rowTitle =
                entry.preview.trim() ||
                (entry.kind === "image"
                  ? `${entry.imageWidth} × ${entry.imageHeight}`
                  : kindLabel(entry.kind, t));
              return (
                <div
                  key={entry.id}
                  role="option"
                  aria-selected={entry.id === selectedId}
                  data-clipboard-id={entry.id}
                  data-clipboard-kind={entry.kind}
                  className={`clipboard-row ${entry.id === selectedId ? "is-selected" : ""}`}
                  onClick={() => setSelectedId(entry.id)}
                  onDoubleClick={() => void copySelected(entry)}
                >
                  <span className={`clipboard-glyph clipboard-glyph--${entry.kind}`}>
                    <AppGlyphIcon
                      name={glyphFor(entry.kind)}
                      className="h-[15px] w-[15px]"
                    />
                  </span>
                  <span className="clipboard-row-main">
                    <span className="clipboard-row-title">{rowTitle}</span>
                    <span className="clipboard-row-sub">{subParts.join(" · ")}</span>
                  </span>
                  {entry.pinned && (
                    <span className="clipboard-row-pin" title={t("clipboard.pinned")}>
                      <PinIcon filled className="h-[12px] w-[12px]" />
                    </span>
                  )}
                  <button
                    type="button"
                    tabIndex={-1}
                    className="clipboard-row-delete"
                    aria-label={t("clipboard.delete")}
                    title={t("clipboard.delete")}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={(event) => {
                      event.stopPropagation();
                      void removeEntry(entry);
                    }}
                  >
                    <TrashIcon className="h-[13px] w-[13px]" />
                  </button>
                </div>
              );
            })}
          </div>
          {selected && renderDetail(selected)}
        </div>
      )}

      <div className="clipboard-footer flex items-center justify-between gap-3 px-4 py-2">
        <span className="clipboard-footer-note truncate">
          {t("clipboard.savedLocally")}
          {settings
            ? ` · ${
                settings.enabled
                  ? t("clipboard.retentionNote", { days: settings.retentionDays })
                  : t("clipboard.noRetention")
              }`
            : ""}
        </span>
        <button
          type="button"
          tabIndex={-1}
          className="settings-link"
          onMouseDown={(event) => event.preventDefault()}
          onClick={onOpenSettings}
        >
          {t("clipboard.settings")}
        </button>
      </div>
    </div>
  );
}
