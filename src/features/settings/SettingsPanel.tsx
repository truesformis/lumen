import { useCallback, useEffect, useState, type FormEvent } from "react";

import { LOCALES, useI18n, type StringKey } from "../../i18n";
import {
  addExclusion,
  addRoot,
  cancelIndexing,
  clearUsageHistory,
  getSettings,
  pickFolder,
  rebuildIndex,
  reindexNow,
  removeExclusion,
  removeRoot,
} from "../../services/lumenService";
import type { IndexStatus, SettingsSnapshot, ToastMessage } from "../../types";
import { formatIndexedCount, indexingSummary } from "../actions/useActions";
import { ClipboardSettingsTab } from "./ClipboardSettingsTab";
import { CurrencySettingsTab } from "./CurrencySettingsTab";
import { WebSettingsTab } from "./WebSettingsTab";

export type SettingsTab = "search" | "clipboard" | "currency" | "web";

interface SettingsPanelProps {
  status: IndexStatus;
  tab: SettingsTab;
  onTabChange: (tab: SettingsTab) => void;
  onClose: () => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
  onDataChanged: () => void;
}

const TABS: { id: SettingsTab; label: StringKey }[] = [
  { id: "search", label: "settings.tab.search" },
  { id: "clipboard", label: "settings.tab.clipboard" },
  { id: "currency", label: "settings.tab.currency" },
  { id: "web", label: "settings.tab.web" },
];

