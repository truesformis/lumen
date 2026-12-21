import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";

import { useI18n } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import type { ClipboardSettings, ToastMessage } from "../../types";

interface TabProps {
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

const RETENTION_OPTIONS = [1, 7, 30, 90, 365];

/** Clipboard settings: monitoring, retention, excluded apps and clear. */
export function ClipboardSettingsTab({ onToast }: TabProps) {
  const { t } = useI18n();
  const [settings, setSettings] = useState<ClipboardSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [excludedInput, setExcludedInput] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const confirmTimer = useRef<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    lumenApi
      .clipboardGetSettings()
      .then((next) => {
        if (!cancelled) {
          setSettings(next);
        }
      })
      .catch((error) => console.error("Lumen: clipboard_get_settings failed", error));
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(
    () => () => {
      if (confirmTimer.current !== null) {
        window.clearTimeout(confirmTimer.current);
      }
    },
    [],
  );

  const save = useCallback(
    async (next: ClipboardSettings) => {
      if (busy) {
        return;
      }
      setBusy(true);
      try {
        setSettings(await lumenApi.clipboardUpdateSettings(next));
      } catch (error) {
        console.error("Lumen: clipboard_update_settings failed", error);
        onToast(
          "warning",
          typeof error === "string" ? error : t("cs.saveFailed"),
        );
      } finally {
        setBusy(false);
      }
    },
    [busy, onToast, t],
  );

  const handleAddExcluded = (event: FormEvent) => {
    event.preventDefault();
    const value = excludedInput.trim();
    if (!settings || !value) {
      return;
    }
    setExcludedInput("");
    void save({
      ...settings,
      excludedApps: [...settings.excludedApps, value],
    });
  };

  const handleClear = async () => {
    if (busy) {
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
    setBusy(true);
    try {
      await lumenApi.clipboardHistoryClear();
      onToast("info", t("cs.cleared"));
    } catch (error) {
      console.error("Lumen: clipboard_history_clear failed", error);
      onToast("warning", t("clipboard.clearFailed"));
    } finally {
      setBusy(false);
    }
  };

  if (!settings) {
    return (
      <div className="settings-section settings-section--last">
        <span className="lumen-spinner" aria-hidden="true" />
      </div>
    );
  }

  const retentionOptions = RETENTION_OPTIONS.includes(settings.retentionDays)
    ? RETENTION_OPTIONS
    : [...RETENTION_OPTIONS, settings.retentionDays].sort((a, b) => a - b);

  return (
    <>
      <section className="settings-section">
        <div className="settings-section-title">{t("settings.tab.clipboard")}</div>
        <div className="settings-toggle-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("cs.enabled")}</div>
            <div className="settings-rowhint">{t("cs.enabledNote")}</div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={settings.enabled}
            aria-label={t("cs.enabled")}
            className={`settings-switch ${settings.enabled ? "is-on" : ""}`}
            disabled={busy}
            onClick={() =>
              void save({ ...settings, enabled: !settings.enabled })
            }
          >
            <span className="settings-switch-thumb" />
          </button>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("cs.retention")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowhint">{t("cs.retentionNote")}</div>
          </div>
          <select
            className="settings-select"
            value={settings.retentionDays}
            aria-label={t("cs.retention")}
            disabled={busy}
            onChange={(event) =>
              void save({
                ...settings,
                retentionDays: Number(event.target.value),
              })
            }
          >
            {retentionOptions.map((days) => (
              <option key={days} value={days}>
                {t("cs.retentionDays", { days })}
              </option>
            ))}
          </select>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("cs.excluded")}</div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("cs.excludedNote")}
        </div>
        <div className="settings-chips">
          {settings.excludedApps.length === 0 && (
            <span className="settings-empty">{t("cs.noExcluded")}</span>
          )}
          {settings.excludedApps.map((app) => (
            <span key={app} className="settings-chip">
              {app}
              <button
                type="button"
                disabled={busy}
                aria-label={t("cs.remove", { name: app })}
                title={t("cs.remove", { name: app })}
                onClick={() =>
                  void save({
                    ...settings,
                    excludedApps: settings.excludedApps.filter(
                      (item) => item !== app,
                    ),
                  })
                }
              >
                ×
              </button>
            </span>
          ))}
        </div>
        <form className="settings-add-form" onSubmit={handleAddExcluded}>
          <input
            className="settings-input"
            value={excludedInput}
            placeholder={t("cs.addExcludedPlaceholder")}
            aria-label={t("cs.addExcludedAria")}
            spellCheck={false}
            autoComplete="off"
            onChange={(event) => setExcludedInput(event.target.value)}
          />
          <button
            type="submit"
            disabled={busy || !excludedInput.trim()}
            className="settings-button"
          >
            {t("cs.add")}
          </button>
        </form>
      </section>

      <section className="settings-section settings-section--last">
        <div className="settings-section-title">
          {t("clipboard.title")}
          <button
            type="button"
            disabled={busy}
            className={`settings-link ${confirmClear ? "settings-link--danger" : "settings-link--danger"}`}
            onClick={() => void handleClear()}
          >
            {confirmClear ? t("cs.confirmClear") : t("cs.clear")}
          </button>
        </div>
        <div className="settings-rowhint settings-rowhint--block">
          {t("cs.privacy")}
        </div>
      </section>
    </>
  );
}
