import { useCallback, useEffect, useState } from "react";

import { useI18n, type StringKey } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import {
  isTauriRuntime,
  listenToUpdateAvailable,
  listenToUpdateProgress,
  openResult,
} from "../../services/windowService";
import type {
  SettingsOverview,
  ToastMessage,
  UpdateProgress,
  UpdateStatus,
} from "../../types";

const PRIVACY_URL =
  "https://github.com/truesformis/lumen/blob/main/PRIVACY.md";

interface SystemSettingsTabProps {
  overview: SettingsOverview;
  checkUpdatesSignal: number;
  onOverviewUpdated: (overview: SettingsOverview) => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

/** Version, updates, logs, reset and exit. */
export function SystemSettingsTab({
  overview,
  checkUpdatesSignal,
  onOverviewUpdated,
  onToast,
}: SystemSettingsTabProps) {
  const { t } = useI18n();
  const [version, setVersion] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [resetArmed, setResetArmed] = useState(false);
  const [resetting, setResetting] = useState(false);

  const refreshUpdate = useCallback(async () => {
    try {
      setUpdate(await lumenApi.updateStatus());
    } catch (error) {
      console.error("Lumen: update_status failed", error);
    }
  }, []);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    let cancelled = false;
    void lumenApi
      .appVersion()
      .then((value) => {
        if (!cancelled) setVersion(value);
      })
      .catch(() => undefined);
    void refreshUpdate();
    return () => {
      cancelled = true;
    };
  }, [refreshUpdate]);

  // Live progress and background discovery keep the tab current.
  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }
    let disposed = false;
    let offProgress: (() => void) | null = null;
    let offAvailable: (() => void) | null = null;
    void (async () => {
      offProgress = await listenToUpdateProgress((next) => {
        setProgress(next);
        if (next.phase === "error") {
          setInstalling(false);
        }
      });
      offAvailable = await listenToUpdateAvailable(() => {
        void refreshUpdate();
      });
      if (disposed) {
        offProgress?.();
        offAvailable?.();
      }
    })();
    return () => {
      disposed = true;
      offProgress?.();
      offAvailable?.();
    };
  }, [refreshUpdate]);

  const handleCheck = useCallback(async () => {
    if (checking || installing) {
      return;
    }
    setChecking(true);
    try {
      const next = await lumenApi.updateCheck();
      setUpdate(next);
    } catch (error) {
      console.error("Lumen: update_check failed", error);
      onToast("warning", typeof error === "string" ? error : t("system.updateState.error"));
      await refreshUpdate();
    } finally {
      setChecking(false);
    }
  }, [checking, installing, onToast, refreshUpdate, t]);

  // Tray menu "Check for updates" opens this tab with a new signal value.
  useEffect(() => {
    if (checkUpdatesSignal > 0) {
      void handleCheck();
    }
  }, [checkUpdatesSignal, handleCheck]);

  const handleInstall = async () => {
    if (installing || checking) {
      return;
    }
    setInstalling(true);
    setProgress(null);
    try {
      const next = await lumenApi.updateDownloadAndInstall();
      setUpdate(next);
      if (next.state === "error" || next.state === "signature_error") {
        onToast("warning", next.error ?? t("system.updateFailed"));
        setInstalling(false);
      }
    } catch (error) {
      console.error("Lumen: update_download_and_install failed", error);
      onToast(
        "warning",
        t("system.updateError", {
          error: typeof error === "string" ? error : t("system.updateFailed"),
        }),
      );
      setInstalling(false);
      await refreshUpdate();
    }
  };

  const handlePostpone = async () => {
    const availableVersion = update?.available?.version;
    if (!availableVersion) {
      return;
    }
    try {
      const next = await lumenApi.updatePostpone(availableVersion);
      setUpdate(next);
      onToast("info", t("system.postponed", { version: availableVersion }));
    } catch (error) {
      console.error("Lumen: update_postpone failed", error);
      onToast("warning", typeof error === "string" ? error : t("system.updateFailed"));
    }
  };

  const handleOpenLogs = async () => {
    try {
      await lumenApi.appOpenLogs();
    } catch (error) {
      console.error("Lumen: app_open_logs failed", error);
      onToast("warning", typeof error === "string" ? error : t("system.logsError"));
    }
  };

  const handleReset = async () => {
    if (resetting) {
      return;
    }
    if (!resetArmed) {
      setResetArmed(true);
      return;
    }
    setResetting(true);
    try {
      const next = await lumenApi.appSettingsReset();
      setResetArmed(false);
      onOverviewUpdated(next);
      onToast("info", t("system.resetDone"));
    } catch (error) {
      console.error("Lumen: app_settings_reset failed", error);
      onToast("warning", typeof error === "string" ? error : t("system.resetFailed"));
    } finally {
      setResetting(false);
    }
  };

  const installedVersion = version ?? update?.currentVersion ?? "0.1.0";
  const state = update?.state ?? "idle";
  const available = update?.available ?? null;
  const inProgress = installing || state === "downloading" || state === "installing";
  const percent =
    progress?.percent != null ? Math.round(progress.percent) : null;
  const showPostpone =
    available &&
    !inProgress &&
    update?.postponedVersion !== available.version &&
    (state === "available" || state === "error" || state === "signature_error");

  let stateText: string;
  if (inProgress) {
    stateText =
      progress?.phase === "installing" ||
      progress?.phase === "verifying" ||
      state === "installing"
        ? t("system.progressInstalling")
        : percent != null
          ? `${t("system.updateState.downloading")} ${t("system.progress", {
              percent,
            })}`
          : t("system.updateState.downloading");
  } else {
    stateText = t(`system.updateState.${state}` as StringKey);
    if (state === "available" && available) {
      stateText = t("system.updateState.available", {
        version: available.version,
      });
    } else if ((state === "error" || state === "signature_error") && update?.error) {
      stateText = `${stateText} ${update.error}`;
    }
  }

  return (
    <>
      <section className="settings-section">
        <div className="settings-section-title">{t("system.version")}</div>
        <div className="settings-status-row">
          <div className="settings-rowlabel">
            {t("system.currentVersion", { version: installedVersion })}
          </div>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("system.updates")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-status-main" role="status">
              {stateText}
            </div>
            {available && (
              <div className="settings-status-sub">
                {t("system.availableVersion", { version: available.version })}
                {available.date ? ` · ${available.date}` : ""}
              </div>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              className="settings-button"
              disabled={checking || installing}
              onClick={() => void handleCheck()}
            >
              {checking ? t("system.checking") : t("system.checkUpdates")}
            </button>
          </div>
        </div>
        {inProgress && (
          <div className="update-progress" role="progressbar" aria-valuenow={percent ?? undefined}>
            <span
              className="update-progress-bar"
              style={{ width: `${percent ?? 35}%` }}
            />
          </div>
        )}
        {available?.notes && (
          <div className="update-notes">
            <div className="settings-rowlabel">{t("system.notes")}</div>
            <div className="settings-rowhint update-notes-text">{available.notes}</div>
          </div>
        )}
        {available && (
          <div className="update-actions">
            {!inProgress && (
              <button
                type="button"
                className="settings-button is-active"
                disabled={checking}
                onClick={() => void handleInstall()}
              >
                {t("system.downloadInstall")}
              </button>
            )}
            {showPostpone && (
              <button
                type="button"
                className="settings-button"
                onClick={() => void handlePostpone()}
              >
                {t("system.postpone")}
              </button>
            )}
          </div>
        )}
        <div className="settings-rowhint settings-rowhint--block">
          {overview.general.language === "it"
            ? "Gli aggiornamenti usano il programma di aggiornamento ufficiale di Tauri con verifica della firma."
            : overview.general.language === "de"
              ? "Updates nutzen den offiziellen Tauri-Updater mit Signaturprüfung."
              : "Updates use the official Tauri updater with signature verification."}
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("system.privacy")}</div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("system.privacyLocal")}
        </div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("system.privacyOnline")}
        </div>
        <button
          type="button"
          className="settings-link"
          onClick={() => {
            void openResult("PRIVACY.md", PRIVACY_URL).catch((error) =>
              console.error("Lumen: open privacy policy failed", error),
            );
          }}
        >
          {t("system.privacyOpen")}
        </button>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">Maintenance</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("system.openLogs")}</div>
            <div className="settings-rowhint">{t("system.openLogsNote")}</div>
          </div>
          <button
            type="button"
            className="settings-button"
            onClick={() => void handleOpenLogs()}
          >
            {t("system.openLogs")}
          </button>
        </div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("system.reset")}</div>
            <div className="settings-rowhint">{t("system.resetNote")}</div>
          </div>
          <button
            type="button"
            className={`settings-button${resetArmed ? " is-active" : ""}`}
            disabled={resetting}
            onClick={() => void handleReset()}
          >
            {resetArmed ? t("system.resetConfirm") : t("system.reset")}
          </button>
        </div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("system.exit")}</div>
            <div className="settings-rowhint">{t("system.exitNote")}</div>
          </div>
          <button
            type="button"
            className="settings-button"
            onClick={() => void lumenApi.appExit()}
          >
            {t("system.exit")}
          </button>
        </div>
      </section>

    </>
  );
}