/** Tabbed settings panel inside the existing Lumen panel. */
export function SettingsPanel({
  status,
  tab,
  onTabChange,
  onClose,
  onToast,
  onDataChanged,
}: SettingsPanelProps) {
  const { t, locale, setLocale } = useI18n();
  const [snapshot, setSnapshot] = useState<SettingsSnapshot | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [exclusionInput, setExclusionInput] = useState("");

  const load = useCallback(async () => {
    try {
      setSnapshot(await getSettings());
    } catch (error) {
      console.error("Lumen: get_settings failed", error);
      onToast("warning", "Could not load search settings.");
    }
  }, [onToast]);

  useEffect(() => {
    void load();
  }, [load]);

  // Refresh counts when a background scan finishes.
  useEffect(() => {
    if (!status.indexing) {
      void load();
    }
  }, [status.indexing, status.lastCompleted, load]);

  const apply = async (
    key: string,
    action: () => Promise<SettingsSnapshot>,
    successMessage?: string,
  ) => {
    if (busy) {
      return;
    }
    setBusy(key);
    try {
      const next = await action();
      setSnapshot(next);
      onDataChanged();
      if (successMessage) {
        onToast("info", successMessage);
      }
    } catch (error) {
      console.error("Lumen: settings action failed", error);
      const message =
        typeof error === "string" ? error : "The change could not be saved.";
      onToast("warning", message);
    } finally {
      setBusy(null);
    }
  };

  const handleAddFolder = async () => {
    if (busy) {
      return;
    }
    setBusy("add-folder");
    try {
      const folder = await pickFolder();
      if (!folder) {
        return;
      }
      const next = await addRoot(folder);
      setSnapshot(next);
      onDataChanged();
      onToast("info", "Folder added. Indexing in the background.");
    } catch (error) {
      const message =
        typeof error === "string" ? error : "Could not add that folder.";
      onToast("warning", message);
    } finally {
      setBusy(null);
    }
  };

  const handleAddExclusion = (event: FormEvent) => {
    event.preventDefault();
    const pattern = exclusionInput.trim();
    if (!pattern) {
      return;
    }
    void apply("add-exclusion", () => addExclusion(pattern)).then(() =>
      setExclusionInput(""),
    );
  };

  const handleRebuild = () => {
    if (busy) {
      return;
    }
    setBusy("rebuild");
    void rebuildIndex()
      .then(() => {
        onDataChanged();
        onToast("info", "Rebuilding the index in the background.");
        return load();
      })
      .catch((error) => {
        console.error("Lumen: rebuild_index failed", error);
        onToast("warning", "Could not rebuild the index.");
      })
      .finally(() => setBusy(null));
  };

  const handleClearHistory = () => {
    if (busy) {
      return;
    }
    setBusy("clear-history");
    void clearUsageHistory()
      .then(() => {
        onDataChanged();
        onToast("info", "Usage history cleared.");
      })
      .catch((error) => {
        console.error("Lumen: clear_usage_history failed", error);
        onToast("warning", "Could not clear usage history.");
      })
      .finally(() => setBusy(null));
  };

  const roots = snapshot?.roots ?? [];
  const exclusions = snapshot?.exclusions ?? [];

  return (
    <div
      className="settings-panel relative z-10 flex flex-col"
      role="dialog"
      aria-label={t("settings.title")}
    >
      <div className="settings-header flex h-9 items-center justify-between px-5">
        <span className="settings-title">{t("settings.title")}</span>
        <button
          type="button"
          tabIndex={-1}
          className="settings-done"
          onMouseDown={(event) => event.preventDefault()}
          onClick={onClose}
        >
          {t("settings.done")}
        </button>
      </div>

      <div
        className="settings-tabs"
        role="tablist"
        aria-label={t("settings.title")}
      >
        {TABS.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            tabIndex={-1}
            aria-selected={tab === item.id}
            className={`settings-tab ${tab === item.id ? "is-active" : ""}`}
            onMouseDown={(event) => event.preventDefault()}
            onClick={() => onTabChange(item.id)}
          >
            {t(item.label)}
          </button>
        ))}
      </div>

      <div className="settings-body flex-1 overflow-y-auto px-5 pb-3">
        {tab === "search" && (
          <>
            {/* Index overview -------------------------------------------- */}
            <section className="settings-section">
              <div className="settings-section-title">Index</div>
              <div className="settings-status-row">
                <div className="min-w-0">
                  <div className="settings-status-main">{indexingSummary(status)}</div>
                  <div className="settings-status-sub">
                    {formatIndexedCount(status.filesIndexed)} indexed items ·{" "}
                    {status.appsIndexed} applications
                  </div>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  {status.indexing ? (
                    <button
                      type="button"
                      tabIndex={-1}
                      className="settings-button"
                      onClick={() => void cancelIndexing()}
                    >
                      Cancel
                    </button>
                  ) : (
                    <button
                      type="button"
                      tabIndex={-1}
                      disabled={busy !== null}
                      className="settings-button"
                      onClick={() => {
                        onDataChanged();
                        void reindexNow();
                        onToast("info", "Checking indexed folders for changes.");
                      }}
                    >
                      Reindex now
                    </button>
                  )}
                  <button
                    type="button"
                    tabIndex={-1}
                    disabled={busy !== null}
                    className="settings-button"
                    onClick={handleRebuild}
                  >
                    Rebuild
                  </button>
                </div>
              </div>
            </section>

            {/* Indexed folders ------------------------------------------- */}
            <section className="settings-section">
              <div className="settings-section-title">
                Indexed folders
                <button
                  type="button"
                  tabIndex={-1}
                  disabled={busy !== null}
                  className="settings-link"
                  onClick={() => void handleAddFolder()}
                >
                  + Add folder
                </button>
              </div>
              <div className="settings-list">
                {roots.length === 0 && (
                  <div className="settings-empty">No folders are indexed yet.</div>
                )}
                {roots.map((root) => (
                  <div key={root.id} className="settings-row" title={root.path}>
                    <div className="min-w-0 flex-1">
                      <div className="settings-row-title truncate">
                        {root.label}
                        {root.isDefault && <span className="settings-tag">Default</span>}
                      </div>
                      <div className="settings-row-sub truncate">{root.path}</div>
                    </div>
                    <span className="settings-count shrink-0">
                      {formatIndexedCount(root.indexedCount)}
                    </span>
                    <button
                      type="button"
                      tabIndex={-1}
                      disabled={busy !== null}
                      className="settings-remove"
                      aria-label={`Remove ${root.label} from the index`}
                      title="Remove folder"
                      onClick={() =>
                        void apply("remove-root-" + root.id, () => removeRoot(root.id))
                      }
                    >
                      ×
                    </button>
                  </div>
                ))}
              </div>
            </section>

            {/* Exclusions ------------------------------------------------ */}
            <section className="settings-section">
              <div className="settings-section-title">Excluded folders</div>
              <div className="settings-chips">
                {exclusions.map((pattern) => (
                  <span key={pattern} className="settings-chip">
                    {pattern}
                    <button
                      type="button"
                      tabIndex={-1}
                      disabled={busy !== null}
                      aria-label={`Remove exclusion ${pattern}`}
                      title="Remove exclusion"
                      onClick={() =>
                        void apply("remove-exclusion-" + pattern, () =>
                          removeExclusion(pattern),
                        )
                      }
                    >
                      ×
                    </button>
                  </span>
                ))}
              </div>
              <form className="settings-add-form" onSubmit={handleAddExclusion}>
                <input
                  className="settings-input"
                  value={exclusionInput}
                  placeholder="Folder name to exclude (e.g. node_modules)"
                  aria-label="Folder name to exclude"
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(event) => setExclusionInput(event.target.value)}
                />
                <button
                  type="submit"
                  tabIndex={-1}
                  disabled={busy !== null || !exclusionInput.trim()}
                  className="settings-button"
                >
                  Add
                </button>
              </form>
            </section>

            {/* History --------------------------------------------------- */}
            <section className="settings-section">
              <div className="settings-section-title">
                Usage history
                <button
                  type="button"
                  tabIndex={-1}
                  disabled={busy !== null}
                  className="settings-link settings-link--danger"
                  onClick={handleClearHistory}
                >
                  Clear history
                </button>
              </div>
              <div className="settings-status-sub">
                Launch counts and last-used times stay on this PC and only improve
                result ranking.
              </div>
            </section>

            {/* Interface language ---------------------------------------- */}
            <section className="settings-section settings-section--last">
              <div className="settings-section-title">
                {t("settings.language.title")}
              </div>
              <div className="settings-status-row">
                <div className="settings-rowhint min-w-0">
                  {t("settings.language.note")}
                </div>
                <select
                  className="settings-select"
                  value={locale}
                  aria-label={t("settings.language.title")}
                  onChange={(event) =>
                    setLocale(event.target.value as "en" | "it" | "de")
                  }
                >
                  {LOCALES.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.label}
                    </option>
                  ))}
                </select>
              </div>
            </section>
          </>
        )}
        {tab === "clipboard" && <ClipboardSettingsTab onToast={onToast} />}
        {tab === "currency" && <CurrencySettingsTab onToast={onToast} />}
        {tab === "web" && <WebSettingsTab onToast={onToast} />}
      </div>
    </div>
  );
}
