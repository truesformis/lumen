import { useCallback, useEffect, useState } from "react";

import { useI18n } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import { openResult } from "../../services/windowService";
import type { ToastMessage, WebSettings } from "../../types";

interface TabProps {
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

/** Web search settings: enable, provider, language and Brave API key. */
export function WebSettingsTab({ onToast }: TabProps) {
  const { t } = useI18n();
  const [web, setWeb] = useState<WebSettings | null>(null);
  const [busy, setBusy] = useState(false);
  const [keyInput, setKeyInput] = useState("");

  useEffect(() => {
    let cancelled = false;
    lumenApi
      .webGetSettings()
      .then((next) => {
        if (!cancelled) {
          setWeb(next);
        }
      })
      .catch((error) => console.error("Lumen: web_get_settings failed", error));
    return () => {
      cancelled = true;
    };
  }, []);

  const apply = useCallback(
    async (
      patch: Partial<Pick<WebSettings, "enabled" | "provider" | "language">>,
      successMessage?: string,
    ) => {
      if (!web || busy) {
        return;
      }
      setBusy(true);
      try {
        const next = await lumenApi.webUpdateSettings(
          patch.enabled ?? web.enabled,
          patch.provider ?? web.provider,
          patch.language ?? web.language,
        );
        setWeb(next);
        if (successMessage) {
          onToast("info", successMessage);
        }
      } catch (error) {
        console.error("Lumen: web_update_settings failed", error);
        onToast(
          "warning",
          typeof error === "string" ? error : t("web.settingsError"),
        );
      } finally {
        setBusy(false);
      }
    },
    [busy, onToast, t, web],
  );

  const handleSaveKey = async () => {
    const key = keyInput.trim();
    if (!key || busy) {
      return;
    }
    setBusy(true);
    try {
      const next = await lumenApi.webSetApiKey(key);
      setWeb(next);
      setKeyInput("");
      onToast("info", t("web.keySaved"));
    } catch (error) {
      console.error("Lumen: web_set_api_key failed", error);
      onToast(
        "warning",
        typeof error === "string" ? error : t("web.keyError"),
      );
    } finally {
      setBusy(false);
    }
  };

  const handleClearCache = async () => {
    if (busy) {
      return;
    }
    setBusy(true);
    try {
      setWeb(await lumenApi.webClearCache());
      onToast("info", t("web.cacheCleared"));
    } catch (error) {
      console.error("Lumen: web_clear_cache failed", error);
      onToast(
        "warning",
        typeof error === "string" ? error : t("web.cacheError"),
      );
    } finally {
      setBusy(false);
    }
  };

  const handleRemoveKey = async () => {
    if (busy) {
      return;
    }
    setBusy(true);
    try {
      setWeb(await lumenApi.webClearApiKey());
      onToast("info", t("web.keyRemoved"));
    } catch (error) {
      console.error("Lumen: web_clear_api_key failed", error);
      onToast("warning", t("web.keyError"));
    } finally {
      setBusy(false);
    }
  };

  if (!web) {
    return (
      <div className="settings-section settings-section--last">
        <span className="lumen-spinner" aria-hidden="true" />
      </div>
    );
  }

  const provider =
    web.providers.find((item) => item.id === web.provider) ?? web.providers[0];

  return (
    <>
      <section className="settings-section">
        <div className="settings-section-title">{t("settings.tab.web")}</div>
        <div className="settings-toggle-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">{t("web.enabled")}</div>
            <div className="settings-rowhint">{t("web.note")}</div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={web.enabled}
            aria-label={t("web.enabled")}
            className={`settings-switch ${web.enabled ? "is-on" : ""}`}
            disabled={busy}
            onClick={() => void apply({ enabled: !web.enabled })}
          >
            <span className="settings-switch-thumb" />
          </button>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("web.provider")}</div>
        <div className="settings-status-row">
          <div className="min-w-0">
            <div className="settings-rowlabel">
              {provider?.label}
              {provider && (
                <span className="settings-badge">
                  {provider.free ? t("web.free") : t("web.keyRequired")}
                </span>
              )}
            </div>
          </div>
          <select
            className="settings-select"
            value={web.provider}
            aria-label={t("web.provider")}
            disabled={busy}
            onChange={(event) =>
              void apply({ provider: event.target.value }, t("web.settingsSaved"))
            }
          >
            {web.providers.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        </div>
        {provider && (
          <div className="settings-provider-card">
            <div className="settings-provider-text">{provider.description}</div>
            <div className="settings-section-title settings-provider-pricing">
              {t("web.pricing")}
            </div>
            <div className="settings-provider-text">{provider.pricing}</div>
            <button
              type="button"
              className="settings-link settings-provider-link"
              onClick={() => {
                void openResult(provider.label, provider.setupUrl).catch(
                  (error) => console.error("Lumen: open provider failed", error),
                );
              }}
            >
              {t("web.openSetup")} · {provider.setupUrl}
            </button>
          </div>
        )}
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("web.language")}</div>
        <div className="settings-status-row">
          <div className="settings-rowhint min-w-0">
            {t("web.language")}
          </div>
          <select
            className="settings-select"
            value={web.language}
            aria-label={t("web.language")}
            disabled={busy}
            onChange={(event) =>
              void apply({ language: event.target.value }, t("web.settingsSaved"))
            }
          >
            <option value="auto">{t("web.language.auto")}</option>
            <option value="en">{t("web.language.en")}</option>
            <option value="it">{t("web.language.it")}</option>
            <option value="de">{t("web.language.de")}</option>
          </select>
        </div>
      </section>

      <section className="settings-section">
        <div className="settings-section-title">{t("web.cache")}</div>
        <div className="settings-status-row">
          <div className="settings-rowhint min-w-0">
            {t("web.cacheNote", { count: web.cachedQueries })}
          </div>
          <button
            type="button"
            className="settings-button"
            disabled={busy || web.cachedQueries === 0}
            onClick={() => void handleClearCache()}
          >
            {t("web.clearCache")}
          </button>
        </div>
      </section>

      {provider?.requiresKey && (
        <section className="settings-section settings-section--last">
          <div className="settings-section-title">{t("web.apiKey")}</div>
          {web.hasApiKey ? (
            <div className="settings-status-row">
              <div className="settings-rowlabel">{t("web.apiKeySaved")}</div>
              <button
                type="button"
                className="settings-link settings-link--danger"
                disabled={busy}
                onClick={() => void handleRemoveKey()}
              >
                {t("web.removeKey")}
              </button>
            </div>
          ) : (
            <div className="settings-key-row">
              <input
                className="settings-input"
                type="password"
                value={keyInput}
                placeholder={t("web.apiKeyPlaceholder")}
                aria-label={t("web.apiKey")}
                spellCheck={false}
                autoComplete="off"
                onChange={(event) => setKeyInput(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    void handleSaveKey();
                  }
                }}
              />
              <button
                type="button"
                className="settings-button"
                disabled={busy || !keyInput.trim()}
                onClick={() => void handleSaveKey()}
              >
                {t("web.saveKey")}
              </button>
            </div>
          )}
          <div className="settings-rowhint settings-rowhint--block">
            {web.hasApiKey ? t("web.keyStorage") : t("web.note")}
          </div>
        </section>
      )}
      {!provider?.requiresKey && (
        <section className="settings-section settings-section--last">
          <div className="settings-rowhint settings-rowhint--block">
            {t("web.note")}
          </div>
        </section>
      )}
    </>
  );
}
