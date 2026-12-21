export type ResultKind = "application" | "file" | "folder" | "web" | "smart";

export type SmartCategory = "calculator" | "conversion" | "currency";

/** Extra information for calculator, conversion and currency results. */
export interface SmartInfo {
  category: SmartCategory;
  badge: string;
  copyValue: string;
  status: string | null;
  statusLabel: string | null;
  detail: string | null;
  provider: string | null;
  rateDate: string | null;
  lastSuccessAt: number | null;
}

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
  /** Short excerpt around the hit when the document body matched. */
  excerpt?: string | null;
  /** True when the result matched inside the document, not its name. */
  contentMatch?: boolean;
  /** Calculator, conversion and currency results. */
  smart?: SmartInfo | null;
  /** Live web results: favicon and optional thumbnail. */
  faviconUrl?: string | null;
  thumbnailUrl?: string | null;
  domain?: string | null;
}

export interface DisplayResult extends SearchResult {
  /** Position in the flattened result list, used for keyboard selection. */
  index: number;
}

export interface ResultSection {
  /** Stable identity for React keys and ARIA labels (kind can repeat). */
  id: string;
  kind: ResultKind;
  title: string;
  /** Small right-aligned caption, for example the web search provider. */
  hint?: string | null;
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
  info: string | null;
  newPath: string | null;
  newPaths: string[];
}

export interface AppActionInfo {
  canLaunch: boolean;
  canReveal: boolean;
  canCopyExecutablePath: boolean;
  canShowProperties: boolean;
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
  /** "content" when the match came from the document body. */
  matchSource: string | null;
  /** Short plain-text excerpt around the matched terms. */
  excerpt: string | null;
}

export interface ToastMessage {
  id: number;
  tone: "info" | "warning";
  text: string;
  actionLabel?: string;
  onAction?: () => void;
}

export type QuickLookKind =
  | "image"
  | "pdf"
  | "video"
  | "audio"
  | "text"
  | "docx"
  | "folder"
  | "unsupported";

export interface QuickLookImageData {
  type: "image";
  width: number;
  height: number;
  mime: string;
  dataUrl: string;
}

export interface QuickLookPdfData {
  type: "pdf";
  pageCount: number;
  pageWidth: number;
  pageHeight: number;
  dataUrl: string;
}

export interface QuickLookVideoData {
  type: "video";
  width: number | null;
  height: number | null;
  durationMs: number | null;
  thumbnailDataUrl: string | null;
}

export interface QuickLookAudioData {
  type: "audio";
  title: string | null;
  artist: string | null;
  album: string | null;
  durationMs: number | null;
  bitrateKbps: number | null;
  sampleRateHz: number | null;
  channels: number | null;
  coverDataUrl: string | null;
}

export interface QuickLookTextData {
  type: "text";
  language: string;
  content: string;
  linesShown: number;
  truncated: boolean;
}

export interface QuickLookDocxData {
  type: "docx";
  paragraphs: string[];
  truncated: boolean;
}

export interface QuickLookFolderItem {
  name: string;
  kind: "file" | "folder" | string;
  extension: string;
  size: number;
  category: string;
}

export interface QuickLookFolderData {
  type: "folder";
  fileCount: number;
  folderCount: number;
  totalFiles: number;
  totalFolders: number;
  totalSize: number;
  items: QuickLookFolderItem[];
  contentsLimited: boolean;
}

export interface QuickLookUnsupportedData {
  type: "unsupported";
}

export type QuickLookData =
  | QuickLookImageData
  | QuickLookPdfData
  | QuickLookVideoData
  | QuickLookAudioData
  | QuickLookTextData
  | QuickLookDocxData
  | QuickLookFolderData
  | QuickLookUnsupportedData;

export interface QuickLookPreview {
  path: string;
  name: string;
  extension: string;
  size: number;
  modified: number;
  kind: QuickLookKind;
  data: QuickLookData;
}

export interface QuickLookError {
  code: string;
  message: string;
}

// ---------------------------------------------------------------------------
// Milestone 7: clipboard history, smart results, currency and web search
// ---------------------------------------------------------------------------

export interface SmartResultBackend {
  id: string;
  category: SmartCategory;
  title: string;
  subtitle: string;
  badge: string;
  copyValue: string;
  status: string | null;
  statusLabel: string | null;
  detail: string | null;
  provider: string | null;
  rateDate: string | null;
  lastSuccessAt: number | null;
}

export interface WebResultBackend {
  id: string;
  title: string;
  url: string;
  description: string;
  domain: string;
  faviconUrl: string | null;
  thumbnailUrl: string | null;
}

export interface WebSearchResponse {
  /** "ok", "disabled", "needs_key" or "error" */
  status: string;
  message: string | null;
  provider: string;
  providerLabel: string;
  results: WebResultBackend[];
  fetchedAt: number | null;
  cached: boolean;
  language: string;
}

export interface WebProviderInfo {
  id: string;
  label: string;
  requiresKey: boolean;
  description: string;
  pricing: string;
  setupUrl: string;
  free: boolean;
}

export interface WebSettings {
  enabled: boolean;
  provider: string;
  language: string;
  hasApiKey: boolean;
  providers: WebProviderInfo[];
}

export interface ClipboardEntry {
  id: number;
  /** "text", "image" or "files" */
  kind: string;
  preview: string;
  text: string | null;
  filePaths: string[];
  imageWidth: number;
  imageHeight: number;
  hasImage: boolean;
  byteSize: number;
  sourceApp: string;
  pinned: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface ClipboardSettings {
  enabled: boolean;
  retentionDays: number;
  excludedApps: string[];
}

export interface ClipboardCopyOutcome {
  ok: boolean;
  kind: string | null;
  message: string | null;
}

export interface CurrencyStatus {
  providerName: string;
  providerUrl: string;
  ratesCount: number;
  rateDate: string | null;
  lastSuccessAt: number | null;
  lastAttemptAt: number | null;
  lastError: string | null;
  autoRefresh: boolean;
  /** "current", "cached", "failed" or "unavailable" */
  status: string;
  statusLabel: string;
  currencies: string[];
}
