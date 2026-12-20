import { AnimatePresence, motion, MotionConfig } from "framer-motion";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { EmptyState } from "./components/EmptyState";
import { SearchBar } from "./components/SearchBar";
import { SearchResults } from "./components/SearchResults";
import { AlertIcon, InfoIcon } from "./components/icons";
import { ActionBar, type ActionId } from "./features/actions/ActionBar";
import { ActionDialog } from "./features/actions/ActionDialog";
import { highlightTerms } from "./features/search/highlight";
import { SearchEmptyState } from "./features/search/SearchStates";
import { useLocalSearch } from "./features/search/useSearch";
import { QuickLookPanel } from "./features/quicklook/QuickLookPanel";
import {
  canPreviewResult,
  useQuickLook,
} from "./features/quicklook/useQuickLook";
import { SettingsPanel } from "./features/settings/SettingsPanel";
import { useKeyboardNavigation } from "./hooks/useKeyboardNavigation";
import { useTheme } from "./hooks/useTheme";
import { useWindowAutoResize } from "./hooks/useWindowAutoResize";
import {
  EASE_OUT,
  SHELL_CLOSE_TRANSITION,
  SHELL_OPEN_TRANSITION,
} from "./lib/motion";
import * as lumenApi from "./services/lumenService";
import { buildResponse } from "./services/searchService";
import {
  EVENT_DISMISS_REQUEST,
  EVENT_OPENED,
  bootstrapLumen,
  hideWindow,
  isTauriRuntime,
  listenToAppsUpdated,
  listenToIndexStatus,
  listenToLumenEvent,
  openResult,
} from "./services/windowService";
import type {
  DisplayResult,
  IndexStatus,
  SearchResponse,
  ToastMessage,
} from "./types";

const TOAST_DURATION_INFO = 4200;
const TOAST_DURATION_WARNING = 7500;

const EMPTY_RESPONSE: SearchResponse = { sections: [], flat: [] };

const DEFAULT_INDEX_STATUS: IndexStatus = {
  indexing: false,
  phase: "idle",
  currentRoot: null,
  filesIndexed: 0,
  rootsReady: 0,
  rootsTotal: 0,
  appsIndexed: 0,
  lastCompleted: null,
  error: null,
};

interface DialogState {
  mode: "rename" | "delete";
  result: DisplayResult;
}

