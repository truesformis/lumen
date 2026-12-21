import { AnimatePresence, motion, MotionConfig } from "framer-motion";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { EmptyState } from "./components/EmptyState";
import { SearchBar } from "./components/SearchBar";
import { SearchResults } from "./components/SearchResults";
import { AlertIcon, InfoIcon } from "./components/icons";
import { ActionBar } from "./features/actions/ActionBar";
import {
  ActionDialog,
  type DialogMode,
} from "./features/actions/ActionDialog";
import { ContextMenu } from "./features/actions/ContextMenu";
import {
  buildActions,
  type ActionId,
} from "./features/actions/actionModel";
import { highlightTerms } from "./features/search/highlight";
import { SearchEmptyState } from "./features/search/SearchStates";
import { useLocalSearch } from "./features/search/useSearch";
import { QuickLookPanel } from "./features/quicklook/QuickLookPanel";
import {
  canPreviewResult,
  useQuickLook,
} from "./features/quicklook/useQuickLook";
import { SettingsPanel } from "./features/settings/SettingsPanel";
import { useActionShortcuts } from "./hooks/useActionShortcuts";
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
  AppActionInfo,
  DisplayResult,
  FileActionOutcome,
  IndexStatus,
  SearchResponse,
  ToastMessage,
} from "./types";

const TOAST_DURATION_INFO = 4200;
const TOAST_DURATION_WARNING = 7500;
const TOAST_DURATION_ACTION = 9000;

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
  mode: DialogMode;
  result: DisplayResult;
}

interface MenuState {
  result: DisplayResult;
  x: number;
  y: number;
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
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [busyLabel, setBusyLabel] = useState<string | null>(null);
  const [clipboardHasFiles, setClipboardHasFiles] = useState(false);
  const [appActions, setAppActions] = useState<{
    appId: number;
    info: AppActionInfo;
  } | null>(null);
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

  const showToast = useCallback(
    (
      tone: ToastMessage["tone"],
      text: string,
      options?: { actionLabel?: string; onAction?: () => void },
    ) => {
      toastIdRef.current += 1;
      setToast({ id: toastIdRef.current, tone, text, ...options });
    },
    [],
  );

