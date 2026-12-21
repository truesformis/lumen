import { invoke } from "@tauri-apps/api/core";

import { mapBackendItem } from "./searchService";
import { isTauriRuntime } from "./windowService";
import type {
  ActionOutcome,
  AppActionInfo,
  BackendSearchItem,
  ClipboardCopyOutcome,
  ClipboardEntry,
  ClipboardSettings,
  CommandArgs,
  CommandOutcome,
  CurrencyStatus,
  ExtensionCommandOutcome,
  ExtensionConfigUpdate,
  ExtensionConfigView,
  ExtensionInfo,
  ExtensionInstallOutcome,
  FileActionOutcome,
  GeneralPatch,
  IndexStatus,
  SearchPatch,
  SearchResult,
  SettingsOverview,
  SettingsSnapshot,
  SmartResultBackend,
  UpdateStatus,
  WebSearchResponse,
  WebSettings,
  DuplicateScanResult,
} from "../types";

export async function searchLocal(query: string): Promise<SearchResult[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  const rows = await invoke<BackendSearchItem[]>("search_local", { query });
  return rows.map(mapBackendItem);
}

export async function duplicatesScan(): Promise<DuplicateScanResult> {
  return invoke<DuplicateScanResult>("duplicates_scan", {});
}

export async function openApp(appId: number, asAdmin = false): Promise<ActionOutcome> {
  return invoke<ActionOutcome>("open_app", { appId, asAdmin });
}

export async function openAppLocation(appId: number): Promise<ActionOutcome> {
  return invoke<ActionOutcome>("open_app_location", { appId });
}

export async function appActions(appId: number): Promise<AppActionInfo> {
  return invoke<AppActionInfo>("app_actions", { appId });
}

export async function copyAppExecutablePath(appId: number): Promise<ActionOutcome> {
  return invoke<ActionOutcome>("copy_app_executable_path", { appId });
}

export async function showAppProperties(appId: number): Promise<ActionOutcome> {
  return invoke<ActionOutcome>("show_app_properties", { appId });
}

export async function openFile(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_file", { path });
}

export async function openFileLocation(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_file_location", { path });
}

export async function openContainingFolder(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_containing_folder", { path });
}

export async function copyPath(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("copy_path", { path });
}

export async function copyFilename(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("copy_filename", { path });
}

export async function copyFile(
  path: string,
  cut = false,
): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("copy_file", { path, cut });
}

export async function pasteFiles(selectedPath: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("paste_files", { selectedPath });
}

export async function renameFile(
  path: string,
  newName: string,
): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("rename_file", { path, newName });
}

export async function deleteFile(
  path: string,
  permanent = false,
  confirmed = false,
): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("delete_file", {
    path,
    permanent,
    confirmed,
  });
}

export async function openTerminal(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_terminal", { path });
}

export async function showProperties(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("show_properties", { path });
}

export async function openWith(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_with", { path });
}

export async function duplicateFile(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("duplicate_file", { path });
}

export async function createShortcut(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("create_shortcut", { path });
}

export async function compressToZip(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("compress_to_zip", { path });
}

export async function extractZip(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("extract_zip", { path });
}

export async function clipboardHasFiles(): Promise<boolean> {
  return invoke<boolean>("clipboard_has_files");
}

export async function getSettings(): Promise<SettingsSnapshot> {
  return invoke<SettingsSnapshot>("get_settings");
}

export async function pickFolder(): Promise<string | null> {
  return invoke<string | null>("pick_folder");
}

export async function addRoot(path: string): Promise<SettingsSnapshot> {
  return invoke<SettingsSnapshot>("add_root", { path });
}

export async function removeRoot(rootId: number): Promise<SettingsSnapshot> {
  return invoke<SettingsSnapshot>("remove_root", { rootId });
}

export async function addExclusion(pattern: string): Promise<SettingsSnapshot> {
  return invoke<SettingsSnapshot>("add_exclusion", { pattern });
}

export async function removeExclusion(pattern: string): Promise<SettingsSnapshot> {
  return invoke<SettingsSnapshot>("remove_exclusion", { pattern });
}

