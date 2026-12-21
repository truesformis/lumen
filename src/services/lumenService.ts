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
  CurrencyStatus,
  FileActionOutcome,
  IndexStatus,
  SearchResult,
  SettingsSnapshot,
  SmartResultBackend,
  WebSearchResponse,
  WebSettings,
} from "../types";

export async function searchLocal(query: string): Promise<SearchResult[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  const rows = await invoke<BackendSearchItem[]>("search_local", { query });
  return rows.map(mapBackendItem);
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

export async function smartQuery(query: string): Promise<SmartResultBackend[]> {
  return invoke<SmartResultBackend[]>("smart_query", { query });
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
