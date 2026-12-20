export type ResultKind = "application" | "file" | "folder" | "web";

export type AppGlyph =
  | "notepad"
  | "calculator"
  | "folder"
  | "gear"
  | "terminal"
  | "palette"
  | "scissors"
  | "pulse"
  | "bag"
  | "sliders"
  | "photos";

export interface TileIconSpec {
  type: "tile";
  glyph: AppGlyph;
  from: string;
  to: string;
  foreground?: string;
}

export interface DocumentIconSpec {
  type: "document";
  accent: string;
  accentSoft: string;
}

export interface FolderIconSpec {
  type: "folder";
}

export type WebProviderId = "google" | "youtube" | "wikipedia" | "github";

export interface WebIconSpec {
  type: "web";
  provider: WebProviderId;
}

export type ResultIconSpec =
  | TileIconSpec
  | DocumentIconSpec
  | FolderIconSpec
  | WebIconSpec;

export interface SearchResult {
  id: string;
  kind: ResultKind;
  title: string;
  subtitle: string;
  meta: string;
  target: string;
  keywords?: string[];
  icon: ResultIconSpec;
  /** Real app icon (data URL) extracted from the Windows shell. */
  iconData?: string | null;
  /** Backend application id for app quick actions. */
  appId?: number | null;
  canElevate?: boolean;
  /** Real filesystem path for file/folder actions. */
  realPath?: string | null;
}

export interface DisplayResult extends SearchResult {
  /** Position in the flattened result list, used for keyboard selection. */
  index: number;
}

export interface ResultSection {
  kind: ResultKind;
  title: string;
  results: DisplayResult[];
}

export interface SearchResponse {
  sections: ResultSection[];
  flat: DisplayResult[];
}

export type ThemePreference = "system" | "light" | "dark";
export type EffectiveTheme = "light" | "dark";

export interface HotkeyStatus {
  registered: boolean;
  shortcut: string;
  error: string | null;
}

export interface IndexStatus {
  indexing: boolean;
  phase: string;
  currentRoot: string | null;
  filesIndexed: number;
  rootsReady: number;
  rootsTotal: number;
  appsIndexed: number;
  lastCompleted: number | null;
  error: string | null;
}

export interface RootRecord {
  id: number;
  path: string;
  label: string;
  isDefault: boolean;
  indexedCount: number;
  status: string;
  lastScanCompleted: number | null;
}

export interface SettingsSnapshot {
  roots: RootRecord[];
  exclusions: string[];
  status: IndexStatus;
}

export interface Bootstrap {
  windowVisible: boolean;
  hotkey: HotkeyStatus;
  indexStatus: IndexStatus;
}

export interface OpenOutcome {
  opened: boolean;
  message: string | null;
}

export interface ActionOutcome {
  ok: boolean;
  message: string | null;
}

export interface FileActionOutcome extends ActionOutcome {
  newPath: string | null;
}

export interface BackendSearchItem {
  id: string;
  kind: "application" | "file" | "folder";
  title: string;
  subtitle: string;
  meta: string;
  target: string;
  appId: number | null;
  appIcon: string | null;
  canElevate: boolean;
  path: string | null;
}

export interface ToastMessage {
  id: number;
  tone: "info" | "warning";
  text: string;
}
