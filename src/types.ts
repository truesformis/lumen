export type ResultKind = "application" | "file" | "folder" | "web" | "smart";

export type SmartCategory = "calculator" | "conversion" | "currency" | "command";

export interface CommandArgs {
  level?: number | null;
  target?: string | null;
}

/** Typed action carried by a system command or extension command result. */
export interface CommandPayload {
  id: string;
  args: CommandArgs;
  icon: string;
  requiresConfirmation: boolean;
  /** "info" (Enter copies), "normal" or "dangerous". */
  severity: string;
}

export interface CommandOutcome {
  ok: boolean;
  message: string;
  info?: string | null;
}

/** Extra information for calculator, conversion, currency and command results. */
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
  command?: CommandPayload | null;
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
  | WebIconSpec
  | CommandIconSpec;

export interface CommandIconSpec {
  type: "command";
  icon: string;
}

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
  /** File size in bytes (files only). */
  size?: number | null;
  /** Last modification time, Unix seconds. */
  modified?: number | null;
  /** Creation time, Unix seconds. */
  created?: number | null;
  /** Windows hidden attribute. */
  hidden?: boolean;
  /** Why the result matched (exact, prefix, token, name, folder, content, filter). */
  matchReason?: string | null;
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
  clipboardRegistered: boolean;
  clipboardShortcut: string;
  clipboardError: string | null;
  toggleRegistered: boolean;
  toggleShortcut: string;
  toggleError: string | null;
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
  welcomePending: boolean;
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
  size: number | null;
  modified: number | null;
  created: number | null;
  hidden: boolean;
  /** exact | prefix | token | name | folder | content | filter | application */
  matchReason: string | null;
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
  command?: CommandPayload | null;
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
  /** "ok", "disabled", "needs_key", "skipped" or "error" */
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
  cachedQueries: number;
  providers: WebProviderInfo[];
}

// ---------------------------------------------------------------------------
// Milestone 8: advanced settings, system commands, extensions and updates
// ---------------------------------------------------------------------------

export interface GeneralSettings {
  startWithWindows: boolean;
  startWithWindowsRegistered: boolean;
  startMinimized: boolean;
  shortcut: string;
  clipboardShortcut: string;
  toggleShortcut: string;
  theme: ThemePreference;
  language: LocaleId;
  closeBehavior: "hide" | "quit";
  resetQueryOnOpen: boolean;
  welcomeCompleted: boolean;
}

export type LocaleId = "en" | "it" | "de";

export interface SearchSettings {
  resultLimit: number;
  excludedTypes: string[];
  rankingUsage: boolean;
  rankingRecency: boolean;
  rankingFuzzy: boolean;
  duplicateExcludes: string[];
  duplicateMaxFileMb: number;
}

export interface DuplicateFile {
  path: string;
  name: string;
  size: number;
  modified: number;
}

export interface DuplicateGroup {
  hash: string;
  size: number;
  files: DuplicateFile[];
  wastedBytes: number;
}

export interface DuplicateScanResult {
  groups: DuplicateGroup[];
  scannedFiles: number;
  hashedFiles: number;
  cacheHits: number;
  skippedLarge: number;
  skippedInaccessible: number;
  truncated: boolean;
}

export interface SettingsOverview {
  general: GeneralSettings;
  search: SearchSettings;
  hotkey: HotkeyStatus;
}

export interface GeneralPatch {
  startWithWindows?: boolean;
  startMinimized?: boolean;
  shortcut?: string;
  clipboardShortcut?: string;
  toggleShortcut?: string;
  theme?: ThemePreference;
  language?: LocaleId;
  closeBehavior?: "hide" | "quit";
  resetQueryOnOpen?: boolean;
  welcomeCompleted?: boolean;
}

export interface SearchPatch {
  resultLimit?: number;
  excludedTypes?: string[];
  rankingUsage?: boolean;
  rankingRecency?: boolean;
  rankingFuzzy?: boolean;
  duplicateExcludes?: string[];
  duplicateMaxFileMb?: number;
}

export interface LocalizedText {
  en: string;
  it?: string | null;
  de?: string | null;
}

export interface ExtensionProviderInfo {
  id: string;
  name: string;
  description: string;
  trigger: string | null;
}

export interface ExtensionCommandInfo {
  id: string;
  trigger: string;
  title: LocalizedText;
  description: LocalizedText;
  acceptsQuery: boolean;
}

export interface ExtensionActionInfo {
  id: string;
  actionType: string;
  url: string | null;
  handler: string | null;
}

export interface ExtensionInfo {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  manifestVersion: number;
  icon: string | null;
  enabled: boolean;
  valid: boolean;
  status: "enabled" | "disabled" | "permissions" | "invalid";
  error: string | null;
  pendingPermissions: string[];
  permissions: string[];
  providers: ExtensionProviderInfo[];
  commands: ExtensionCommandInfo[];
  actions: ExtensionActionInfo[];
  hasConfiguration: boolean;
  bundled: boolean;
}

export interface ExtensionConfigOption {
  value: string;
  label: LocalizedText;
}

export interface ExtensionConfigField {
  key: string;
  type: "string" | "boolean" | "select" | "secret";
  label: LocalizedText;
  description: LocalizedText;
  required: boolean;
  options: ExtensionConfigOption[];
  value: string | boolean | null;
  hasValue: boolean;
}

export interface ExtensionConfigView {
  extensionId: string;
  fields: ExtensionConfigField[];
}

export interface ExtensionConfigUpdate {
  values: Record<string, string | boolean>;
  secrets: Record<string, string>;
  clearSecrets: string[];
}

export interface ExtensionInstallOutcome {
  needsConfirmation: boolean;
  reason: "replace" | "newPermissions" | "replaceAndNewPermissions" | null;
  newPermissions: string[];
  replacing: boolean;
  installed: boolean;
  extension: ExtensionInfo | null;
  message: string | null;
}

export interface ExtensionCommandOutcome {
  ok: boolean;
  message: string;
  copyValue: string | null;
  close: boolean;
}

export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
  date: string | null;
}

export interface UpdateStatus {
  currentVersion: string;
  configured: boolean;
  /** "idle", "not_configured", "up_to_date", "available", "downloading", "installing", "error" or "signature_error". */
  state: string;
  available: UpdateInfo | null;
  postponedVersion: string | null;
  error: string | null;
}

export interface UpdateProgress {
  phase: string;
  downloaded: number;
  total: number | null;
  percent: number | null;
  message: string | null;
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
