import { useCallback, useEffect, useState } from "react";

import { useI18n } from "../../i18n";
import * as lumenApi from "../../services/lumenService";
import { isTauriRuntime } from "../../services/windowService";
import type {
  ExtensionConfigField,
  ExtensionConfigView,
  ExtensionInfo,
  ExtensionInstallOutcome,
  LocalizedText,
  ToastMessage,
} from "../../types";

interface ExtensionsSettingsTabProps {
  onToast: (tone: ToastMessage["tone"], text: string) => void;
}

interface PendingInstall {
  kind: "zip" | "folder";
  path: string;
  outcome: ExtensionInstallOutcome;
}

type DraftValue = string | boolean;

function resolveLocalized(text: LocalizedText, locale: string): string {
  if (locale === "it" && text.it) return text.it;
  if (locale === "de" && text.de) return text.de;
  return text.en;
}

function initialDraft(field: ExtensionConfigField): DraftValue {
  if (field.type === "boolean") return Boolean(field.value);
  if (field.type === "select") {
    if (typeof field.value === "string") return field.value;
    return field.options[0]?.value ?? "";
  }
  return typeof field.value === "string" ? field.value : "";
}

/** Dedicated extension manager: install, status, permissions, config. */
export function ExtensionsSettingsTab({ onToast }: ExtensionsSettingsTabProps) {
  const { t, locale } = useI18n();
  const [extensions, setExtensions] = useState<ExtensionInfo[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [pendingInstall, setPendingInstall] = useState<PendingInstall | null>(null);
  const [armedRemove, setArmedRemove] = useState<string | null>(null);
  const [configs, setConfigs] = useState<Record<string, ExtensionConfigView>>({});
  const [openConfig, setOpenConfig] = useState<string | null>(null);
  const [drafts, setDrafts] = useState<Record<string, Record<string, DraftValue>>>({});
  const [secretDrafts, setSecretDrafts] = useState<
    Record<string, Record<string, string>>
  >({});
  const [clearSecrets, setClearSecrets] = useState<
    Record<string, Record<string, boolean>>
  >({});

  const load = useCallback(async () => {
    try {
      setExtensions(await lumenApi.extensionsList());
    } catch (error) {
      console.error("Lumen: extensions_list failed", error);
      onToast(
        "warning",
        typeof error === "string" ? error : t("extensions.reloadError"),
      );
    }
  }, [onToast, t]);

  useEffect(() => {
    if (!isTauriRuntime()) {
      setExtensions([]);
      return;
    }
    void load();
  }, [load]);

  const handleReload = async () => {
    if (busy) return;
    setBusy("reload");
    try {
      setExtensions(await lumenApi.extensionsReload());
      onToast("info", t("extensions.reloaded"));
    } catch (error) {
      onToast("warning", typeof error === "string" ? error : t("extensions.reloadError"));
    } finally {
      setBusy(null);
    }
  };

  const handleOpenFolder = async () => {
    try {
      await lumenApi.extensionsOpenFolder();
    } catch (error) {
      onToast("warning", typeof error === "string" ? error : t("extensions.folderError"));
    }
  };

  const handleToggle = async (extension: ExtensionInfo) => {
    if (busy) return;
    setBusy(extension.id);
    try {
      setExtensions(await lumenApi.extensionsSetEnabled(extension.id, !extension.enabled));
    } catch (error) {
      onToast("warning", typeof error === "string" ? error : t("extensions.toggleError"));
    } finally {
      setBusy(null);
    }
  };

  const handleApprove = async (id: string) => {
    if (busy) return;
    setBusy(id);
    try {
      setExtensions(await lumenApi.extensionsApprovePermissions(id));
      onToast("info", t("extensions.approved"));
    } catch (error) {
      onToast("warning", typeof error === "string" ? error : t("extensions.toggleError"));
    } finally {
      setBusy(null);
    }
  };

  const handleRemove = async (id: string) => {
    if (busy) return;
    setBusy(id);
    try {
      setExtensions(await lumenApi.extensionsRemove(id, true));
      setArmedRemove(null);
      if (openConfig === id) setOpenConfig(null);
      onToast("info", t("extensions.removed"));
    } catch (error) {
      onToast("warning", typeof error === "string" ? error : t("extensions.removeError"));
    } finally {
      setBusy(null);
    }
  };

  const runInstall = async (
    kind: "zip" | "folder",
    path: string,
    confirmReplace: boolean,
    acceptPermissions: boolean,
  ) => {
    if (busy) return;
    setBusy("install");
    try {
      const outcome =
        kind === "zip"
          ? await lumenApi.extensionsInstallZip(path, confirmReplace, acceptPermissions)
          : await lumenApi.extensionsInstallFolder(path, confirmReplace, acceptPermissions);
      if (outcome.needsConfirmation) {
        setPendingInstall({ kind, path, outcome });
        return;
      }
      setPendingInstall(null);
      await load();
      if (outcome.installed) {
        onToast(
          "info",
          t("extensions.installed", { name: outcome.extension?.name ?? "" }),
        );
      }
    } catch (error) {
      setPendingInstall(null);
      onToast(
        "warning",
        t("extensions.installError", { error: String(error) }),
      );
    } finally {
      setBusy(null);
    }
  };

  const handleInstallZip = async () => {
    if (busy) return;
    try {
      const path = await lumenApi.extensionsPickZip();
      if (path) await runInstall("zip", path, false, false);
    } catch (error) {
      onToast("warning", t("extensions.installError", { error: String(error) }));
    }
  };

  const handleInstallFolder = async () => {
    if (busy) return;
    try {
      const path = await lumenApi.pickFolder();
      if (path) await runInstall("folder", path, false, false);
    } catch (error) {
      onToast("warning", t("extensions.installError", { error: String(error) }));
    }
  };

  const toggleConfig = async (id: string) => {
    if (openConfig === id) {
      setOpenConfig(null);
      return;
    }
    setOpenConfig(id);
    if (configs[id]) return;
    setBusy(id);
    try {
      const view = await lumenApi.extensionsGetConfig(id);
      setConfigs((current) => ({ ...current, [id]: view }));
      setDrafts((current) => ({
        ...current,
        [id]: Object.fromEntries(view.fields.map((field) => [field.key, initialDraft(field)])),
      }));
      setSecretDrafts((current) => ({ ...current, [id]: {} }));
      setClearSecrets((current) => ({ ...current, [id]: {} }));
    } catch (error) {
      setOpenConfig(null);
      onToast("warning", typeof error === "string" ? error : t("extensions.configError"));
    } finally {
      setBusy(null);
    }
  };

  const saveConfig = async (id: string) => {
    const view = configs[id];
    const draft = drafts[id] ?? {};
    const secrets = secretDrafts[id] ?? {};
    const cleared = clearSecrets[id] ?? {};
    if (!view) return;
    const values: Record<string, string | boolean> = {};
    const secretPayload: Record<string, string> = {};
    const clearList: string[] = [];
    for (const field of view.fields) {
      if (field.type === "secret") {
        const value = (secrets[field.key] ?? "").trim();
        if (value) secretPayload[field.key] = value;
        if (cleared[field.key]) clearList.push(field.key);
      } else {
        values[field.key] = draft[field.key] ?? initialDraft(field);
      }
    }
    setBusy(id);
    try {
      const next = await lumenApi.extensionsUpdateConfig(id, {
        values,
        secrets: secretPayload,
        clearSecrets: clearList,
      });
      setConfigs((current) => ({ ...current, [id]: next }));
      setDrafts((current) => ({
        ...current,
        [id]: Object.fromEntries(next.fields.map((field) => [field.key, initialDraft(field)])),
      }));
      setSecretDrafts((current) => ({ ...current, [id]: {} }));
      setClearSecrets((current) => ({ ...current, [id]: {} }));
      onToast("info", t("extensions.saved"));
    } catch (error) {
      onToast("warning", typeof error === "string" ? error : t("extensions.saveError"));
    } finally {
      setBusy(null);
    }
  };

  const confirmationText = (outcome: ExtensionInstallOutcome) => {
    switch (outcome.reason) {
      case "replace":
        return t("extensions.confirmReplace");
      case "newPermissions":
        return t("extensions.confirmPermissions");
      case "replaceAndNewPermissions":
        return t("extensions.confirmReplacePermissions");
      default:
        return t("extensions.confirmReplace");
    }
  };

  return (
    <section className="settings-section settings-section--last">
      <div className="settings-section-title">
        {t("extensions.manage")}
        <span className="settings-section-actions">
          <button type="button" className="settings-link" onClick={() => void handleInstallZip()}>
            {t("extensions.installZip")}
          </button>
          <button type="button" className="settings-link" onClick={() => void handleInstallFolder()}>
            {t("extensions.installFolder")}
          </button>
          <button type="button" className="settings-link" onClick={() => void handleOpenFolder()}>
            {t("extensions.openFolder")}
          </button>
          <button
            type="button"
            className="settings-link"
            disabled={busy !== null}
            onClick={() => void handleReload()}
          >
            {t("extensions.reload")}
          </button>
        </span>
      </div>
      <div className="settings-rowhint settings-rowhint--block">
        {t("extensions.note")}
      </div>

      {pendingInstall && (
        <div className="extension-confirm" role="alertdialog">
          <div className="settings-rowlabel">{t("extensions.confirmTitle")}</div>
          <div className="settings-rowhint">{confirmationText(pendingInstall.outcome)}</div>
          {pendingInstall.outcome.newPermissions.length > 0 && (
            <div className="extension-meta">
              <span className="settings-rowhint">{t("extensions.newPermissions")}:</span>
              {pendingInstall.outcome.newPermissions.map((permission) => (
                <span key={permission} className="settings-chip extension-chip">
                  {permission}
                </span>
              ))}
            </div>
          )}
          <div className="extension-meta">
            <button
              type="button"
              className="settings-button is-active"
              disabled={busy !== null}
              onClick={() =>
                void runInstall(pendingInstall.kind, pendingInstall.path, true, true)
              }
            >
              {t("extensions.confirmInstall")}
            </button>
            <button
              type="button"
              className="settings-link"
              onClick={() => setPendingInstall(null)}
            >
              {t("extensions.cancel")}
            </button>
          </div>
        </div>
      )}

      {extensions === null && <span className="lumen-spinner" aria-hidden="true" />}
      {extensions !== null && extensions.length === 0 && (
        <div className="settings-empty">{t("extensions.empty")}</div>
      )}
      {extensions?.map((extension) => {
        const statusKey =
          extension.status === "enabled"
            ? "extensions.status.enabled"
            : extension.status === "disabled"
              ? "extensions.status.disabled"
              : extension.status === "permissions"
                ? "extensions.status.permissions"
                : "extensions.status.invalid";
        const view = configs[extension.id];
        const draft = drafts[extension.id] ?? {};
        const secrets = secretDrafts[extension.id] ?? {};
        const cleared = clearSecrets[extension.id] ?? {};
        return (
          <div key={extension.id} className="extension-card">
            <div className="extension-head">
              {extension.icon ? (
                <img className="extension-icon" src={extension.icon} alt="" />
              ) : (
                <div className="extension-icon extension-icon--fallback">
                  {extension.name.slice(0, 1).toUpperCase()}
                </div>
              )}
              <div className="min-w-0 flex-1">
                <div className="settings-rowlabel">
                  {extension.name}
                  {extension.version && (
                    <span className="settings-badge">v{extension.version}</span>
                  )}
                  {extension.bundled && (
                    <span className="settings-badge">{t("extensions.builtIn")}</span>
                  )}
                  <span className={`extension-status extension-status--${extension.status}`}>
                    {t(statusKey)}
                  </span>
                </div>
                <div className="settings-rowhint">
                  {extension.description}
                  {extension.author ? ` · ${extension.author}` : ""}
                </div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={extension.enabled}
                aria-label={extension.name}
                className={`settings-switch ${extension.enabled ? "is-on" : ""}`}
                disabled={!extension.valid || extension.status === "permissions" || busy !== null}
                onClick={() => void handleToggle(extension)}
              >
                <span className="settings-switch-thumb" />
              </button>
            </div>

            {extension.error && (
              <div className="settings-inline-error">{extension.error}</div>
            )}
            {extension.status === "permissions" && (
              <div className="extension-meta">
                <button
                  type="button"
                  className="settings-button is-active"
                  disabled={busy !== null}
                  onClick={() => void handleApprove(extension.id)}
                >
                  {t("extensions.approve")}
                </button>
              </div>
            )}
            <div className="extension-meta">
              <span className="extension-command">
                <code>{extension.id}</code>
                {extension.providers.length > 0 &&
                  ` · ${extension.providers.length} ${t("extensions.providers")}`}
                {extension.commands.length > 0 &&
                  ` · ${extension.commands.length} ${t("extensions.commands")}`}
              </span>
            </div>
            {extension.permissions.length > 0 && (
              <div className="extension-meta">
                <span className="settings-rowhint">{t("extensions.permissions")}:</span>
                {extension.permissions.map((permission) => (
                  <span key={permission} className="settings-chip extension-chip">
                    {permission}
                  </span>
                ))}
              </div>
            )}
            {extension.commands.length > 0 && (
              <div className="extension-meta">
                <span className="settings-rowhint">{t("extensions.commands")}:</span>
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

            <div className="extension-meta">
              {extension.hasConfiguration && extension.valid && extension.status !== "permissions" && (
                <button
                  type="button"
                  className="settings-link"
                  disabled={busy !== null}
                  onClick={() => void toggleConfig(extension.id)}
                >
                  {openConfig === extension.id ? t("extensions.hideSettings") : t("extensions.settings")}
                </button>
              )}
              {armedRemove === extension.id ? (
                <>
                  <button
                    type="button"
                    className="settings-link settings-link--danger"
                    disabled={busy !== null}
                    onClick={() => void handleRemove(extension.id)}
                  >
                    {t("extensions.removeConfirm")}
                  </button>
                  <button
                    type="button"
                    className="settings-link"
                    onClick={() => setArmedRemove(null)}
                  >
                    {t("extensions.cancel")}
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="settings-link settings-link--danger"
                  disabled={busy !== null}
                  onClick={() => setArmedRemove(extension.id)}
                >
                  {t("extensions.remove")}
                </button>
              )}
            </div>

            {openConfig === extension.id && (
              <div className="extension-config">
                {!view && <span className="lumen-spinner" aria-hidden="true" />}
                {view?.fields.map((field) => {
                  const label = resolveLocalized(field.label, locale);
                  const description = resolveLocalized(field.description, locale);
                  return (
                    <div key={field.key} className="extension-config-field">
                      <label className="settings-rowlabel" htmlFor={`ext-${extension.id}-${field.key}`}>
                        {label}
                      </label>
                      {field.type === "boolean" && (
                        <button
                          id={`ext-${extension.id}-${field.key}`}
                          type="button"
                          role="switch"
                          aria-checked={Boolean(draft[field.key])}
                          className={`settings-switch ${draft[field.key] ? "is-on" : ""}`}
                          onClick={() =>
                            setDrafts((current) => ({
                              ...current,
                              [extension.id]: {
                                ...current[extension.id],
                                [field.key]: !draft[field.key],
                              },
                            }))
                          }
                        >
                          <span className="settings-switch-thumb" />
                        </button>
                      )}
                      {field.type === "select" && (
                        <select
                          id={`ext-${extension.id}-${field.key}`}
                          className="settings-select"
                          value={String(draft[field.key] ?? "")}
                          onChange={(event) =>
                            setDrafts((current) => ({
                              ...current,
                              [extension.id]: {
                                ...current[extension.id],
                                [field.key]: event.target.value,
                              },
                            }))
                          }
                        >
                          {field.options.map((option) => (
                            <option key={option.value} value={option.value}>
                              {resolveLocalized(option.label, locale)}
                            </option>
                          ))}
                        </select>
                      )}
                      {field.type === "string" && (
                        <input
                          id={`ext-${extension.id}-${field.key}`}
                          type="text"
                          className="settings-input"
                          value={String(draft[field.key] ?? "")}
                          onChange={(event) =>
                            setDrafts((current) => ({
                              ...current,
                              [extension.id]: {
                                ...current[extension.id],
                                [field.key]: event.target.value,
                              },
                            }))
                          }
                        />
                      )}
                      {field.type === "secret" && (
                        <>
                          <input
                            id={`ext-${extension.id}-${field.key}`}
                            type="password"
                            autoComplete="off"
                            className="settings-input"
                            placeholder={
                              field.hasValue
                                ? t("extensions.secretPlaceholder")
                                : ""
                            }
                            value={secrets[field.key] ?? ""}
                            onChange={(event) => {
                              const value = event.target.value;
                              setSecretDrafts((current) => ({
                                ...current,
                                [extension.id]: {
                                  ...current[extension.id],
                                  [field.key]: value,
                                },
                              }));
                              if (value) {
                                setClearSecrets((current) => ({
                                  ...current,
                                  [extension.id]: {
                                    ...current[extension.id],
                                    [field.key]: false,
                                  },
                                }));
                              }
                            }}
                          />
                          {field.hasValue && (
                            <label className="extension-secret-state">
                              <input
                                type="checkbox"
                                checked={Boolean(cleared[field.key])}
                                onChange={(event) =>
                                  setClearSecrets((current) => ({
                                    ...current,
                                    [extension.id]: {
                                      ...current[extension.id],
                                      [field.key]: event.target.checked,
                                    },
                                  }))
                                }
                              />
                              {t("extensions.secretClear")}
                            </label>
                          )}
                        </>
                      )}
                      {description && (
                        <div className="settings-rowhint">{description}</div>
                      )}
                    </div>
                  );
                })}
                {view && view.fields.length > 0 && (
                  <div className="extension-meta">
                    <button
                      type="button"
                      className="settings-button is-active"
                      disabled={busy !== null}
                      onClick={() => void saveConfig(extension.id)}
                    >
                      {t("extensions.save")}
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        );
      })}
    </section>
  );
}