export async function rebuildIndex(): Promise<void> {
  return invoke("rebuild_index");
}

export async function reindexNow(): Promise<void> {
  return invoke("reindex_now");
}

export async function cancelIndexing(): Promise<void> {
  return invoke("cancel_indexing");
}

export async function clearUsageHistory(): Promise<void> {
  return invoke("clear_usage_history");
}

export async function getIndexStatus(): Promise<IndexStatus> {
  return invoke<IndexStatus>("index_status");
}

// ---------------------------------------------------------------------------
// Milestone 7: smart results, clipboard history, currency and web search
// ---------------------------------------------------------------------------

export async function copyText(
  text: string,
): Promise<{ ok: boolean; message: string | null }> {
  return invoke("copy_text", { text });
}

export async function smartQuery(
  query: string,
  lang: string,
): Promise<SmartResultBackend[]> {
  return invoke<SmartResultBackend[]>("smart_query", { query, lang });
}

export async function currencyStatus(): Promise<CurrencyStatus> {
  return invoke<CurrencyStatus>("currency_status");
}

export async function currencyRefresh(): Promise<CurrencyStatus> {
  return invoke<CurrencyStatus>("currency_refresh");
}

export async function currencySetAutoRefresh(
  enabled: boolean,
): Promise<CurrencyStatus> {
  return invoke<CurrencyStatus>("currency_set_auto_refresh", { enabled });
}

export async function clipboardGetSettings(): Promise<ClipboardSettings> {
  return invoke<ClipboardSettings>("clipboard_get_settings");
}

export async function clipboardUpdateSettings(
  settings: ClipboardSettings,
): Promise<ClipboardSettings> {
  return invoke<ClipboardSettings>("clipboard_update_settings", { settings });
}

export async function clipboardHistoryList(
  query?: string,
): Promise<ClipboardEntry[]> {
  return invoke<ClipboardEntry[]>("clipboard_history_list", {
    query: query && query.trim() ? query.trim() : null,
  });
}

export async function clipboardEntryImage(id: number): Promise<string | null> {
  return invoke<string | null>("clipboard_entry_image", { id });
}

export async function clipboardEntryCopy(
  id: number,
): Promise<ClipboardCopyOutcome> {
  return invoke<ClipboardCopyOutcome>("clipboard_entry_copy", { id });
}

export async function clipboardEntrySetPinned(
  id: number,
  pinned: boolean,
): Promise<void> {
  await invoke("clipboard_entry_set_pinned", { id, pinned });
}

export async function clipboardEntryDelete(id: number): Promise<void> {
  await invoke("clipboard_entry_delete", { id });
}

export async function clipboardHistoryClear(): Promise<void> {
  await invoke("clipboard_history_clear");
}

export async function webGetSettings(): Promise<WebSettings> {
  return invoke<WebSettings>("web_get_settings");
}

export async function webUpdateSettings(
  enabled: boolean,
  provider: string,
  language: string,
): Promise<WebSettings> {
  return invoke<WebSettings>("web_update_settings", {
    enabled,
    provider,
    language,
  });
}

export async function webSetApiKey(apiKey: string): Promise<WebSettings> {
  return invoke<WebSettings>("web_set_api_key", { apiKey });
}

export async function webClearApiKey(): Promise<WebSettings> {
  return invoke<WebSettings>("web_clear_api_key");
}

export async function webSearch(query: string): Promise<WebSearchResponse> {
  return invoke<WebSearchResponse>("web_search", { query });
}

export async function webClearCache(): Promise<WebSettings> {
  return invoke<WebSettings>("web_clear_cache");
}

// ---------------------------------------------------------------------------
// Milestone 8: settings, system commands, extensions and updates
// ---------------------------------------------------------------------------

export async function appSettingsGet(): Promise<SettingsOverview> {
  return invoke<SettingsOverview>("app_settings_get");
}

export async function appSettingsUpdateGeneral(
  patch: GeneralPatch,
): Promise<SettingsOverview> {
  return invoke<SettingsOverview>("app_settings_update_general", { patch });
}

