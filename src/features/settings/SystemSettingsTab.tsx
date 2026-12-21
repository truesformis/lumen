import { useCallback, useEffect, useState } from "react";

import { useI18n, type StringKey } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import {
  isTauriRuntime,
  listenToUpdateAvailable,
  listenToUpdateProgress,
} from "../../services/windowService";
import type {
  ExtensionInfo,
  LocalizedText,
  SettingsOverview,
  ToastMessage,
  UpdateProgress,
  UpdateStatus,
} from "../../types";

interface SystemSettingsTabProps {
  overview: SettingsOverview;
  checkUpdatesSignal: number;
  onOverviewUpdated: (overview: SettingsOverview) => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

function resolveLocalized(text: LocalizedText, locale: string): string {
  if (locale === "it" && text.it) return text.it;
  if (locale === "de" && text.de) return text.de;
  return text.en;
}

/** Version, updates, logs, reset, exit and extension management. */
export function SystemSettingsTab({
  overview,
  checkUpdatesSignal,
  onOverviewUpdated,
  onToast,
}: SystemSettingsTabProps) {
  const { t, locale } = useI18n();
  const [version, setVersion] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateStatus | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [extensions, setExtensions] = useState<ExtensionInfo[] | null>(null);
  const [extBusy, setExtBusy] = useState<string | null>(null);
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
    void lumenApi
      .extensionsList()
      .then((list) => {
        if (!cancelled) setExtensions(list);
      })
      .catch((error) => console.error("Lumen: extensions_list failed", error));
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

  const reloadExtensions = async (successMessage?: string) => {
    if (extBusy) {
      return;
    }
    setExtBusy("reload");
    try {
      setExtensions(await lumenApi.extensionsReload());
      if (successMessage) {
        onToast("info", successMessage);
      }
    } catch (error) {
      console.error("Lumen: extensions_reload failed", error);
      onToast("warning", typeof error === "string" ? error : t("system.extensionsToggleError"));
    } finally {
      setExtBusy(null);
    }
  };

  const handleToggleExtension = async (id: string, enabled: boolean) => {
    if (extBusy) {
      return;
    }
    setExtBusy(id);
    try {
      setExtensions(await lumenApi.extensionsSetEnabled(id, enabled));
    } catch (error) {
      console.error("Lumen: extensions_set_enabled failed", error);
      onToast(
        "warning",
        typeof error === "string" ? error : t("system.extensionsToggleError"),
      );
    } finally {
      setExtBusy(null);
    }
  };

  const handleOpenExtensionsFolder = async () => {
    try {
      await lumenApi.extensionsOpenFolder();
    } catch (error) {
      console.error("Lumen: extensions_open_folder failed", error);
      onToast(
        "warning",
        typeof error === "string" ? error : t("system.extensionsFolderError"),
      );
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

      <section className="settings-section settings-section--last">
        <div className="settings-section-title">
          {t("system.extensions")}
          <span className="settings-section-actions">
            <button
              type="button"
              className="settings-link"
              onClick={() => void handleOpenExtensionsFolder()}
            >
              {t("system.extensionsFolder")}
            </button>
            <button
              type="button"
              className="settings-link"
              disabled={extBusy !== null}
              onClick={() => void reloadExtensions(t("system.extensionsReloaded"))}
            >
              {t("system.extensionsReload")}
            </button>
          </span>
        </div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("system.extensionsNote")}
        </div>
        {extensions === null && <span className="lumen-spinner" aria-hidden="true" />}
        {extensions !== null && extensions.length === 0 && (
          <div className="settings-empty">{t("system.extensionsNone")}</div>
        )}
        {extensions?.map((extension) => (
          <div key={extension.id} className="extension-card">
            <div className="extension-head">
              <div className="min-w-0 flex-1">
                <div className="settings-rowlabel">
                  {extension.name}
                  <span className="settings-badge">v{extension.version}</span>
                  {extension.bundled && (
                    <span className="settings-badge">Built-in</span>
                  )}
                </div>
                <div className="settings-rowhint">{extension.description}</div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={extension.enabled}
                aria-label={extension.name}
                className={`settings-switch ${extension.enabled ? "is-on" : ""}`}
                disabled={!extension.valid || extBusy !== null}
                onClick={() =>
                  void handleToggleExtension(extension.id, !extension.enabled)
                }
              >
                <span className="settings-switch-thumb" />
              </button>
            </div>
            {!extension.valid && (
              <div className="settings-inline-error">
                {t("system.extensionsInvalid")}
                {extension.error ? `: ${extension.error}` : ""}
              </div>
            )}
            {extension.permissions.length > 0 && (
              <div className="extension-meta">
                <span className="settings-rowhint">
                  {t("system.extensionsPermissions")}:
                </span>
                {extension.permissions.map((permission) => (
                  <span key={permission} className="settings-chip extension-chip">
                    {permission}
                  </span>
                ))}
              </div>
            )}
            {extension.commands.length > 0 && (
              <div className="extension-meta">
                <span className="settings-rowhint">
                  {t("system.extensionsCommands")}:
                </span>
                {extension.commands.map((command) => (
                  <span key={command.id} className="extension-command">
                    <code>{command.trigger}</code>{" "}
                    {resolveLocalized(command.title, locale)}
                  </span>
                ))}
              </div>
            )}
            {extension.providers.map((provider) => (
              <div key={provider.id} className="settings-rowhint">
                {provider.trigger
                  ? `${provider.trigger} — ${provider.description}`
                  : provider.description}
              </div>
            ))}
          </div>
        ))}
      </section>
    </>
  );
}
