import { useCallback, useState } from "react";

import { LOCALES, useI18n } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import type {
  GeneralPatch,
  SettingsOverview,
  ThemePreference,
  ToastMessage,
} from "../../types";
import { ShortcutRecorder } from "./ShortcutRecorder";

interface GeneralSettingsTabProps {
  overview: SettingsOverview;
  onUpdated: (overview: SettingsOverview) => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

/** General preferences: startup, shortcuts, appearance, language, closing. */
export function GeneralSettingsTab({
  overview,
  onUpdated,
  onToast,
}: GeneralSettingsTabProps) {
  const { t } = useI18n();
  const general = overview.general;
  const [busy, setBusy] = useState(false);
  const [shortcutError, setShortcutError] = useState<string | null>(null);

  const patch = useCallback(
    async (change: GeneralPatch, successMessage?: string) => {
      if (busy) {
        return;
      }
      setBusy(true);
      try {
        const next = await lumenApi.appSettingsUpdateGeneral(change);
        setShortcutError(null);
        onUpdated(next);
        if (successMessage) {
          onToast("info", successMessage);
        }
      } catch (error) {
        console.error("Lumen: app_settings_update_general failed", error);
        const message =
          typeof error === "string" ? error : t("general.saveError");
        const isShortcutChange =
          "shortcut" in change ||
          "clipboardShortcut" in change ||
          "toggleShortcut" in change;
        if (isShortcutChange) {
          setShortcutError(message);
        }
        onToast("warning", message);
      } finally {
        setBusy(false);
      }
    },
    [busy, onToast, onUpdated, t],
  );

  const handleShortcut = useCallback(
    (field: "shortcut" | "clipboardShortcut" | "toggleShortcut", value: string) => {
      setShortcutError(null);
      void patch({ [field]: value }, t("general.shortcutSaved"));
    },
    [patch, t],
  );

  const shortcutRows: Array<{
    field: "shortcut" | "clipboardShortcut" | "toggleShortcut";
    label: string;
    value: string;
    optional: boolean;
  }> = [
    {
      field: "shortcut",
      label: t("general.mainShortcut"),
      value: general.shortcut,
      optional: false,
    },
    {
      field: "clipboardShortcut",
      label: t("general.clipboardShortcut"),
      value: general.clipboardShortcut,
      optional: true,
    },
    {
      field: "toggleShortcut",
      label: t("general.toggleShortcut"),
      value: general.toggleShortcut,
      optional: true,
    },
  ];

  return (
    <>
      <section className="settings-section">
        <div className="settings-section-title">{t("general.section.launch")}</div>
        <div className="settings-toggle-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("general.startup")}</div>
            <div className="settings-rowhint">{t("general.startupNote")}</div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={general.startWithWindows}
            aria-label={t("general.startup")}
            className={`settings-switch ${general.startWithWindows ? "is-on" : ""}`}
            disabled={busy}
            onClick={() =>
              void patch({ startWithWindows: !general.startWithWindows })
            }
          >
            <span className="settings-switch-thumb" />
          </button>
        </div>
        <div className="settings-toggle-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("general.startMinimized")}</div>
            <div className="settings-rowhint">
              {t("general.startMinimizedNote")}
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={general.startMinimized}
            aria-label={t("general.startMinimized")}
            className={`settings-switch ${general.startMinimized ? "is-on" : ""}`}
            disabled={busy}
            onClick={() =>
              void patch({ startMinimized: !general.startMinimized })
            }
          >
            <span className="settings-switch-thumb" />
          </button>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("general.hotkeys")}</div>
        {shortcutRows.map((row) => (
          <div key={row.field} className="shortcut-row">
            <div className="settings-rowlabel">{row.label}</div>
            <ShortcutRecorder
              value={row.value}
              label={row.label}
              optional={row.optional}
              disabled={busy}
              onCommit={(value) => handleShortcut(row.field, value)}
            />
          </div>
        ))}
        {shortcutError && (
          <div className="settings-inline-error" role="alert">
            {shortcutError}
          </div>
        )}
        <div className="settings-rowhint settings-rowhint--block">
          {t("general.shortcutHint")}
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("general.appearance")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("general.theme")}</div>
            <div className="settings-rowhint">{t("general.themeNote")}</div>
          </div>
          <select
            className="settings-select"
            value={general.theme}
            aria-label={t("general.theme")}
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
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">
              {t("settings.language.title")}
            </div>
            <div className="settings-rowhint">
              {t("settings.language.note")}
            </div>
          </div>
          <select
            className="settings-select"
            value={general.language}
            aria-label={t("settings.language.title")}
            disabled={busy}
            onChange={(event) =>
              void patch({
                language: event.target.value as "en" | "it" | "de",
              })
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

      <section className="settings-section settings-section--last">
        <div className="settings-section-title">{t("general.behaviour")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("general.closeBehavior")}</div>
            <div className="settings-rowhint">{t("general.closeNote")}</div>
          </div>
          <select
            className="settings-select"
            value={general.closeBehavior}
            aria-label={t("general.closeBehavior")}
            disabled={busy}
            onChange={(event) =>
              void patch({
                closeBehavior: event.target.value as "hide" | "quit",
              })
            }
          >
            <option value="hide">{t("general.closeHide")}</option>
            <option value="quit">{t("general.closeQuit")}</option>
          </select>
        </div>
        <div className="settings-toggle-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("general.resetQuery")}</div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={general.resetQueryOnOpen}
            aria-label={t("general.resetQuery")}
            className={`settings-switch ${general.resetQueryOnOpen ? "is-on" : ""}`}
            disabled={busy}
            onClick={() =>
              void patch({ resetQueryOnOpen: !general.resetQueryOnOpen })
            }
          >
            <span className="settings-switch-thumb" />
          </button>
        </div>
      </section>
    </>
  );
}
