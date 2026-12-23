import { useCallback, useState } from "react";

import {
  AlertIcon,
  ArrowRightIcon,
  CheckIcon,
  InfoIcon,
  SparkleIcon,
} from "../../components/icons";
import { LOCALES, useI18n, type Locale } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import type {
  GeneralPatch,
  IndexStatus,
  SettingsOverview,
  ThemePreference,
  ToastMessage,
} from "../../types";
import { formatIndexedCount } from "../actions/useActions";
import { ShortcutRecorder } from "../settings/ShortcutRecorder";

interface WelcomePanelProps {
  indexStatus: IndexStatus;
  overview: SettingsOverview;
  onUpdated: (overview: SettingsOverview) => void;
  onFinish: () => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

/**
 * First-run welcome screen inside the existing panel. It shows the main
 * shortcut, background indexing progress, language, theme and Windows startup,
 * then stores `welcomeCompleted` so it appears only once.
 */
export function WelcomePanel({
  indexStatus,
  overview,
  onUpdated,
  onFinish,
  onToast,
}: WelcomePanelProps) {
  const { t } = useI18n();
  const { general, hotkey } = overview;
  const [busy, setBusy] = useState(false);
  const [shortcutError, setShortcutError] = useState<string | null>(null);

  const patch = useCallback(
    async (change: GeneralPatch) => {
      if (busy) {
        return;
      }
      setBusy(true);
      try {
        const next = await lumenApi.appSettingsUpdateGeneral(change);
        setShortcutError(null);
        onUpdated(next);
      } catch (error) {
        console.error("Lumen: welcome settings update failed", error);
        const message =
          typeof error === "string" ? error : t("general.saveError");
        if ("shortcut" in change) {
          setShortcutError(message);
        } else {
          onToast("warning", message);
        }
      } finally {
        setBusy(false);
      }
    },
    [busy, onToast, onUpdated, t],
  );

  const handleShortcut = useCallback(
    (accelerator: string) => {
      setShortcutError(null);
      void patch({ shortcut: accelerator });
    },
    [patch],
  );

  const handleFinish = useCallback(async () => {
    if (busy) {
      return;
    }
    setBusy(true);
    try {
      const next = await lumenApi.appSettingsUpdateGeneral({
        welcomeCompleted: true,
      });
      onUpdated(next);
      onFinish();
    } catch (error) {
      console.error("Lumen: welcome completion failed", error);
      onToast(
        "warning",
        typeof error === "string" ? error : t("general.saveError"),
      );
    } finally {
      setBusy(false);
    }
  }, [busy, onFinish, onToast, onUpdated, t]);

  const indexing = indexStatus.indexing;
  const indexError = indexStatus.error;
  const hasRoots = indexStatus.rootsTotal > 0;
  const stats = t("welcome.indexingStats", {
    files: formatIndexedCount(indexStatus.filesIndexed),
    ready: indexStatus.rootsReady,
    total: indexStatus.rootsTotal,
    apps: indexStatus.appsIndexed,
  });
  const percent =
    indexing && hasRoots
      ? Math.max(
          0,
          Math.min(
            100,
            Math.round(
              (indexStatus.rootsReady / indexStatus.rootsTotal) * 100,
            ),
          ),
        )
      : null;

  let indexTitle: string;
  let indexDetail: string;
  if (indexing) {
    indexTitle = t("welcome.indexingTitle");
    indexDetail = hasRoots ? stats : t("welcome.indexingWait");
  } else if (indexError) {
    indexTitle = t("welcome.indexingProblemTitle");
    indexDetail = hasRoots ? stats : t("welcome.indexingEmptyHint");
  } else if (!hasRoots) {
    indexTitle = t("welcome.indexingEmptyTitle");
    indexDetail = t("welcome.indexingEmptyHint");
  } else {
    indexTitle = t("welcome.indexingReadyTitle");
    indexDetail = t("welcome.indexingReadyStats", {
      files: formatIndexedCount(indexStatus.filesIndexed),
      apps: indexStatus.appsIndexed,
    });
  }

  const shortcutConflict =
    !hotkey.registered && hotkey.shortcut === general.shortcut
      ? t("welcome.shortcutConflict", { shortcut: general.shortcut })
      : null;
  const shortcutMessage = shortcutError ?? shortcutConflict;

  return (
    <div
      className="welcome-panel"
      role="region"
      aria-label={t("welcome.title")}
    >
      <header className="welcome-hero">
        <div className="welcome-mark" aria-hidden="true">
          <SparkleIcon className="h-[21px] w-[21px]" />
        </div>
        <div className="min-w-0">
          <div className="welcome-eyebrow">{t("welcome.eyebrow")}</div>
          <h1 className="welcome-title">{t("welcome.title")}</h1>
          <p className="welcome-subtitle">{t("welcome.subtitle")}</p>
        </div>
      </header>

      <div className="welcome-body">
        <section className="welcome-card welcome-card--shortcut">
          <div className="welcome-card-copy">
            <div className="welcome-card-title">
              {t("welcome.shortcutTitle")}
            </div>
            <div className="welcome-card-hint">
              {t("welcome.shortcutHint")}
            </div>
          </div>
          <div className="welcome-shortcut-control">
            <ShortcutRecorder
              value={general.shortcut}
              label={t("general.mainShortcut")}
              disabled={busy}
              onCommit={handleShortcut}
            />
          </div>
        </section>
        {shortcutMessage && (
          <div
            className="settings-inline-error welcome-inline-error"
            role="alert"
          >
            {shortcutMessage}
          </div>
        )}

        <section className="welcome-card welcome-card--prefs">
          <div className="welcome-pref-row">
            <div className="welcome-pref-copy">
              <div className="welcome-card-title">{t("welcome.language")}</div>
              <div className="welcome-card-hint">
                {t("welcome.languageHint")}
              </div>
            </div>
            <select
              className="settings-select"
              value={general.language}
              aria-label={t("welcome.language")}
              disabled={busy}
              onChange={(event) =>
                void patch({ language: event.target.value as Locale })
              }
            >
              {LOCALES.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.label}
                </option>
              ))}
            </select>
          </div>
          <div className="welcome-pref-row">
            <div className="welcome-pref-copy">
              <div className="welcome-card-title">{t("welcome.theme")}</div>
              <div className="welcome-card-hint">{t("welcome.themeHint")}</div>
            </div>
            <select
              className="settings-select"
              value={general.theme}
              aria-label={t("welcome.theme")}
              disabled={busy}
              onChange={(event) =>
                void patch({ theme: event.target.value as ThemePreference })
              }
            >
              <option value="system">{t("theme.system")}</option>
              <option value="light">{t("theme.light")}</option>
              <option value="dark">{t("theme.dark")}</option>
            </select>
          </div>
          <div className="welcome-pref-row">
            <div className="welcome-pref-copy">
              <div className="welcome-card-title">{t("welcome.startup")}</div>
              <div className="welcome-card-hint">
                {t("welcome.startupHint")}
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={general.startWithWindows}
              aria-label={t("welcome.startup")}
              className={`settings-switch ${
                general.startWithWindows ? "is-on" : ""
              }`}
              disabled={busy}
              onClick={() =>
                void patch({ startWithWindows: !general.startWithWindows })
              }
            >
              <span className="settings-switch-thumb" />
            </button>
          </div>
        </section>

        <section
          className="welcome-card welcome-card--index"
          aria-live="polite"
        >
          <div className="welcome-index-head">
            <span
              className={`welcome-index-icon${
                indexError && !indexing ? " is-error" : ""
              }`}
              aria-hidden="true"
            >
              {indexing ? (
                <span className="lumen-spinner" />
              ) : indexError ? (
                <AlertIcon className="h-[15px] w-[15px]" />
              ) : hasRoots ? (
                <CheckIcon className="h-[15px] w-[15px]" />
              ) : (
                <SparkleIcon className="h-[14px] w-[14px]" />
              )}
            </span>
            <div className="min-w-0 flex-1">
              <div className="welcome-card-title">{indexTitle}</div>
              <div className="welcome-card-hint">{indexDetail}</div>
            </div>
            {percent !== null && (
              <span className="welcome-index-percent">{percent}%</span>
            )}
          </div>
          {percent !== null && (
            <div
              className="welcome-index-track"
              role="progressbar"
              aria-label={t("welcome.indexingTitle")}
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={percent}
            >
              <span
                className="welcome-index-bar"
                style={{ width: `${percent}%` }}
              />
            </div>
          )}
          {indexError && !indexing && (
            <div
              className="settings-inline-error welcome-inline-error welcome-inline-error--card"
              role="status"
            >
              {t("welcome.indexingError", { error: indexError })}
            </div>
          )}
        </section>
      </div>

      <footer className="welcome-footer">
        <span className="welcome-local-note">
          <InfoIcon className="h-[14px] w-[14px] shrink-0" />
          <span>{t("welcome.localNote")}</span>
        </span>
        <button
          type="button"
          className="welcome-start"
          disabled={busy}
          autoFocus
          onClick={() => void handleFinish()}
        >
          <span>{t("welcome.start")}</span>
          <ArrowRightIcon className="h-[15px] w-[15px]" />
        </button>
      </footer>
    </div>
  );
}
