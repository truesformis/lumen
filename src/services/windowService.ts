import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { Bootstrap, OpenOutcome } from "../types";

export const EVENT_OPENED = "lumen://opened";
export const EVENT_DISMISS_REQUEST = "lumen://dismiss-request";
export const EVENT_INDEX_STATUS = "lumen://index-status";
export const EVENT_APPS_UPDATED = "lumen://apps-updated";
export const EVENT_CLIPBOARD_UPDATED = "lumen://clipboard-updated";
export const EVENT_CURRENCY_UPDATED = "lumen://currency-updated";

/** True inside the Tauri WebView, false in a normal browser preview. */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function resizeWindow(height: number): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  try {
    await invoke("resize_window", { height });
  } catch (error) {
    console.error("Lumen: resize_window failed", error);
  }
}

export async function hideWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  try {
    await invoke("hide_window");
  } catch (error) {
    console.error("Lumen: hide_window failed", error);
  }
}

export async function openResult(label: string, target: string): Promise<OpenOutcome> {
  return invoke<OpenOutcome>("open_result", { request: { label, target } });
}

/**
 * Register the frontend as ready and receive the initial window visibility,
 * global-shortcut status and index status in one round trip.
 */
export async function bootstrapLumen(): Promise<Bootstrap> {
  return invoke<Bootstrap>("frontend_ready");
}

export async function listenToLumenEvent(
  event: typeof EVENT_OPENED | typeof EVENT_DISMISS_REQUEST,
  handler: () => void,
): Promise<UnlistenFn> {
  return listen(event, () => handler());
}

export async function listenToIndexStatus(
  handler: (status: import("../types").IndexStatus) => void,
): Promise<UnlistenFn> {
  return listen<import("../types").IndexStatus>(EVENT_INDEX_STATUS, (event) =>
    handler(event.payload),
  );
}

/** Refresh visible results when app discovery or icon caching changes rows. */
export async function listenToAppsUpdated(handler: () => void): Promise<UnlistenFn> {
  return listen(EVENT_APPS_UPDATED, () => handler());
}

/** Clipboard history changed (new capture, pin, delete, clear or setting). */
export async function listenToClipboardUpdated(
  handler: () => void,
): Promise<UnlistenFn> {
  return listen(EVENT_CLIPBOARD_UPDATED, () => handler());
}

/** Exchange rates finished a background refresh (success or failure). */
export async function listenToCurrencyUpdated(
  handler: () => void,
): Promise<UnlistenFn> {
  return listen(EVENT_CURRENCY_UPDATED, () => handler());
}
