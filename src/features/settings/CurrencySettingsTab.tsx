import { useCallback, useEffect, useRef, useState } from "react";

import { RefreshIcon } from "../../components/icons";
import { useI18n, type StringKey } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import {
  listenToCurrencyUpdated,
  openResult,
} from "../../services/windowService";
import type { CurrencyStatus, ToastMessage } from "../../types";

interface TabProps {
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

function statusKey(status: string): StringKey {
  switch (status) {
    case "current":
      return "currency.status.current";
    case "cached":
      return "currency.status.cached";
    case "failed":
      return "currency.status.failed";
    default:
      return "currency.status.unavailable";
  }
}

function formatDateTime(seconds: number | null, locale: string): string | null {
  if (!seconds) {
    return null;
  }
  try {
    return new Intl.DateTimeFormat(locale, {
      dateStyle: "medium",
      timeStyle: "short",
    }).format(new Date(seconds * 1000));
  } catch {
    return new Date(seconds * 1000).toLocaleString();
  }
}

/** Currency settings: provider, last update, refresh behaviour, manual refresh. */
export function CurrencySettingsTab({ onToast }: TabProps) {
  const { t, locale } = useI18n();
  const [status, setStatus] = useState<CurrencyStatus | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const refreshingRef = useRef(false);
  const timeoutRef = useRef<number | null>(null);

  const load = useCallback(async () => {
    try {
      setStatus(await lumenApi.currencyStatus());
    } catch (error) {
      console.error("Lumen: currency_status failed", error);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  // Reload when the background refresh finishes (success or failure).
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void listenToCurrencyUpdated(() => {
      void lumenApi
        .currencyStatus()
        .then((next) => {
          if (disposed) {
            return;
          }
          setStatus(next);
          if (refreshingRef.current) {
            refreshingRef.current = false;
            setRefreshing(false);
            if (timeoutRef.current !== null) {
              window.clearTimeout(timeoutRef.current);
              timeoutRef.current = null;
            }
            if (next.lastError) {
              onToast("warning", `${t("cur.refreshError")} ${next.lastError}`);
            } else {
              onToast("info", t("cur.refreshed"));
            }
          }
        })
        .catch((error) => console.error("Lumen: currency_status failed", error));
    }).then((off) => {
      if (disposed) {
        off();
      } else {
        unlisten = off;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
      if (timeoutRef.current !== null) {
        window.clearTimeout(timeoutRef.current);
        timeoutRef.current = null;
      }
    };
  }, [onToast, t]);

  const handleRefresh = async () => {
    if (refreshing) {
      return;
    }
    refreshingRef.current = true;
    setRefreshing(true);
    try {
      const next = await lumenApi.currencyRefresh();
      setStatus(next);
      if (refreshingRef.current) {
        if (timeoutRef.current !== null) {
          window.clearTimeout(timeoutRef.current);
        }
        timeoutRef.current = window.setTimeout(() => {
          refreshingRef.current = false;
          setRefreshing(false);
          void load();
        }, 20000);
      }
    } catch (error) {
      console.error("Lumen: currency_refresh failed", error);
      refreshingRef.current = false;
      setRefreshing(false);
      onToast("warning", t("cur.refreshError"));
    }
  };

  const handleAuto = async () => {
    if (!status) {
      return;
    }
    try {
      setStatus(await lumenApi.currencySetAutoRefresh(!status.autoRefresh));
    } catch (error) {
      console.error("Lumen: currency_set_auto_refresh failed", error);
      onToast("warning", t("cur.refreshError"));
    }
  };

  if (!status) {
    return (
      <div className="settings-section settings-section--last">
        <span className="lumen-spinner" aria-hidden="true" />
      </div>
    );
  }

  const lastUpdate =
    formatDateTime(status.lastSuccessAt, locale) ?? t("cur.never");

  return (
    <>
      <section className="settings-section">
        <div className="settings-section-title">{t("cur.status")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className={`smart-status smart-status--${status.status}`}>
                {t(statusKey(status.status))}
              </span>
              {status.ratesCount > 0 && (
                <span className="settings-status-sub">
                  {t("cur.ratesCount", { count: status.ratesCount })}
                </span>
              )}
            </div>
            <div className="settings-status-sub">
              {t("cur.lastUpdate")}: {lastUpdate}
              {status.rateDate ? ` · ${t("cur.rateDate")}: ${status.rateDate}` : ""}
            </div>
          </div>
          <button
            type="button"
            className="settings-button settings-button--icon"
            disabled={refreshing}
            onClick={() => void handleRefresh()}
          >
            <RefreshIcon
              className={`h-[13px] w-[13px] ${refreshing ? "animate-spin" : ""}`}
            />
            {refreshing ? t("cur.refreshing") : t("cur.refresh")}
          </button>
        </div>
        {status.lastError && (
          <div className="settings-error-line">
            {t("cur.lastError", { error: status.lastError })}
          </div>
        )}
        {status.ratesCount === 0 && !refreshing && (
          <div className="settings-rowhint settings-rowhint--block">
            {t("cur.noRates")}
          </div>
        )}
        <div className="settings-rowhint settings-rowhint--block">
          {t("cur.usageNote")}
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("cur.provider")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{status.providerName}</div>
            <div className="settings-rowhint truncate">{status.providerUrl}</div>
          </div>
          <button
            type="button"
            className="settings-link"
            onClick={() => {
              void openResult(status.providerName, status.providerUrl).catch(
                (error) => console.error("Lumen: open provider failed", error),
              );
            }}
          >
            {t("web.openSetup")}
          </button>
        </div>
      </section>

      <section className="settings-section settings-section--last">
        <div className="settings-section-title">{t("cur.auto")}</div>
        <div className="settings-toggle-row">
          <div className="settings-rowhint min-w-0">{t("cur.autoNote")}</div>
          <button
            type="button"
            role="switch"
            aria-checked={status.autoRefresh}
            aria-label={t("cur.auto")}
            className={`settings-switch ${status.autoRefresh ? "is-on" : ""}`}
            onClick={() => void handleAuto()}
          >
            <span className="settings-switch-thumb" />
          </button>
        </div>
      </section>
    </>
  );
}
