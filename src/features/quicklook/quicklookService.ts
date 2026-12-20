import { invoke } from "@tauri-apps/api/core";

import type { QuickLookError, QuickLookPreview } from "../../types";
import { isTauriRuntime } from "../../services/windowService";

/** Turn Tauri command rejections into a predictable error shape. */
export function normalizeQuickLookError(error: unknown): QuickLookError {
  if (error && typeof error === "object") {
    const candidate = error as Partial<QuickLookError>;
    if (
      typeof candidate.code === "string" &&
      typeof candidate.message === "string"
    ) {
      return { code: candidate.code, message: candidate.message };
    }
  }
  if (typeof error === "string" && error.trim()) {
    return { code: "error", message: error };
  }
  return { code: "error", message: "This preview could not be prepared." };
}

export async function fetchQuickLookPreview(
  path: string,
): Promise<QuickLookPreview> {
  if (!isTauriRuntime()) {
    throw {
      code: "unavailable",
      message: "Quick Look previews are available in the native Lumen app.",
    } satisfies QuickLookError;
  }
  return invoke<QuickLookPreview>("quicklook_preview", { path });
}
