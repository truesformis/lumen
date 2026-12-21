import { useCallback, useEffect, useState } from "react";

import { useI18n, type StringKey } from "../../i18n";
import { appSettingsGet } from "../../services/lumenService";
import type {
  IndexStatus,
  SettingsOverview,
  ToastMessage,
} from "../../types";
import { ClipboardSettingsTab } from "./ClipboardSettingsTab";
import { CurrencySettingsTab } from "./CurrencySettingsTab";
import { ExtensionsSettingsTab } from "./ExtensionsSettingsTab";
import { GeneralSettingsTab } from "./GeneralSettingsTab";
import { SearchSettingsTab } from "./SearchSettingsTab";
import { SystemSettingsTab } from "./SystemSettingsTab";
import { WebSettingsTab } from "./WebSettingsTab";

export type SettingsTab =
  | "general"
  | "search"
  | "clipboard"
  | "web"
  | "extensions"
  | "currency"
  | "system";

interface SettingsPanelProps {
  status: IndexStatus;
  tab: SettingsTab;
  onTabChange: (tab: SettingsTab) => void;
  onClose: () => void;
  onToast: (tone: ToastMessage["tone"], text: string) => void;
  onDataChanged: () => void;
  onOverviewUpdated: (overview: SettingsOverview) => void;
  checkUpdatesSignal: number;
}

const TABS: { id: SettingsTab; label: StringKey }[] = [
  { id: "general", label: "settings.tab.general" },
  { id: "search", label: "settings.tab.search" },
  { id: "clipboard", label: "settings.tab.clipboard" },
  { id: "web", label: "settings.tab.web" },
  { id: "extensions", label: "settings.tab.extensions" },
  { id: "currency", label: "settings.tab.currency" },
  { id: "system", label: "settings.tab.system" },
];

/** Tabbed settings panel inside the existing Lumen panel. */
export function SettingsPanel({
  status,
  tab,
  onTabChange,
  onClose,
  onToast,
  onDataChanged,
  onOverviewUpdated,
  checkUpdatesSignal,
}: SettingsPanelProps) {
  const { t } = useI18n();
  const [overview, setOverview] = useState<SettingsOverview | null>(null);

  useEffect(() => {
    let cancelled = false;
    appSettingsGet()
      .then((next) => {
        if (!cancelled) {
          setOverview(next);
          onOverviewUpdated(next);
        }
      })
      .catch((error) => {
        console.error("Lumen: app_settings_get failed", error);
        if (!cancelled) {
          onToast("warning", t("general.saveError"));
        }
      });
    return () => {
      cancelled = true;
    };
    // Loaded once per panel open; children refresh through their own commands.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleOverviewUpdated = useCallback(
    (next: SettingsOverview) => {
      setOverview(next);
      onOverviewUpdated(next);
    },
    [onOverviewUpdated],
  );

  const needsOverview =
    tab === "general" || tab === "search" || tab === "system";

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
        {needsOverview && !overview && (
          <div className="settings-section settings-section--last">
            <span className="lumen-spinner" aria-hidden="true" />
          </div>
        )}
        {tab === "general" && overview && (
          <GeneralSettingsTab
            overview={overview}
            onUpdated={handleOverviewUpdated}
            onToast={onToast}
          />
        )}
        {tab === "search" && overview && (
          <SearchSettingsTab
            status={status}
            overview={overview}
            onOverviewUpdated={handleOverviewUpdated}
            onToast={onToast}
            onDataChanged={onDataChanged}
          />
        )}
        {tab === "clipboard" && <ClipboardSettingsTab onToast={onToast} />}
        {tab === "web" && <WebSettingsTab onToast={onToast} />}
        {tab === "extensions" && <ExtensionsSettingsTab onToast={onToast} />}
        {tab === "currency" && <CurrencySettingsTab onToast={onToast} />}
        {tab === "system" && overview && (
          <SystemSettingsTab
            overview={overview}
            checkUpdatesSignal={checkUpdatesSignal}
            onOverviewUpdated={handleOverviewUpdated}
            onToast={onToast}
          />
        )}
      </div>
    </div>
  );
}