export default function App() {
  const { preference, label, nextLabel, cycleTheme } = useTheme();
  const tauri = isTauriRuntime();

  // In Tauri the window stays hidden until the backend says it is visible.
  // In a normal browser preview the panel starts open.
  const [visible, setVisible] = useState(!tauri);
  const visibleRef = useRef(!tauri);

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [dialog, setDialog] = useState<DialogState | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [indexStatus, setIndexStatus] = useState<IndexStatus>(DEFAULT_INDEX_STATUS);
  const {
    state: quickLookState,
    open: openQuickLook,
    close: closeQuickLook,
    isOpen: quickLookOpen,
  } = useQuickLook();

  const inputRef = useRef<HTMLInputElement>(null);
  const shellRef = useRef<HTMLDivElement>(null);
  const hotkeyWarningRef = useRef<string | null>(null);
  const openingRef = useRef(false);
  const actionBusyRef = useRef(false);
  const toastIdRef = useRef(0);
  const lastCompletedRef = useRef<number | null>(null);

  const showToast = useCallback((tone: ToastMessage["tone"], text: string) => {
    toastIdRef.current += 1;
    setToast({ id: toastIdRef.current, tone, text });
  }, []);

  const handleSearchError = useCallback(
    (message: string) => showToast("warning", message),
    [showToast],
  );

  const hasQuery = query.trim().length > 0;
  const { localResults, loading } = useLocalSearch(
    query,
    tauri && !settingsOpen,
    refreshKey,
    handleSearchError,
  );

  const response = useMemo(
    () => (hasQuery ? buildResponse(localResults, query) : EMPTY_RESPONSE),
    [hasQuery, localResults, query],
  );
  const activeIndex = response.flat[selectedIndex] ? selectedIndex : 0;
  const selected = response.flat[activeIndex] ?? null;
  const terms = useMemo(
    () => (hasQuery ? highlightTerms(query) : []),
    [hasQuery, query],
  );

  const handleOpened = useCallback(() => {
    visibleRef.current = true;
    openingRef.current = false;
    setQuery("");
    setSelectedIndex(0);
    setSettingsOpen(false);
    setDialog(null);
    closeQuickLook();

    const warning = hotkeyWarningRef.current;
    if (warning) {
      toastIdRef.current += 1;
      setToast({ id: toastIdRef.current, tone: "warning", text: warning });
    } else {
      setToast(null);
    }
    setVisible(true);
  }, [closeQuickLook]);

  const requestClose = useCallback(() => {
    closeQuickLook();
    if (!visibleRef.current) {
      return;
    }
    visibleRef.current = false;
    setVisible(false);
  }, [closeQuickLook]);

  const handleQueryChange = useCallback((value: string) => {
    setQuery(value);
    setSelectedIndex(0);
    setToast(null);
    setDialog(null);
    closeQuickLook();
  }, [closeQuickLook]);

  const activateResult = useCallback(
    async (result: DisplayResult) => {
      if (openingRef.current) {
        return;
      }
      openingRef.current = true;

      try {
        if (!isTauriRuntime()) {
          if (result.kind === "web" && /^https?:\/\//i.test(result.target)) {
            window.open(result.target, "_blank", "noopener,noreferrer");
            requestClose();
            return;
          }
          showToast(
            "info",
            result.kind === "web"
              ? `“${result.title}” opens in your browser.`
              : "Local search and actions are available in the native Lumen app.",
          );
          return;
        }

        if (result.kind === "web") {
          const outcome = await openResult(result.title, result.target);
          if (outcome.opened) {
            requestClose();
          } else {
            showToast("info", outcome.message ?? `Could not open “${result.title}”.`);
          }
          return;
        }

        let ok = false;
        let message: string | null = null;
        if (result.kind === "application" && result.appId != null) {
          const outcome = await lumenApi.openApp(result.appId, false);
          ok = outcome.ok;
          message = outcome.message;
        } else if (result.realPath ?? result.target) {
          const outcome = await lumenApi.openFile(result.realPath ?? result.target);
          ok = outcome.ok;
          message = outcome.message;
        }
        if (ok) {
          requestClose();
        } else {
          showToast("warning", message ?? `Could not open “${result.title}”.`);
          setRefreshKey((key) => key + 1);
        }
      } catch (error) {
        console.error("Lumen: open failed", error);
        showToast("warning", `Could not open “${result.title}”.`);
      } finally {
        openingRef.current = false;
      }
    },
    [requestClose, showToast],
  );

  const handleOpenResult = useCallback(
    (result: DisplayResult) => {
      setSelectedIndex(result.index);
      void activateResult(result);
    },
    [activateResult],
  );

  const handleActivateSelected = useCallback(() => {
    if (selected && !settingsOpen) {
      void activateResult(selected);
    }
  }, [selected, settingsOpen, activateResult]);

  const handleToggleQuickLook = useCallback(() => {
    if (quickLookOpen) {
      closeQuickLook();
      return;
    }
    if (!settingsOpen && !dialog && canPreviewResult(selected)) {
      openQuickLook(selected);
    }
  }, [
    quickLookOpen,
    closeQuickLook,
    openQuickLook,
    settingsOpen,
    dialog,
    selected,
  ]);

  const handleAction = useCallback(
    async (action: ActionId, result: DisplayResult) => {
      if (action === "open") {
        void activateResult(result);
        return;
      }
      if (!tauri || actionBusyRef.current) {
        return;
      }
      actionBusyRef.current = true;
      setActionBusy(true);
      const path = result.realPath ?? result.target;
      try {
        let ok = true;
        let message: string | null = null;
        let info: string | null = null;

        if (result.kind === "application") {
          if (result.appId == null) {
            showToast("warning", "This application is no longer in the catalog.");
            return;
          }
          if (action === "admin") {
            const outcome = await lumenApi.openApp(result.appId, true);
            ok = outcome.ok;
            message = outcome.message;
          } else if (action === "reveal") {
            const outcome = await lumenApi.openAppLocation(result.appId);
            ok = outcome.ok;
            message = outcome.message;
          }
        } else if (action === "reveal") {
          const outcome = await lumenApi.openFileLocation(path);
          ok = outcome.ok;
          message = outcome.message;
        } else if (action === "copyPath") {
          const outcome = await lumenApi.copyPath(path);
          ok = outcome.ok;
          message = outcome.message;
          info = "Path copied to clipboard.";
        } else if (action === "copyFile") {
          const outcome = await lumenApi.copyFile(path);
          ok = outcome.ok;
          message = outcome.message;
          info = "Item copied to clipboard.";
        } else if (action === "rename") {
          closeQuickLook();
          setDialog({ mode: "rename", result });
          return;
        } else if (action === "delete") {
          closeQuickLook();
          setDialog({ mode: "delete", result });
          return;
        }

        if (!ok) {
          showToast("warning", message ?? "The action could not be completed.");
          return;
        }
        if (action === "admin" || action === "reveal") {
          requestClose();
        } else if (info) {
          showToast("info", info);
        }
      } catch (error) {
        console.error("Lumen: action failed", error);
        showToast("warning", "The action could not be completed.");
      } finally {
        actionBusyRef.current = false;
        setActionBusy(false);
      }
    },
    [activateResult, closeQuickLook, requestClose, showToast, tauri],
  );

  const handleDialogConfirm = useCallback(
    async (value: string): Promise<string | null> => {
      if (!dialog) {
        return null;
      }
      const path = dialog.result.realPath ?? dialog.result.target;
      try {
        if (dialog.mode === "rename") {
          const outcome = await lumenApi.renameFile(path, value);
          if (!outcome.ok) {
            return outcome.message ?? "Could not rename this item.";
          }
          setDialog(null);
          setSelectedIndex(0);
          setRefreshKey((key) => key + 1);
          showToast("info", `Renamed to “${value.trim()}”.`);
          return null;
        }
        const outcome = await lumenApi.deleteFile(path);
        if (!outcome.ok) {
          return outcome.message ?? "Could not delete this item.";
        }
        setDialog(null);
        setSelectedIndex(0);
        setRefreshKey((key) => key + 1);
        showToast("info", `Moved “${dialog.result.title}” to the Recycle Bin.`);
        return null;
      } catch (error) {
        console.error("Lumen: file action failed", error);
        return "The action could not be completed.";
      }
    },
    [dialog, showToast],
  );

  const handleExitComplete = useCallback(() => {
    if (isTauriRuntime() && !visibleRef.current) {
      void hideWindow();
    }
  }, []);

  // Connect to the native shell (or emulate Alt+Space in a browser preview).
  useEffect(() => {
    if (!tauri) {
      const handleBrowserShortcut = (event: KeyboardEvent) => {
        if (event.altKey && event.code === "Space") {
          event.preventDefault();
          if (visibleRef.current) {
            requestClose();
          } else {
            handleOpened();
          }
        }
      };
      window.addEventListener("keydown", handleBrowserShortcut);
      return () => window.removeEventListener("keydown", handleBrowserShortcut);
    }

    let disposed = false;
    let cleanup: (() => void) | null = null;

    const connect = async () => {
      try {
        const offOpened = await listenToLumenEvent(EVENT_OPENED, handleOpened);
        const offDismiss = await listenToLumenEvent(
          EVENT_DISMISS_REQUEST,
          requestClose,
        );
        const offStatus = await listenToIndexStatus((status) => {
          setIndexStatus(status);
        });
        const offApps = await listenToAppsUpdated(() => {
          setRefreshKey((key) => key + 1);
        });

        if (disposed) {
          offOpened();
          offDismiss();
          offStatus();
          offApps();
          return;
        }
        cleanup = () => {
          offOpened();
          offDismiss();
          offStatus();
          offApps();
        };

        const boot = await bootstrapLumen();
        if (disposed) {
          return;
        }
        setIndexStatus(boot.indexStatus);
        lastCompletedRef.current = boot.indexStatus.lastCompleted;

        if (!boot.hotkey.registered) {
          hotkeyWarningRef.current = `${boot.hotkey.shortcut} is already in use by another app. Close that app, then restart Lumen.`;
        }

        // Covers a fast shortcut press during startup, before listeners existed.
        if (boot.windowVisible && !visibleRef.current) {
          handleOpened();
        }
      } catch (error) {
        console.error("Lumen: frontend bootstrap failed", error);
      }
    };

    void connect();
    return () => {
      disposed = true;
      cleanup?.();
    };
  }, [tauri, handleOpened, requestClose]);

  // Refresh visible results when a background scan or reconcile completes.
  useEffect(() => {
    const completed = indexStatus.lastCompleted;
    if (
      completed &&
      lastCompletedRef.current !== null &&
      completed !== lastCompletedRef.current
    ) {
      setRefreshKey((key) => key + 1);
    }
    if (completed) {
      lastCompletedRef.current = completed;
    }
  }, [indexStatus.lastCompleted]);

  // The input always receives focus as soon as the panel becomes visible.
  useEffect(() => {
    if (!visible) {
      return;
    }
    const frame = window.requestAnimationFrame(() => {
      inputRef.current?.focus({ preventScroll: true });
    });
    return () => window.cancelAnimationFrame(frame);
  }, [visible]);

  // Escape closes settings (when open) without hiding Lumen.
  useEffect(() => {
    if (!visible || !settingsOpen || dialog) {
      return;
    }
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        setSettingsOpen(false);
        window.requestAnimationFrame(() => {
          inputRef.current?.focus({ preventScroll: true });
        });
      }
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [visible, settingsOpen, dialog]);

  // Keep the native window height equal to the rendered panel.
  useWindowAutoResize(shellRef, visible);

  useKeyboardNavigation({
    active: visible && !settingsOpen && !dialog,
    itemCount: response.flat.length,
    selectedIndex: activeIndex,
    inputRef,
    onSelectIndex: setSelectedIndex,
    onActivate: handleActivateSelected,
    onEscape: requestClose,
    quickLookOpen,
    canPreviewSelected: canPreviewResult(selected) && !settingsOpen && !dialog,
    onToggleQuickLook: handleToggleQuickLook,
    onCloseQuickLook: closeQuickLook,
  });

  useEffect(() => {
    if (!toast) {
      return;
    }
    const duration =
      toast.tone === "warning" ? TOAST_DURATION_WARNING : TOAST_DURATION_INFO;
    const timer = window.setTimeout(() => {
      setToast((current) => (current?.id === toast.id ? null : current));
    }, duration);
    return () => window.clearTimeout(timer);
  }, [toast]);

  return (
    <MotionConfig reducedMotion="user">
      <div className="app-root relative flex w-full justify-center">
        <AnimatePresence initial={false} onExitComplete={handleExitComplete}>
          {visible && (
            <motion.div
              key="lumen-shell"
              ref={shellRef}
              className="lumen-panel relative w-full overflow-hidden"
              initial={{ opacity: 0, scale: 0.965, y: 8 }}
              animate={{
                opacity: 1,
                scale: 1,
                y: 0,
                transition: SHELL_OPEN_TRANSITION,
              }}
              exit={{
                opacity: 0,
                scale: 0.975,
                y: -2,
                transition: SHELL_CLOSE_TRANSITION,
              }}
            >
              <SearchBar
                query={query}
                onQueryChange={handleQueryChange}
                inputRef={inputRef}
                activeResultId={
                  !settingsOpen && selected ? `lumen-result-${selected.id}` : undefined
                }
                themePreference={preference}
                themeLabel={label}
                nextThemeLabel={nextLabel}
                onCycleTheme={cycleTheme}
                loading={loading}
                settingsOpen={settingsOpen}
                onToggleSettings={() => {
                  closeQuickLook();
                  setSettingsOpen((open) => !open);
                  setDialog(null);
                  window.requestAnimationFrame(() => {
                    inputRef.current?.focus({ preventScroll: true });
                  });
                }}
              />

              <div className="relative z-10">
                <AnimatePresence mode="popLayout" initial={false}>
                  {settingsOpen ? (
                    <motion.div
                      key="settings"
                      initial={{ opacity: 0, y: -4 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0 }}
                      transition={{ duration: 0.16, ease: EASE_OUT }}
                    >
                      <SettingsPanel
                        status={indexStatus}
                        onClose={() => {
                          setSettingsOpen(false);
                          setRefreshKey((key) => key + 1);
                          window.requestAnimationFrame(() => {
                            inputRef.current?.focus({ preventScroll: true });
                          });
                        }}
                        onToast={showToast}
                        onDataChanged={() => setRefreshKey((key) => key + 1)}
                      />
                    </motion.div>
                  ) : hasQuery ? (
                    <motion.div
                      key="results"
                      className={`results-region${quickLookOpen ? " results-region--compact" : ""}`}
                      initial={{ opacity: 0, y: -4 }}
                      animate={{ opacity: 1, y: 0 }}
                      exit={{ opacity: 0 }}
                      transition={{ duration: 0.16, ease: EASE_OUT }}
                    >
                      {response.flat.length > 0 ? (
                        <SearchResults
                          sections={response.sections}
                          selectedIndex={activeIndex}
                          highlightTerms={terms}
                          onSelect={setSelectedIndex}
                          onOpen={handleOpenResult}
                          compact={quickLookOpen}
                          interactive={!quickLookOpen}
                        />
                      ) : (
                        <SearchEmptyState
                          query={query}
                          loading={loading}
                          indexing={indexStatus.indexing}
                          indexedCount={indexStatus.filesIndexed}
                        />
                      )}
                    </motion.div>
                  ) : (
                    <motion.div
                      key="empty"
                      initial={{ opacity: 0 }}
                      animate={{ opacity: 1 }}
                      exit={{ opacity: 0 }}
                      transition={{ duration: 0.14, ease: EASE_OUT }}
                    >
                      <EmptyState indexStatus={indexStatus} />
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>

              <AnimatePresence initial={false}>
                {quickLookState && (
                  <motion.div
                    key="quicklook"
                    className="quicklook-reveal relative z-10"
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: "auto", opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={{
                      height: { duration: 0.2, ease: EASE_OUT },
                      opacity: { duration: 0.14, ease: EASE_OUT },
                    }}
                    style={{ overflow: "hidden" }}
                  >
                    <QuickLookPanel
                      state={quickLookState}
                      onClose={closeQuickLook}
                      onOpen={(target) => void activateResult(target)}
                      onReveal={(target) => void handleAction("reveal", target)}
                    />
                  </motion.div>
                )}
              </AnimatePresence>

              {hasQuery &&
                !settingsOpen &&
                !dialog &&
                selected &&
                selected.kind !== "web" && (
                  <ActionBar
                    result={selected}
                    busy={actionBusy}
                    onAction={(action, result) => void handleAction(action, result)}
                  />
                )}

              <AnimatePresence initial={false}>
                {toast && (
                  <motion.div
                    key="toast"
                    role="status"
                    aria-live="polite"
                    className="toast relative z-10 flex h-9 items-center gap-2.5 px-5 text-[12px] font-medium tracking-[-0.004em] text-[var(--text-secondary)]"
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.16, ease: EASE_OUT }}
                  >
                    {toast.tone === "warning" ? (
                      <AlertIcon className="h-4 w-4 shrink-0 text-[var(--accent)]" />
                    ) : (
                      <InfoIcon className="h-4 w-4 shrink-0 text-[var(--accent)]" />
                    )}
                    <span className="truncate" title={toast.text}>
                      {toast.text}
                    </span>
                  </motion.div>
                )}
              </AnimatePresence>

              {dialog && (
                <ActionDialog
                  mode={dialog.mode}
                  result={dialog.result}
                  onCancel={() => {
                    setDialog(null);
                    window.requestAnimationFrame(() => {
                      inputRef.current?.focus({ preventScroll: true });
                    });
                  }}
                  onConfirm={handleDialogConfirm}
                />
              )}
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </MotionConfig>
  );
}