export async function appSettingsUpdateSearch(
  patch: SearchPatch,
): Promise<SettingsOverview> {
  return invoke<SettingsOverview>("app_settings_update_search", { patch });
}

export async function appSettingsReset(): Promise<SettingsOverview> {
  return invoke<SettingsOverview>("app_settings_reset");
}

export async function appOpenLogs(): Promise<void> {
  await invoke("app_open_logs");
}

export async function appExit(): Promise<void> {
  await invoke("app_exit");
}

export async function appVersion(): Promise<string> {
  return invoke<string>("app_version");
}

export async function systemCommandExecute(
  id: string,
  args: CommandArgs,
  confirmed: boolean,
  lang: string,
): Promise<CommandOutcome> {
  return invoke<CommandOutcome>("system_command_execute", {
    id,
    args,
    confirmed,
    lang,
  });
}

export async function extensionsList(): Promise<ExtensionInfo[]> {
  return invoke<ExtensionInfo[]>("extensions_list");
}

export async function extensionsSetEnabled(
  id: string,
  enabled: boolean,
): Promise<ExtensionInfo[]> {
  return invoke<ExtensionInfo[]>("extensions_set_enabled", { id, enabled });
}

export async function extensionsReload(): Promise<ExtensionInfo[]> {
  return invoke<ExtensionInfo[]>("extensions_reload");
}

export async function extensionsOpenFolder(): Promise<void> {
  await invoke("extensions_open_folder");
}

export async function extensionsSearch(
  query: string,
  lang: string,
): Promise<WebSearchResponse["results"]> {
  return invoke<WebSearchResponse["results"]>("extensions_search", {
    query,
    lang,
  });
}

export async function extensionCommandExecute(
  id: string,
  lang: string,
  query?: string,
): Promise<ExtensionCommandOutcome> {
  return invoke<ExtensionCommandOutcome>("extension_command_execute", {
    id,
    lang,
    query: query ?? null,
  });
}

export async function extensionsPickZip(): Promise<string | null> {
  return invoke<string | null>("extensions_pick_zip");
}

export async function extensionsInstallZip(
  path: string,
  confirmReplace = false,
  acceptNewPermissions = false,
): Promise<ExtensionInstallOutcome> {
  return invoke<ExtensionInstallOutcome>("extensions_install_zip", {
    path,
    confirmReplace,
    acceptNewPermissions,
  });
}

export async function extensionsInstallFolder(
  path: string,
  confirmReplace = false,
  acceptNewPermissions = false,
): Promise<ExtensionInstallOutcome> {
  return invoke<ExtensionInstallOutcome>("extensions_install_folder", {
    path,
    confirmReplace,
    acceptNewPermissions,
  });
}

export async function extensionsRemove(
  id: string,
  confirmed: boolean,
): Promise<ExtensionInfo[]> {
  return invoke<ExtensionInfo[]>("extensions_remove", { id, confirmed });
}

export async function extensionsApprovePermissions(
  id: string,
): Promise<ExtensionInfo[]> {
  return invoke<ExtensionInfo[]>("extensions_approve_permissions", { id });
}

export async function extensionsGetConfig(
  id: string,
): Promise<ExtensionConfigView> {
  return invoke<ExtensionConfigView>("extensions_get_config", { id });
}

export async function extensionsUpdateConfig(
  id: string,
  update: ExtensionConfigUpdate,
): Promise<ExtensionConfigView> {
  return invoke<ExtensionConfigView>("extensions_update_config", { id, update });
}

export async function updateStatus(): Promise<UpdateStatus> {
  return invoke<UpdateStatus>("update_status");
}

export async function updateCheck(): Promise<UpdateStatus> {
  return invoke<UpdateStatus>("update_check");
}

export async function updateDownloadAndInstall(): Promise<UpdateStatus> {
  return invoke<UpdateStatus>("update_download_and_install");
}

export async function updatePostpone(version: string): Promise<UpdateStatus> {
  return invoke<UpdateStatus>("update_postpone", { version });
}