  const refreshClipboard = useCallback(async () => {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      setClipboardHasFiles(await lumenApi.clipboardHasFiles());
    } catch {
      setClipboardHasFiles(false);
    }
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
  const selectedAppActions: AppActionInfo | null =
    selected?.kind === "application" &&
    selected.appId != null &&
    appActions?.appId === selected.appId
      ? appActions.info
      : null;
  const menuActions = useMemo(
    () =>
      menu
        ? buildActions({
            result: menu.result,
            appActions:
              menu.result.kind === "application" &&
              menu.result.appId != null &&
              appActions?.appId === menu.result.appId
                ? appActions.info
                : null,
            clipboardHasFiles,
          })
        : [],
    [menu, appActions, clipboardHasFiles],
  );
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
    setMenu(null);
    closeQuickLook();
    void refreshClipboard();

    const warning = hotkeyWarningRef.current;
    if (warning) {
      toastIdRef.current += 1;
      setToast({ id: toastIdRef.current, tone: "warning", text: warning });
    } else {
      setToast(null);
    }
    setVisible(true);
  }, [closeQuickLook, refreshClipboard]);

  const requestClose = useCallback(() => {
    setMenu(null);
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
    setMenu(null);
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

  const closeMenu = useCallback((restoreFocus = true) => {
    setMenu(null);
    if (restoreFocus) {
      window.requestAnimationFrame(() => {
        inputRef.current?.focus({ preventScroll: true });
      });
    }
  }, []);

  const openContextMenuAt = useCallback(
    (result: DisplayResult, clientX: number, clientY: number) => {
      const shell = shellRef.current;
      if (!shell || result.kind === "web") {
        return;
      }
      const rect = shell.getBoundingClientRect();
      closeQuickLook();
      setDialog(null);
      setSelectedIndex(result.index);
      setMenu({
        result,
        x: clientX - rect.left,
        y: clientY - rect.top,
      });
      void refreshClipboard();
    },
    [closeQuickLook, refreshClipboard],
  );

  const handleMoreActions = useCallback(
    (point: { x: number; y: number }, result: DisplayResult) => {
      closeQuickLook();
      setSelectedIndex(result.index);
      setMenu({ result, x: point.x, y: point.y });
      void refreshClipboard();
    },
    [closeQuickLook, refreshClipboard],
  );

  const handleToggleQuickLook = useCallback(() => {
    if (quickLookOpen) {
      closeQuickLook();
      return;
    }
    if (!settingsOpen && !dialog && !menu && canPreviewResult(selected)) {
      openQuickLook(selected);
    }
  }, [
    quickLookOpen,
    closeQuickLook,
    openQuickLook,
    settingsOpen,
    dialog,
    menu,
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
      if (
        action === "rename" ||
        action === "delete" ||
        action === "deletePermanent"
      ) {
        if (result.kind === "web" || result.kind === "application") {
          return;
        }
        closeQuickLook();
        setMenu(null);
        const mode: DialogMode =
          action === "rename"
            ? "rename"
            : action === "delete"
              ? "delete"
              : "deletePermanent";
        setDialog({ mode, result });
        return;
      }
      if (result.kind === "web") {
        return;
      }

      actionBusyRef.current = true;
      setActionBusy(true);
      setMenu(null);
      const path = result.realPath ?? result.target;
      const isApp = result.kind === "application";
      let label: string | null = null;
      if (action === "duplicate") label = "Duplicating…";
      else if (action === "compress") label = "Compressing…";
      else if (action === "extract") label = "Extracting…";
      else if (action === "paste") label = "Pasting…";
      else if (action === "shortcut") label = "Creating shortcut…";
      else if (
        action === "copy" ||
        action === "cut" ||
        action === "copyPath" ||
        action === "copyFilename" ||
        action === "copyExecutablePath"
      ) {
        label = "Copying…";
      } else if (!isApp) {
        label = "Working…";
      }
      setBusyLabel(label);

      try {
        let ok = true;
        let message: string | null = null;
        let info: string | null = null;
        let closeAfter = false;
        let refresh = false;

        if (isApp) {
          if (result.appId == null) {
            showToast("warning", "This application is no longer in the catalog.");
            return;
          }
          if (action === "admin") {
            const outcome = await lumenApi.openApp(result.appId, true);
            ok = outcome.ok;
            message = outcome.message;
            closeAfter = ok;
          } else if (action === "reveal") {
            const outcome = await lumenApi.openAppLocation(result.appId);
            ok = outcome.ok;
            message = outcome.message;
            closeAfter = ok;
          } else if (action === "copyExecutablePath") {
            const outcome = await lumenApi.copyAppExecutablePath(result.appId);
            ok = outcome.ok;
            message = outcome.message;
            info = "Executable path copied to clipboard.";
            if (ok) await refreshClipboard();
          } else if (action === "properties" || action === "appProperties") {
            const outcome = await lumenApi.showAppProperties(result.appId);
            ok = outcome.ok;
            message = outcome.message;
            closeAfter = ok;
          } else {
            return;
          }
        } else {
          const applyOutcome = (next: FileActionOutcome) => {
            ok = next.ok;
            message = next.message;
            if (next.ok && next.info) {
              info = next.info;
            }
          };
          switch (action) {
            case "reveal":
              applyOutcome(await lumenApi.openFileLocation(path));
              closeAfter = ok;
              break;
            case "containingFolder":
              applyOutcome(await lumenApi.openContainingFolder(path));
              closeAfter = ok;
              break;
            case "terminal":
              applyOutcome(await lumenApi.openTerminal(path));
              closeAfter = ok;
              break;
            case "properties":
              applyOutcome(await lumenApi.showProperties(path));
              closeAfter = ok;
              break;
            case "openWith":
              applyOutcome(await lumenApi.openWith(path));
              closeAfter = ok;
              break;
            case "copyPath":
              applyOutcome(await lumenApi.copyPath(path));
              if (ok) {
                info = info ?? "Full path copied to clipboard.";
                await refreshClipboard();
              }
              break;
            case "copyFilename":
              applyOutcome(await lumenApi.copyFilename(path));
              if (ok) {
                info = info ?? "Filename copied to clipboard.";
                await refreshClipboard();
              }
              break;
            case "copy":
              applyOutcome(await lumenApi.copyFile(path, false));
              if (ok) {
                info = info ?? "Copied to clipboard.";
                setClipboardHasFiles(true);
              }
              break;
            case "cut":
              applyOutcome(await lumenApi.copyFile(path, true));
              if (ok) {
                info = info ?? "Cut to clipboard.";
                setClipboardHasFiles(true);
              }
              break;
            case "paste":
              applyOutcome(await lumenApi.pasteFiles(path));
              refresh = ok;
              await refreshClipboard();
              break;
            case "duplicate":
              applyOutcome(await lumenApi.duplicateFile(path));
              refresh = ok;
              break;
            case "shortcut":
              applyOutcome(await lumenApi.createShortcut(path));
              refresh = ok;
              break;
            case "compress":
              applyOutcome(await lumenApi.compressToZip(path));
              refresh = ok;
              break;
            case "extract":
              applyOutcome(await lumenApi.extractZip(path));
              refresh = ok;
              break;
            default:
              return;
          }
        }

        if (!ok) {
          showToast("warning", message ?? "The action could not be completed.");
          return;
        }
        if (closeAfter) {
          requestClose();
          return;
        }
        if (info) {
          showToast("info", info);
        }
        if (refresh) {
          setRefreshKey((key) => key + 1);
        }
      } catch (error) {
        console.error("Lumen: action failed", error);
        showToast("warning", "The action could not be completed.");
      } finally {
        actionBusyRef.current = false;
        setActionBusy(false);
        setBusyLabel(null);
      }
    },
    [activateResult, closeQuickLook, refreshClipboard, requestClose, showToast, tauri],
  );

  const handleDialogConfirm = useCallback(
    async (value: string): Promise<string | null> => {
      if (!dialog) {
        return null;
      }
      const path = dialog.result.realPath ?? dialog.result.target;
      const focusInput = () => {
        window.requestAnimationFrame(() => {
          inputRef.current?.focus({ preventScroll: true });
        });
      };
      try {
        if (dialog.mode === "rename") {
          const outcome = await lumenApi.renameFile(path, value);
          if (!outcome.ok) {
            return outcome.message ?? "Could not rename this item.";
          }
          setDialog(null);
          setSelectedIndex(0);
          setRefreshKey((key) => key + 1);
          focusInput();
          const originalName = dialog.result.title;
          const renamedName = value.trim();
          const newPath = outcome.newPath;
          showToast("info", outcome.info ?? `Renamed to “${renamedName}”.`, {
            actionLabel: "Undo",
            onAction: () => {
              if (!newPath) {
                return;
              }
              void (async () => {
                try {
                  const undoOutcome = await lumenApi.renameFile(
                    newPath,
                    originalName,
                  );
                  setRefreshKey((key) => key + 1);
                  if (undoOutcome.ok) {
                    showToast("info", `Restored the name “${originalName}”.`);
                  } else {
                    showToast(
                      "warning",
                      undoOutcome.message ?? "Could not undo the rename.",
                    );
                  }
                } catch {
                  showToast("warning", "Could not undo the rename.");
                }
              })();
            },
          });
          return null;
        }
        const permanent = dialog.mode === "deletePermanent";
        const outcome = await lumenApi.deleteFile(path, permanent, true);
        if (!outcome.ok) {
          return outcome.message ?? "Could not delete this item.";
        }
        setDialog(null);
        setSelectedIndex(0);
        setRefreshKey((key) => key + 1);
        focusInput();
        showToast(
          "info",
          outcome.info ??
            (permanent
              ? `Deleted “${dialog.result.title}” permanently.`
              : `Moved “${dialog.result.title}” to the Recycle Bin.`),
        );
        return null;
      } catch (error) {
        console.error("Lumen: file action failed", error);
        return "The action could not be completed.";
      }
    },
    [dialog, showToast],
  );

  const runAction = useCallback(
    (action: ActionId, result: DisplayResult) => {
      void handleAction(action, result);
    },
    [handleAction],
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

  // Fetch application-specific action availability for the selected app.
  useEffect(() => {
    if (!tauri || !visible || selected?.kind !== "application" || selected.appId == null) {
      return;
    }
    const appId = selected.appId;
    let cancelled = false;
    lumenApi
      .appActions(appId)
      .then((info) => {
        if (!cancelled) {
          setAppActions({ appId, info });
        }
      })
      .catch((error) => {
        console.warn("Lumen: app_actions failed", error);
        if (!cancelled) {
          setAppActions(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [tauri, visible, selected?.kind, selected?.appId]);

  // The clipboard can change in File Explorer while Lumen is open.
  useEffect(() => {
    if (!tauri) {
      return;
    }
    const handleFocus = () => {
      void refreshClipboard();
    };
    window.addEventListener("focus", handleFocus);
    return () => window.removeEventListener("focus", handleFocus);
  }, [tauri, refreshClipboard]);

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

  useActionShortcuts({
    active:
      visible &&
      !settingsOpen &&
      !dialog &&
      !menu &&
      !actionBusy &&
      selected !== null,
    selected,
    inputRef,
    clipboardHasFiles,
    appCanCopyExecutablePath: Boolean(selectedAppActions?.canCopyExecutablePath),
    appCanShowProperties: Boolean(selectedAppActions?.canShowProperties),
    onAction: runAction,
  });

  useKeyboardNavigation({
    active: visible && !settingsOpen && !dialog && !menu,
    itemCount: response.flat.length,
    selectedIndex: activeIndex,
    inputRef,
    onSelectIndex: setSelectedIndex,
    onActivate: handleActivateSelected,
    onEscape: requestClose,
    quickLookOpen,
    canPreviewSelected:
      canPreviewResult(selected) && !settingsOpen && !dialog && !menu,
    onToggleQuickLook: handleToggleQuickLook,
    onCloseQuickLook: closeQuickLook,
  });

  useEffect(() => {
    if (!toast) {
      return;
    }
    const duration =
      toast.tone === "warning"
        ? TOAST_DURATION_WARNING
        : toast.actionLabel
          ? TOAST_DURATION_ACTION
          : TOAST_DURATION_INFO;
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
              onContextMenu={(event) => {
                const target = event.target as HTMLElement | null;
                if (!target?.closest(".action-dialog-input")) {
                  event.preventDefault();
                }
              }}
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
                  setMenu(null);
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
                          onContextMenu={openContextMenuAt}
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
                      onReveal={(target) => runAction("reveal", target)}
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
                    appActions={selectedAppActions}
                    clipboardHasFiles={clipboardHasFiles}
                    busy={actionBusy}
                    busyLabel={busyLabel}
                    onAction={runAction}
                    onMore={handleMoreActions}
                  />
                )}

              {menu && (
                <ContextMenu
                  result={menu.result}
                  actions={menuActions}
                  x={menu.x}
                  y={menu.y}
                  shellRef={shellRef}
                  onAction={runAction}
                  onClose={closeMenu}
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
                    <span className="min-w-0 flex-1 truncate" title={toast.text}>
                      {toast.text}
                    </span>
                    {toast.actionLabel && toast.onAction && (
                      <button
                        type="button"
                        tabIndex={-1}
                        className="toast-action"
                        onMouseDown={(event) => event.preventDefault()}
                        onClick={() => {
                          const action = toast.onAction;
                          setToast(null);
                          action?.();
                        }}
                      >
                        {toast.actionLabel}
                      </button>
                    )}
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
