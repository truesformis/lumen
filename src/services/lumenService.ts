import { invoke } from "@tauri-apps/api/core";

import { mapBackendItem } from "./searchService";
import { isTauriRuntime } from "./windowService";
import type {
  ActionOutcome,
  BackendSearchItem,
  FileActionOutcome,
  IndexStatus,
  SearchResult,
  SettingsSnapshot,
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

export async function openFile(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_file", { path });
}

export async function openFileLocation(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("open_file_location", { path });
}

export async function copyPath(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("copy_path", { path });
}

export async function copyFile(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("copy_file", { path });
}

export async function renameFile(
  path: string,
  newName: string,
): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("rename_file", { path, newName });
}

export async function deleteFile(path: string): Promise<FileActionOutcome> {
  return invoke<FileActionOutcome>("delete_file", { path });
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
