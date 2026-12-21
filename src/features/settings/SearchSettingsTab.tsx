import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";

import { useI18n } from "../../i18n";
import {
  addExclusion,
  addRoot,
  appSettingsUpdateSearch,
  cancelIndexing,
  clearUsageHistory,
  duplicatesScan,
  getSettings,
  openFileLocation,
  pickFolder,
  rebuildIndex,
  reindexNow,
  removeExclusion,
  removeRoot,
} from "../../services/lumenService";
import type {
  DuplicateScanResult,
  IndexStatus,
  SearchPatch,
  SettingsOverview,
  SettingsSnapshot,
  ToastMessage,
} from "../../types";
import { formatIndexedCount, indexingSummary } from "../actions/useActions";
import { formatBytes, formatDate } from "../quicklook/format";

interface SearchSettingsTabProps {
  status: IndexStatus;
  overview: SettingsOverview;
  onOverviewUpdated: (overview: SettingsOverview) => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
  onDataChanged: () => void;
}

const LIMIT_OPTIONS = [5, 8, 10, 15, 20, 30, 40];

/** Search settings: index management, limits, exclusions and ranking. */
export function SearchSettingsTab({
  status,
  overview,
  onOverviewUpdated,
  onToast,
  onDataChanged,
}: SearchSettingsTabProps) {
  const { t } = useI18n();
  const search = overview.search;
  const [snapshot, setSnapshot] = useState<SettingsSnapshot | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [exclusionInput, setExclusionInput] = useState("");
  const [typeInput, setTypeInput] = useState("");
  const [duplicateInput, setDuplicateInput] = useState("");
  const [duplicateResult, setDuplicateResult] = useState<DuplicateScanResult | null>(null);
  const [duplicateBusy, setDuplicateBusy] = useState(false);
  const [duplicateShowAll, setDuplicateShowAll] = useState(false);
  const searchBusy = useRef(false);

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

  const patchSearch = useCallback(
    async (change: SearchPatch) => {
      if (searchBusy.current) {
        return;
      }
      searchBusy.current = true;
      try {
        const next = await appSettingsUpdateSearch(change);
        onOverviewUpdated(next);
        onDataChanged();
        onToast("info", t("search.saved"));
      } catch (error) {
        console.error("Lumen: app_settings_update_search failed", error);
        onToast(
          "warning",
          typeof error === "string" ? error : t("general.saveError"),
        );
      } finally {
        searchBusy.current = false;
      }
    },
    [onDataChanged, onOverviewUpdated, onToast, t],
  );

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

  const handleAddType = (event: FormEvent) => {
    event.preventDefault();
    const raw = typeInput.trim().toLowerCase().replace(/^\*\.?/, "").replace(/^\./, "");
    if (!raw || searchBusy.current) {
      return;
    }
    setTypeInput("");
    void patchSearch({ excludedTypes: [...search.excludedTypes, raw] });
  };

  const handleRemoveType = (value: string) => {
    void patchSearch({
      excludedTypes: search.excludedTypes.filter((item) => item !== value),
    });
  };

  const handleAddDuplicateExclude = (event: FormEvent) => {
    event.preventDefault();
    const path = duplicateInput.trim();
    if (!path || searchBusy.current) {
      return;
    }
    setDuplicateInput("");
    void patchSearch({
      duplicateExcludes: [...search.duplicateExcludes, path],
    });
  };

  const handleRemoveDuplicateExclude = (value: string) => {
    void patchSearch({
      duplicateExcludes: search.duplicateExcludes.filter((item) => item !== value),
    });
  };

  const handleDuplicateScan = () => {
    if (duplicateBusy) {
      return;
    }
    setDuplicateBusy(true);
    void duplicatesScan()
      .then((result) => {
        setDuplicateResult(result);
        setDuplicateShowAll(false);
        if (result.groups.length === 0) {
          onToast("info", t("search.duplicatesEmpty"));
        } else {
          const fileCount = result.groups.reduce((total, group) => total + group.files.length, 0);
          const reclaimable = result.groups.reduce((total, group) => total + group.wastedBytes, 0);
          onToast(
            "info",
            t("search.duplicatesFound", {
              groups: result.groups.length,
              files: fileCount,
              size: formatBytes(reclaimable),
            }),
          );
        }
      })
      .catch((error) => {
        console.error("Lumen: duplicates_scan failed", error);
        onToast("warning", typeof error === "string" ? error : t("search.duplicatesScanFailed"));
      })
      .finally(() => setDuplicateBusy(false));
  };

  const handleOpenDuplicateLocation = (path: string) => {
    void openFileLocation(path)
      .then((outcome) => {
        if (!outcome.ok) {
          onToast("warning", outcome.message ?? t("search.duplicatesScanFailed"));
        }
      })
      .catch((error) => {
        console.error("Lumen: open_file_location failed", error);
        onToast("warning", typeof error === "string" ? error : t("search.duplicatesScanFailed"));
      });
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
  const limits = LIMIT_OPTIONS.includes(search.resultLimit)
    ? LIMIT_OPTIONS
    : [...LIMIT_OPTIONS, search.resultLimit].sort((a, b) => a - b);

  return (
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

        <div className="settings-rowlabel settings-subheading">
          {t("search.excludedTypes")}
        </div>
        <div className="settings-chips">
          {search.excludedTypes.length === 0 && (
            <div className="settings-empty">{t("search.noExcludedTypes")}</div>
          )}
          {search.excludedTypes.map((type) => (
            <span key={type} className="settings-chip">
              *.{type}
              <button
                type="button"
                tabIndex={-1}
                aria-label={`Remove type ${type}`}
                title="Remove file type"
                onClick={() => handleRemoveType(type)}
              >
                ×
              </button>
            </span>
          ))}
        </div>
        <form className="settings-add-form" onSubmit={handleAddType}>
          <input
            className="settings-input"
            value={typeInput}
            placeholder={t("search.excludedTypesPlaceholder")}
            aria-label={t("search.excludedTypes")}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) => setTypeInput(event.target.value)}
          />
          <button
            type="submit"
            tabIndex={-1}
            disabled={!typeInput.trim()}
            className="settings-button"
          >
            Add
          </button>
        </form>
        <div className="settings-rowhint settings-rowhint--block">
          {t("search.excludedTypesNote")}
        </div>
      </section>

      {/* Result limits and ranking -------------------------------- */}
      <section className="settings-section">
        <div className="settings-section-title">{t("search.ranking")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("search.resultLimit")}</div>
            <div className="settings-rowhint">{t("search.resultLimitNote")}</div>
          </div>
          <select
            className="settings-select"
            value={search.resultLimit}
            aria-label={t("search.resultLimit")}
            onChange={(event) =>
              void patchSearch({ resultLimit: Number(event.target.value) })
            }
          >
            {limits.map((value) => (
              <option key={value} value={value}>
                {value}
              </option>
            ))}
          </select>
        </div>
        {(
          [
            ["rankingUsage", search.rankingUsage],
            ["rankingRecency", search.rankingRecency],
            ["rankingFuzzy", search.rankingFuzzy],
          ] as const
        ).map(([field, value]) => (
          <div key={field} className="settings-toggle-row">
            <div className="settings-rowlabel">{t(`search.${field}`)}</div>
            <button
              type="button"
              role="switch"
              aria-checked={value}
              aria-label={t(`search.${field}`)}
              className={`settings-switch ${value ? "is-on" : ""}`}
              onClick={() => void patchSearch({ [field]: !value })}
            >
              <span className="settings-switch-thumb" />
            </button>
          </div>
        ))}
        <div className="settings-rowhint settings-rowhint--block">
          {t("search.rankingNote")}
        </div>
      </section>

      {/* Duplicate finder ------------------------------------------ */}
      <section className="settings-section">
        <div className="settings-section-title">
          {t("search.duplicates")}
          <button
            type="button"
            tabIndex={-1}
            disabled={duplicateBusy}
            className="settings-link"
            onClick={handleDuplicateScan}
          >
            {duplicateBusy ? t("search.duplicatesScanning") : t("search.duplicatesScan")}
          </button>
        </div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("search.duplicatesNote")}
        </div>
        <div className="settings-rowlabel settings-subheading">
          {t("search.duplicatesExclude")}
        </div>
        <div className="settings-chips">
          {search.duplicateExcludes.length === 0 && (
            <div className="settings-empty">—</div>
          )}
          {search.duplicateExcludes.map((path) => (
            <span key={path} className="settings-chip" title={path}>
              {path}
              <button
                type="button"
                tabIndex={-1}
                aria-label={`Remove duplicate exclusion ${path}`}
                title="Remove"
                onClick={() => handleRemoveDuplicateExclude(path)}
              >
                ×
              </button>
            </span>
          ))}
        </div>
        <form className="settings-add-form" onSubmit={handleAddDuplicateExclude}>
          <input
            className="settings-input"
            value={duplicateInput}
            placeholder={t("search.duplicatesExcludePlaceholder")}
            aria-label={t("search.duplicatesExclude")}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) => setDuplicateInput(event.target.value)}
          />
          <button
            type="submit"
            tabIndex={-1}
            disabled={!duplicateInput.trim()}
            className="settings-button"
          >
            Add
          </button>
        </form>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("search.duplicatesMaxSize")}</div>
            <div className="settings-rowhint">{t("search.duplicatesMaxSizeNote")}</div>
          </div>
          <select
            className="settings-select"
            value={search.duplicateMaxFileMb}
            aria-label={t("search.duplicatesMaxSize")}
            disabled={searchBusy.current}
            onChange={(event) =>
              void patchSearch({ duplicateMaxFileMb: Number(event.target.value) })
            }
          >
            {[64, 128, 256, 512, 1024].map((value) => (
              <option key={value} value={value}>
                {value} MB
              </option>
            ))}
          </select>
        </div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("search.duplicatesCacheNote")}
        </div>
        {duplicateResult && (
          <div className="dup-results">
            <div className="settings-rowhint settings-rowhint--block">
              {duplicateResult.groups.length === 0
                ? t("search.duplicatesEmpty")
                : `${t("search.duplicatesResult", {
                    count: duplicateResult.groups.reduce((total, group) => total + group.files.length, 0),
                    size: formatBytes(
                      duplicateResult.groups.reduce((total, group) => total + group.wastedBytes, 0),
                    ),
                  })} · ${duplicateResult.hashedFiles + duplicateResult.cacheHits} / ${duplicateResult.scannedFiles}`
              }
              {duplicateResult.truncated && (
                <div className="dup-warning">{t("search.duplicatesTruncated")}</div>
              )}
              {duplicateResult.skippedInaccessible > 0 && (
                <div className="dup-warning">
                  {duplicateResult.skippedInaccessible} skipped
                </div>
              )}
            </div>
            {duplicateResult.groups.length > 25 && (
              <button
                type="button"
                tabIndex={-1}
                className="settings-link"
                onClick={() => setDuplicateShowAll((value) => !value)}
              >
                {duplicateShowAll
                  ? t("search.duplicatesShowFirst", { shown: 25, total: duplicateResult.groups.length })
                  : t("search.duplicatesShowAll", { count: duplicateResult.groups.length })}
              </button>
            )}
            {(duplicateShowAll ? duplicateResult.groups : duplicateResult.groups.slice(0, 25)).map((group) => (
              <div key={group.hash} className="dup-group">
                <div className="dup-group-head">
                  <span className="settings-row-title">
                    {group.files[0]?.name ?? group.hash.slice(0, 12)}
                  </span>
                  <span className="settings-count">
                    {t("search.duplicatesWasted", { size: formatBytes(group.wastedBytes) })}
                  </span>
                </div>
                {group.files.map((file) => (
                  <div key={file.path} className="dup-file" title={file.path}>
                    <div className="dup-file-main">
                      <div className="settings-row-title truncate">{file.name}</div>
                      <div className="settings-row-sub truncate">{file.path}</div>
                    </div>
                    <div className="dup-file-meta">
                      <span>{formatBytes(file.size)}</span>
                      <span>{formatDate(file.modified)}</span>
                    </div>
                    <button
                      type="button"
                      tabIndex={-1}
                      className="settings-button"
                      onClick={() => handleOpenDuplicateLocation(file.path)}
                    >
                      {t("search.duplicatesOpenLocation")}
                    </button>
                  </div>
                ))}
              </div>
            ))}
          </div>
        )}
      </section>

      {/* History --------------------------------------------------- */}
      <section className="settings-section settings-section--last">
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
    </>
  );
}
