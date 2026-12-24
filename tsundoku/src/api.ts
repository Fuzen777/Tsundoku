import { Channel, convertFileSrc, invoke as tauriInvoke, isTauri, type InvokeArgs, type InvokeOptions } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"
import { getCurrentWindow } from "@tauri-apps/api/window"
import { ask, open, save } from "@tauri-apps/plugin-dialog"
import { openUrl } from "@tauri-apps/plugin-opener"
import { formatSlowIpcMessage, SLOW_IPC_THRESHOLD_MS } from "./debugLog"
import type { FileType } from "./bindings/FileType"
import { DEFAULT_FILE_TYPES } from "./fileTypes"
import { hasActiveWatchedSchedule } from "./watchedSchedule"
import { relaunch } from "@tauri-apps/plugin-process"
import { check } from "@tauri-apps/plugin-updater"
import type { AddedLinks } from "./bindings/AddedLinks"
import type { AddedTorrents } from "./bindings/AddedTorrents"
import type { AddingSettings } from "./bindings/AddingSettings"
import type { AppInfo } from "./bindings/AppInfo"
import type { AppearanceSettings } from "./bindings/AppearanceSettings"
import type { BackgroundSettings } from "./bindings/BackgroundSettings"
import type { DebugLogExportFormat } from "./bindings/DebugLogExportFormat"
import type { DebugLogExportOptions } from "./bindings/DebugLogExportOptions"
import type { DebugLogExportPreview } from "./bindings/DebugLogExportPreview"
import type { DebugLogMode } from "./bindings/DebugLogMode"
import type { DebugLogStatus } from "./bindings/DebugLogStatus"
import type { ButtonPlace } from "./bindings/ButtonPlace"
import type { ChangelogSection } from "./bindings/ChangelogSection"
import type { WhatsNew } from "./bindings/WhatsNew"
import type { WhatsNewSettings } from "./bindings/WhatsNewSettings"
import type { LibtorrentNotice } from "./bindings/LibtorrentNotice"
import type { ClickNLoadStatus } from "./bindings/ClickNLoadStatus"
import type { ClipRange } from "./bindings/ClipRange"
import type { CookieSource } from "./bindings/CookieSource"
import type { CookiesFromRule } from "./bindings/CookiesFromRule"
import type { DiscoveredCookieSource } from "./bindings/DiscoveredCookieSource"
import type { BrowserSettings } from "./bindings/BrowserSettings"
import type { BrowserStatus } from "./bindings/BrowserStatus"
import type { SeenDownload } from "./bindings/SeenDownload"
import type { AccountError } from "./bindings/AccountError"
import type { FanboxSignIn } from "./bindings/FanboxSignIn"
import type { PixivAccount } from "./bindings/PixivAccount"
import type { PixivWarningStatus } from "./bindings/PixivWarningStatus"
import type { PortableUpdateInfo } from "./bindings/PortableUpdateInfo"
import type { PortableUpdateProgress } from "./bindings/PortableUpdateProgress"
import type { Paused } from "./bindings/Paused"
import type { Destination } from "./bindings/Destination"
import type { DestinationQuery } from "./bindings/DestinationQuery"
import type { ExplainTarget } from "./bindings/ExplainTarget"
import type { RuleExplanation } from "./bindings/RuleExplanation"
import type { DetectedTool } from "./bindings/DetectedTool"
import type { DownloadLog } from "./bindings/DownloadLog"
import type { DownloadProgressEvent } from "./bindings/DownloadProgressEvent"
import type { DownloadSettings } from "./bindings/DownloadSettings"
import type { EnableLongPathsOutcome } from "./bindings/EnableLongPathsOutcome"
import type { EpubChapterContent } from "./bindings/EpubChapterContent"
import type { FetchedTorrentLinks } from "./bindings/FetchedTorrentLinks"
import type { FirstRunChoices } from "./bindings/FirstRunChoices"
import type { FirstRunOptions } from "./bindings/FirstRunOptions"
import type { FolderRule } from "./bindings/FolderRule"
import type { FoundLinks } from "./bindings/FoundLinks"
import type { HandlersStatus } from "./bindings/HandlersStatus"
import type { HistoryData } from "./bindings/HistoryData"
import type { HistoryExportFormat } from "./bindings/HistoryExportFormat"
import type { HistoryFile } from "./bindings/HistoryFile"
import type { HistoryFilters } from "./bindings/HistoryFilters"
import type { HistoryGroupCount } from "./bindings/HistoryGroupCount"
import type { HistoryInsights } from "./bindings/HistoryInsights"
import type { HistoryQuery } from "./bindings/HistoryQuery"
import type { HistoryPage } from "./bindings/HistoryPage"
import type { HistorySize } from "./bindings/HistorySize"
import type { InspectRemoteZipRule } from "./bindings/InspectRemoteZipRule"
import type { RemoteZipInspectOutcome } from "./bindings/RemoteZipInspectOutcome"
import type { FoldedMirror } from "./bindings/FoldedMirror"
import type { MirrorEntry } from "./bindings/MirrorEntry"
import type { LinkFileKind } from "./bindings/LinkFileKind"
import type { LinkPreview } from "./bindings/LinkPreview"
import type { ListArrangements } from "./bindings/ListArrangements"
import type { PickerLayouts } from "./bindings/PickerLayouts"
import type { FoldedHeaders } from "./bindings/FoldedHeaders"
import type { NavigationSettings } from "./bindings/NavigationSettings"
import type { RenameMove } from "./bindings/RenameMove"
import type { StartView } from "./bindings/StartView"
import type { ListingKind } from "./bindings/ListingKind"
import type { ListingMore } from "./bindings/ListingMore"
import type { ListingProgress } from "./bindings/ListingProgress"
import type { LongPathsNotice } from "./bindings/LongPathsNotice"
import type { LongPathsStatus } from "./bindings/LongPathsStatus"
import type { MaximizeButtonState } from "./bindings/MaximizeButtonState"
import type { NotificationTarget } from "./bindings/NotificationTarget"
import type { NotificationToast } from "./bindings/NotificationToast"
import type { MoreEvent } from "./bindings/MoreEvent"
import type { MoreItems } from "./bindings/MoreItems"
import type { MoreRead } from "./bindings/MoreRead"
import type { MovedFiles } from "./bindings/MovedFiles"
import type { PastDownload } from "./bindings/PastDownload"
import type { Package } from "./bindings/Package"
import type { PackageEditSummary } from "./bindings/PackageEditSummary"
import type { PackagesOverview } from "./bindings/PackagesOverview"
import type { PendingLink } from "./bindings/PendingLink"
import type { PreparedPreview } from "./bindings/PreparedPreview"
import type { PreviewDescriptor } from "./bindings/PreviewDescriptor"
import type { PreviewSource } from "./bindings/PreviewSource"
import type { ItemKey } from "./bindings/ItemKey"
import type { ItemQuality } from "./bindings/ItemQuality"
import type { NewWatchedSource } from "./bindings/NewWatchedSource"
import type { PictureCrop } from "./bindings/PictureCrop"
import type { AddedWatchedSource } from "./bindings/AddedWatchedSource"
import type { WatchedEditParams } from "./bindings/WatchedEditParams"
import type { WatchedFolderPreview } from "./bindings/WatchedFolderPreview"
import type { WatchedFolderPreviewRequest } from "./bindings/WatchedFolderPreviewRequest"
import type { WatchedPickerBucket } from "./bindings/WatchedPickerBucket"
import type { WatchedProgressEvent } from "./bindings/WatchedProgressEvent"
import type { WatchedSource } from "./bindings/WatchedSource"
import type { WatchedSettings } from "./bindings/WatchedSettings"
import type { WatchedTickChange } from "./bindings/WatchedTickChange"
import type { Preset } from "./bindings/Preset"
import type { PresetsOverview } from "./bindings/PresetsOverview"
import type { QualitySelection } from "./bindings/QualitySelection"
import type { QueueItem } from "./bindings/QueueItem"
import type { RelinkOptions } from "./bindings/RelinkOptions"
import type { QueuePick } from "./bindings/QueuePick"
import type { QueueSource } from "./bindings/QueueSource"
import type { RightAwayRule } from "./bindings/RightAwayRule"
import type { RulePreset } from "./bindings/RulePreset"
import type { RulePresetQuery } from "./bindings/RulePresetQuery"
import type { SkipRules } from "./bindings/SkipRules"
import type { SavedPendingListing } from "./bindings/SavedPendingListing"
import type { SavedTicks } from "./bindings/SavedTicks"
import type { RuleSuggestions } from "./bindings/RuleSuggestions"
import type { RuleExamples } from "./bindings/RuleExamples"
import type { ShownError } from "./bindings/ShownError"
import type { SiteSignIn } from "./bindings/SiteSignIn"
import type { SiteSignInSessionState } from "./bindings/SiteSignInSessionState"
import type { SourceScheduleOverride } from "./bindings/SourceScheduleOverride"
import type { SupportedSites } from "./bindings/SupportedSites"
import type { TakeBrowserAction } from "./bindings/TakeBrowserAction"
import type { TakeBrowserRule } from "./bindings/TakeBrowserRule"
import type { TorrentFolderStatus } from "./bindings/TorrentFolderStatus"
import type { TorrentOptions } from "./bindings/TorrentOptions"
import type { NetworkStatus } from "./bindings/NetworkStatus"
import type { ToolCaches } from "./bindings/ToolCaches"
import type { ToolDownload } from "./bindings/ToolDownload"
import type { ToolId } from "./bindings/ToolId"
import type { ToolProgress } from "./bindings/ToolProgress"
import type { ToolStatus } from "./bindings/ToolStatus"
import type { ToolUpdateCheck } from "./bindings/ToolUpdateCheck"
import type { ToolUpdateOutcome } from "./bindings/ToolUpdateOutcome"
import type { ToolsOverview } from "./bindings/ToolsOverview"
import type { UnpackingRule } from "./bindings/UnpackingRule"
import type { RuleTrial } from "./bindings/RuleTrial"
import type { UpdateChannel } from "./bindings/UpdateChannel"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentDetails } from "./bindings/TorrentDetails"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import type { PostPreviewImage } from "./bindings/PostPreviewImage"
import type { VideoFormats } from "./bindings/VideoFormats"
import type { VideoFormatsParams } from "./bindings/VideoFormatsParams"
import type { VideoInfo } from "./bindings/VideoInfo"
import {
  manyDownloadFilesStandIns,
  manyPendingStandIns,
  manyQueueStandIns,
  manySupportedSitesStandIn,
  manyTorrentStandIns,
  standInPackageActions,
  standInSiteIconUrl,
  standIns,
  subscribeStandInPackages,
  subscribeStandInPending,
  subscribeStandInQueue,
  subscribeStandInSiteSignIns,
  subscribeStandInSiteSignInSession,
  subscribeStandInWatched,
} from "./standIns"

/*
  The only place the UI calls the Rust side. Types come from src/bindings, generated from the Rust core.
  Outside Tauri (the UI opened in a plain browser to check a layout), reads return the stand-ins from standIns.ts and
  actions fail, instead of everything failing.
*/

export const queryKeys = {
  appInfo: ["app-info"],
  toolsNeedSetup: ["tools-need-setup"],
  firstRunOptions: ["first-run-options"],
  toolsOverview: ["tools-overview"],
  detectedTools: ["detected-tools"],
  toolDownloads: ["tool-downloads"],
  presets: ["presets"],
  presetArguments: ["preset-arguments"],
  folderRules: ["folder-rules"],
  fileTypes: ["file-types"],
  downloadDestination: ["download-destination"],
  downloadLog: ["download-log"],
  rulePreset: ["rule-preset"],
  ruleRightAway: ["rule-right-away"],
  ruleTakeBrowser: ["rule-take-browser"],
  ruleCookiesFrom: ["rule-cookies-from"],
  ruleSkipClipboard: ["rule-skip-clipboard"],
  ruleUnpacking: ["rule-unpacking"],
  ruleInspectRemoteZip: ["rule-inspect-remote-zip"],
  ruleTrial: ["rule-trial"],
  skipRules: ["skip-rules"],
  ruleSuggestions: ["rule-suggestions"],
  ruleExamples: ["rule-examples"],
  queue: ["queue"],
  pending: ["pending"],
  removedLinksCount: ["removed-links-count"],
  packages: ["packages"],
  torrents: ["torrents"],
  torrentDetails: ["torrent-details"],
  watched: ["watched"],
  listArrangements: ["list-arrangements"],
  pickerLayouts: ["picker-layouts"],
  history: ["history"],
  historyFilters: ["history-filters"],
  videoDownloads: ["video-downloads"],
  downloadFiles: ["download-files"],
  leftOutFiles: ["left-out-files"],
  leftOutSharedFiles: ["left-out-shared-files"],
  downloadOptions: ["download-options"],
  torrentOptions: ["torrent-options"],
  torrentNetwork: ["torrent-network"],
  torrentFolder: ["torrent-folder"],
  torrentHandlers: ["torrent-handlers"],
  pastPasswordCount: ["past-password-count"],
  addingOptions: ["adding-options"],
  clickNLoad: ["click-n-load"],
  browserStatus: ["browser-status"],
  browserSeen: ["browser-seen"],
  browserCookieSources: ["browser-cookie-sources"],
  paused: ["paused"],
  pixivAccount: ["pixiv-account"],
  pixivWarning: ["pixiv-warning"],
  fanboxSignIn: ["fanbox-sign-in"],
  siteSignIns: ["site-sign-ins"],
  activeSiteSignIn: ["active-site-sign-in"],
  backgroundOptions: ["background-options"],
  watchedOptions: ["watched-options"],
  appearanceOptions: ["appearance-options"],
  navigationOptions: ["navigation-options"],
  debugLog: ["debug-log"],
  defaultDownloadFolder: ["default-download-folder"],
  supportedSites: ["supported-sites"],
  appUpdate: ["app-update"],
  whatsNew: ["whats-new"],
  releaseNotes: ["release-notes"],
  libtorrentRelease: ["libtorrent-release"],
  longPathsStatus: ["long-paths-status"],
  downloadPreviewImages: (downloadId: number) => ["download-preview-images", downloadId] as const,
  fanboxPostImages: (url: string) => ["fanbox-post-images", url] as const,
} as const

/** Sent by the core while a tool is installed or updated. */
const TOOL_PROGRESS_EVENT = "tool-progress"
/** Sent while downloading a signed portable release update ZIP. */
const PORTABLE_UPDATE_PROGRESS_EVENT = "portable-update-progress"
/** Sent by the core when a tool changed on its own, such as yt-dlp's or gallery-dl's daily update. */
const TOOLS_CHANGED_EVENT = "tools-changed"
/** Sent by the core when an incoming link folds into an active Pending or Downloads item as an alternate mirror. */
const MIRROR_FOLDED_EVENT = "mirror-folded"
/** Sent by the core with every queue item when the queue changes. */
const QUEUE_CHANGED_EVENT = "queue-changed"
/** What the tools run for something other than a download send and receive, in bytes a second, when it changes. */
const BACKGROUND_TRAFFIC_EVENT = "background-traffic"
/** Sent by the core while a download runs. */
const DOWNLOAD_PROGRESS_EVENT = "download-progress"
/** Sent when Windows Long Paths disabled caused tag truncation or a path-too-long failure (`TSUN-107`). */
const LONG_PATHS_NEEDED_EVENT = "long-paths-needed"
/** Sent by the core with every pending link when they change. */
const PENDING_CHANGED_EVENT = "pending-changed"
/** Sent with PackagesOverview whenever active or recent packages change. */
const PACKAGES_CHANGED_EVENT = "packages-changed"
/** Sent by the core with every torrent when they change. */
const TORRENTS_CHANGED_EVENT = "torrents-changed"
/** Sent by the core every second while torrents download. */
const TORRENT_PROGRESS_EVENT = "torrent-progress"
const WATCHED_CHANGED_EVENT = "watched-changed"
/** Sent when watched sources change from a scheduled background run (avoids yanking Sources → All New). */
const WATCHED_SCHEDULED_CHANGED_EVENT = "watched-scheduled-changed"
/** Sent with live listing progress while checking a watched source. */
const WATCHED_PROGRESS_EVENT = "watched-progress"
/** Sent by the app with the options when how links get added changes, such as from the tray's Watch Clipboard. */
const ADDING_OPTIONS_CHANGED_EVENT = "adding-options-changed"
/** Sent by the app when the Click'n'Load receiver starts or stops listening, or can't. */
const CLICK_N_LOAD_CHANGED_EVENT = "click-n-load-changed"
/** Sent by the app with a download in Settings → Browser's Seen in the Browser whenever it changes. */
const BROWSER_SEEN_EVENT = "browser-seen"
/** Sent by the app when Seen in the Browser is cleared. */
const BROWSER_SEEN_CLEARED_EVENT = "browser-seen-cleared"
/** Sent by the app when a browser connects or leaves. */
const BROWSER_STATUS_EVENT = "browser-status-changed"
/** Sent by the app with what's paused when the title bar's Pause button, the tray or Watch Clipboard changes it. */
const PAUSED_CHANGED_EVENT = "paused-changed"
const PIXIV_ACCOUNT_CHANGED_EVENT = "pixiv-account-changed"
const PIXIV_SIGN_IN_FAILED_EVENT = "pixiv-sign-in-failed"
const PIXIV_WARNING_CHANGED_EVENT = "pixiv-warning-changed"
const FANBOX_SIGN_IN_CHANGED_EVENT = "fanbox-sign-in-changed"
const FANBOX_SIGN_IN_FAILED_EVENT = "fanbox-sign-in-failed"
const SITE_SIGN_INS_CHANGED_EVENT = "site-sign-ins-changed"
const SITE_SIGN_IN_SESSION_EVENT = "site-sign-in-session-changed"
/** Sent by the app when the pointer comes onto the maximize button, presses it or leaves: a window of the app's lies
 * over the button (`title_bar.rs`), so the WebView doesn't see the pointer there. */
const MAXIMIZE_BUTTON_EVENT = "maximize-button"

function outsideTauri(): Promise<never> {
  return Promise.reject(new Error("This action needs the Tsundoku app, not a browser."))
}

/** In a browser, whether the address has `?name` (`?setup`, `&portable`), to see what the stand-ins don't show. */
function addressHas(name: string): boolean {
  return new URLSearchParams(window.location.search).has(name)
}

/** In a browser, the number in `?name=5000`, or null without one. */
function addressNumber(name: string): number | null {
  const value = Number(new URLSearchParams(window.location.search).get(name))
  return Number.isInteger(value) && value > 0 ? value : null
}

/** In a browser, a non-negative integer in `?name=0`, or null without one. */
function addressNonNegative(name: string): number | null {
  const raw = new URLSearchParams(window.location.search).get(name)
  if (raw === null || raw.trim() === "") return null
  const value = Number(raw)
  return Number.isInteger(value) && value >= 0 ? value : null
}

/** In a browser, adding `?portable` to the address shows a portable copy. */
export function getAppInfo(): Promise<AppInfo> {
  if (!isTauri()) return Promise.resolve({ ...standIns.appInfo, portable: addressHas("portable") })
  return invoke<AppInfo>("app_info")
}

/** Opens the data folder in File Explorer. Rejects with Windows' reason as a string. */
export async function openDataFolder(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_data_folder")
}

/** Live debug-log state mirrored from the core for zero-overhead slow-IPC & UI-error reporting. */
let debugWriting = false
let debugVerbose = false

/** Synchronizes frontend debug-log flags with `DebugLogStatus` returned by the core. */
export function syncDebugLogFlags(status: Pick<DebugLogStatus, "mode" | "verbose">): void {
  debugWriting = status.mode !== "off"
  debugVerbose = debugWriting && status.verbose
}

async function invoke<T>(command: string, args?: InvokeArgs | Uint8Array | ArrayBuffer, options?: InvokeOptions): Promise<T> {
  if (!debugVerbose || command === "write_ui_debug_log") {
    return tauriInvoke<T>(command, args, options)
  }
  const started = performance.now()
  let succeeded = true
  try {
    return await tauriInvoke<T>(command, args, options)
  } catch (error) {
    succeeded = false
    throw error
  } finally {
    const elapsedMs = performance.now() - started
    if (elapsedMs >= SLOW_IPC_THRESHOLD_MS) {
      writeUiDebugLog(formatSlowIpcMessage(command, elapsedMs, succeeded), true)
    }
  }
}

/** Settings → About → Debug Log: whether it's written, and the days of the log being written. */
export async function getDebugLogStatus(): Promise<DebugLogStatus> {
  const status = !isTauri() ? standIns.debugLog : await invoke<DebugLogStatus>("debug_log_status")
  syncDebugLogFlags(status)
  return status
}

/** Turns the debug log off, on or to Advanced, and resolves to where it stands now. Rejects with the reason as a
 * string when the settings can't be saved. */
export async function saveDebugLogMode(mode: DebugLogMode): Promise<DebugLogStatus> {
  const status = !isTauri()
    ? standIns.saveDebugLogMode(mode)
    : await invoke<DebugLogStatus>("save_debug_log_mode", { mode })
  syncDebugLogFlags(status)
  return status
}

/** Saves whether detailed verbose traces and slow-IPC timings are written while debug logging is enabled. */
export async function saveDebugLogVerbose(verbose: boolean): Promise<DebugLogStatus> {
  const status = !isTauri()
    ? standIns.saveDebugLogVerbose(verbose)
    : await invoke<DebugLogStatus>("save_debug_log_verbose", { verbose })
  syncDebugLogFlags(status)
  return status
}

/** Writes a sanitized UI error or slow-IPC message to the core debug log under `Area::Ui` when active. */
export function writeUiDebugLog(message: string, verbose = false): void {
  if (!isTauri()) return
  if (verbose ? !debugVerbose : !debugWriting) return
  void invoke("write_ui_debug_log", { verbose, message }).catch(() => {})
}

/** Opens the latest debug log in the default text editor. Rejects with the reason as a string. */
export async function openDebugLog(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_debug_log")
}

/** Shows the latest debug log in its folder, or opens the folder when there's none yet. Rejects with Windows' reason. */
export async function showDebugLog(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("show_debug_log")
}

/** Returns the live sanitized debug log preview and full export size/line counts. */
export function previewDebugLogExport(options: DebugLogExportOptions): Promise<DebugLogExportPreview> {
  if (!isTauri()) return Promise.resolve(standIns.previewDebugLogExport(options))
  return invoke<DebugLogExportPreview>("preview_debug_log_export", { options })
}

/** Returns the complete sanitized debug log export text for clipboard copy. */
export function buildDebugLogExport(options: DebugLogExportOptions): Promise<string> {
  if (!isTauri()) return Promise.resolve(standIns.buildDebugLogExport(options))
  return invoke<string>("build_debug_log_export", { options })
}

/** Opens the native save dialog for exporting a sanitized debug log as `.log`/`.txt` or `.zip`. */
export async function chooseDebugLogExportDestination(
  title: string,
  fileName: string,
  format: DebugLogExportFormat,
  filterName: string,
): Promise<string | null> {
  if (!isTauri()) return null
  const extensions = format === "zip" ? ["zip"] : ["log", "txt"]
  return save({ title, defaultPath: fileName, filters: [{ name: filterName, extensions }] })
}

/** Writes the sanitized debug log export to `path` as plain `.log` or Deflate `.zip`. */
export function saveDebugLogExport(
  options: DebugLogExportOptions,
  format: DebugLogExportFormat,
  path: string,
): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("save_debug_log_export", { options, format, path })
}

/** Opens the download folder in File Explorer, making it if it isn't there yet. Rejects with Windows' reason. */
export async function openDownloadFolder(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_download_folder")
}

/** Asks where to save a backup, suggesting `fileName`. Resolves to its path, or null if the user cancelled. */
export async function chooseBackupDestination(title: string, fileName: string, filterName: string): Promise<string | null> {
  if (!isTauri()) return null
  return save({ title, defaultPath: fileName, filters: [{ name: filterName, extensions: ["zip"] }] })
}

/** Asks for a backup to restore. Resolves to its path, or null if the user cancelled. */
export async function pickBackup(title: string, filterName: string): Promise<string | null> {
  if (!isTauri()) return null
  return open({ title, multiple: false, directory: false, filters: [{ name: filterName, extensions: ["zip"] }] })
}

/** Saves the settings, presets, folder rules and history in a backup file. Rejects with a BackupError. */
export async function saveBackup(path: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("save_backup", { path })
}

/**
 * Replaces the settings, presets, folder rules and history with a backup's, after saving the current ones as an
 * automatic backup in the data folder, then restarts Tsundoku so everything reads what was restored. Rejects with a
 * BackupError, having changed nothing.
 */
export async function restoreBackup(path: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("restore_backup", { path })
  await relaunch()
}

/** The window starts hidden (tauri.conf.json); the UI shows it once its first frame is painted. */
export async function showMainWindow(): Promise<void> {
  if (!isTauri()) return
  await getCurrentWindow().show()
}

/** The title bar's Minimize: the window has no frame of its own (`title_bar.rs`). */
export async function minimizeWindow(): Promise<void> {
  if (!isTauri()) return
  await getCurrentWindow().minimize()
}

/** The title bar's Maximize, or Restore Down while the window is maximized. */
export async function toggleMaximizeWindow(): Promise<void> {
  if (!isTauri()) return
  await getCurrentWindow().toggleMaximize()
}

/** The title bar's Close: as Windows' own, it goes through `onCloseRequested`. */
export async function closeWindow(): Promise<void> {
  if (!isTauri()) return
  await getCurrentWindow().close()
}

/** Calls `handler` with whether the window is maximized, now and whenever its size changes. Never in a browser. */
export function onWindowMaximizedChanged(handler: (maximized: boolean) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  const window = getCurrentWindow()
  const tell = () => void window.isMaximized().then(handler)
  tell()
  return window.onResized(tell)
}

/** Calls `handler` with whether the window is in front, now and whenever that changes. Never in a browser. */
export function onWindowFocusChanged(handler: (focused: boolean) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  const window = getCurrentWindow()
  void window.isFocused().then(handler)
  return window.onFocusChanged(({ payload }) => handler(payload))
}

/** Lays the app's window that answers for the maximize button, so that Windows shows its Snap Layouts there, over the
 * UI's button at `place`. */
export async function placeMaximizeButton(place: ButtonPlace): Promise<void> {
  if (!isTauri()) return
  await invoke("place_maximize_button", { place })
}

/** Calls `handler` when the pointer comes onto the maximize button, presses it or leaves. */
export function onMaximizeButtonState(handler: (state: MaximizeButtonState) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<MaximizeButtonState>(MAXIMIZE_BUTTON_EVENT, (event) => handler(event.payload))
}

/** Whether the first-run setup is needed. In a browser, adding `?setup` to the address shows it. */
export function getToolsNeedSetup(): Promise<boolean> {
  if (!isTauri()) return Promise.resolve(addressHas("setup"))
  return invoke<boolean>("tools_need_setup")
}

/** The first-run setup's choices (where the tools go, their caches, the download folder) and whether they're still to
 * be made. In a browser, they are, with an installed copy's folders; `?setup&portable` shows a portable copy's. */
export function getFirstRunOptions(): Promise<FirstRunOptions> {
  if (!isTauri()) return Promise.resolve(standIns.firstRunOptions(addressHas("portable")))
  return invoke<FirstRunOptions>("first_run_options")
}

/** Saves the first-run choices, before the tools are set up. Rejects with a DownloadError. */
export async function saveFirstRunChoices(choices: FirstRunChoices): Promise<void> {
  if (!isTauri()) return
  await invoke("save_first_run_choices", { choices })
}

/** Every tool's status. The core runs each tool to read its version, so this takes a moment. */
export function getToolsOverview(): Promise<ToolsOverview> {
  if (!isTauri()) return Promise.resolve(standIns.toolsOverview)
  return invoke<ToolsOverview>("tools_overview")
}

/** Copies of the tools already on this PC, for the first-run setup. */
export function detectTools(): Promise<DetectedTool[]> {
  if (!isTauri()) return Promise.resolve(standIns.detectedTools)
  return invoke<DetectedTool[]>("detect_tools")
}

export function getToolDownloads(): Promise<ToolDownload[]> {
  if (!isTauri()) return Promise.resolve(standIns.toolDownloads)
  return invoke<ToolDownload[]>("tool_downloads")
}

/** Downloads the tool's official build as Tsundoku's own copy. Progress arrives through `onToolProgress`. */
export function installTool(id: ToolId): Promise<ToolStatus> {
  if (!isTauri()) return outsideTauri()
  return invoke<ToolStatus>("install_tool", { id })
}

/** Sets up a copy already on this PC. */
export function chooseToolCopy(id: ToolId, path: string): Promise<ToolStatus> {
  if (!isTauri()) return outsideTauri()
  return invoke<ToolStatus>("use_tool_copy", { id, path })
}

/** Stops the tool's install or update; the action then fails as cancelled. */
export async function cancelToolOperation(id: ToolId): Promise<void> {
  if (!isTauri()) return
  await invoke("cancel_tool_operation", { id })
}

export function updateYtDlp(): Promise<ToolStatus> {
  if (!isTauri()) return outsideTauri()
  return invoke<ToolStatus>("update_yt_dlp")
}

/**
 * Updates Tsundoku's own copy of gallery-dl to its latest release, downloading it only when it's newer, once nothing is
 * running it. Progress arrives through `onToolProgress`.
 */
export function updateGalleryDl(): Promise<ToolStatus> {
  if (!isTauri()) return outsideTauri()
  return invoke<ToolStatus>("update_gallery_dl")
}

/**
 * Settings → Tools' Update All: updates each of Tsundoku's own copies in turn, leaving the ones the user chose, and
 * says what it did to each. Progress arrives through `onToolProgress`.
 */
export function updateAllTools(): Promise<ToolUpdateOutcome[]> {
  if (!isTauri()) return outsideTauri()
  return invoke<ToolUpdateOutcome[]>("update_all_tools")
}

export function checkToolUpdate(id: ToolId): Promise<ToolUpdateCheck> {
  if (!isTauri()) return outsideTauri()
  return invoke<ToolUpdateCheck>("check_tool_update", { id })
}

export async function setYtDlpChannel(channel: UpdateChannel): Promise<void> {
  if (!isTauri()) return
  await invoke("set_yt_dlp_channel", { channel })
}

/** Where the tools keep their caches, from their next run on. Rejects with a DownloadError. */
export async function setToolCaches(caches: ToolCaches): Promise<void> {
  if (!isTauri()) return
  await invoke("set_tool_caches", { caches })
}

/** Asks for a program file. Resolves to its path, or null if the user cancelled. */
export async function pickProgram(title: string, filterName: string): Promise<string | null> {
  if (!isTauri()) return null
  return open({ title, multiple: false, directory: false, filters: [{ name: filterName, extensions: ["exe"] }] })
}

/**
 * What a link is, and whether it was downloaded before. Rejects with a PreviewError. Fetching another preview cancels
 * this one, which then rejects as cancelled.
 */
/** What a link is: one video or post, or what a channel, playlist or account holds. Rejects with a PreviewError. */
/** What a link is, read with `password` when it needs one (else the one the history keeps for it). Rejects with a
 * PreviewError, `passwordNeeded` when it needs a password, `wrong` when the one given didn't open it. */
export function fetchPreview(
  link: string,
  password: string | null = null,
  pendingId: number | null = null,
  onProgress: (progress: ListingProgress) => void = () => {},
  cookieSource: CookieSource | null = null,
): Promise<LinkPreview> {
  // `?folder=2000` gives a MEGA link that many files, `?listing=400` a listing that many items.
  if (!isTauri()) {
    return standIns.fetchPreview(link, password, addressNumber("folder"), addressNumber("listing"), cookieSource)
  }
  const channel = new Channel<ListingProgress>()
  channel.onmessage = onProgress
  return invoke<LinkPreview>("fetch_preview", {
    link,
    params: { password, pendingId, cookieSource },
    onProgress: channel,
  })
}

/** Fetches or returns cached human-readable quality options and raw stream IDs for `video` (`TSUN-113`). */
export function fetchVideoFormats(params: VideoFormatsParams): Promise<VideoFormats> {
  if (!isTauri()) return Promise.resolve(standIns.videoFormats(params))
  return invoke<VideoFormats>("video_formats", { params })
}

/** Cancels any in-flight `video_formats` lookup. */
export async function cancelVideoFormats(): Promise<void> {
  if (!isTauri()) return
  await invoke("cancel_video_formats")
}

/** Opens a Pending link's saved listing from disk without hitting the network, or null if not saved yet. */
export function openPendingListing(id: number): Promise<SavedPendingListing | null> {
  if (!isTauri()) return Promise.resolve(null)
  return invoke<SavedPendingListing | null>("open_pending_listing", { id })
}

/** Fetches the newest page of a Pending link's listing from the site and merges it on top of its saved listing. */
export function refreshPendingListing(
  id: number,
  link: string,
  onProgress: (progress: ListingProgress) => void = () => {},
  cookieSource: CookieSource | null = null,
): Promise<SavedPendingListing> {
  if (!isTauri()) return outsideTauri()
  const channel = new Channel<ListingProgress>()
  channel.onmessage = onProgress
  return invoke<SavedPendingListing>("refresh_pending_listing", {
    id,
    link,
    cookieSource,
    onProgress: channel,
  })
}

/** Persists the listing most recently shown on the preview card under a newly assigned Pending link ID. */
export async function attachPendingListing(id: number): Promise<void> {
  if (!isTauri()) return
  await invoke("attach_pending_listing", { id })
}

/** Saves manual picker ticks for a Pending link so they survive restarts. */
export async function savePendingListingTicks(id: number, ticks: SavedTicks): Promise<void> {
  if (!isTauri()) return
  await invoke("save_pending_listing_ticks", { id, ticks })
}

export async function cancelPreview(): Promise<void> {
  if (!isTauri()) return
  await invoke("cancel_preview")
}

/** A listing's site making its read wait (X's limit on how far an account is listed at a time): which site, and until
 * when, in milliseconds since 1970. The read goes on by itself then. */
export interface ListingPause {
  site: string
  until: number
}

/**
 * Reads the items after those a listing on the preview card has, as `read` says: the next ones (Load More), on until
 * enough new ones (Load New) or all the rest (Load All), calling `onItems` with each batch as it's read, and `onPause`
 * when the site makes the read wait, then with null once it reads on. Resolves once they're read; rejects with a
 * PreviewError, `cancelled` after `cancelLoadingMore` or once another preview starts. A batch may still arrive just
 * after.
 */
export async function loadMoreOfListing(
  more: ListingMore,
  read: MoreRead,
  onItems: (batch: MoreItems) => void,
  onPause: (pause: ListingPause | null) => void = () => {},
  pendingId: number | null = null,
  onProgress: (progress: ListingProgress) => void = () => {},
): Promise<void> {
  if (!isTauri()) return standIns.loadMoreOfListing(more, read, onItems, onPause, onProgress)
  const channel = new Channel<MoreEvent>()
  channel.onmessage = (event) => {
    if (event.kind === "items") onItems(event.batch)
    else if (event.kind === "progress") onProgress(event.progress)
    else onPause(event.kind === "paused" ? { site: event.site, until: event.until } : null)
  }
  await invoke("load_more_of_listing", { more, read, pendingId, onEvent: channel })
}

/**
 * How many items a listing on the preview card holds in all, when its first read didn't say and another read can (a
 * YouTube channel's videos), for Load All to say; null when no read can. Rejects with a PreviewError, `cancelled` once
 * the card closes or another preview starts.
 */
export function countListing(more: ListingMore, pendingId: number | null = null): Promise<number | null> {
  if (!isTauri()) return standIns.countListing(more)
  return invoke<number | null>("count_listing", { more, pendingId })
}

/** Stops Load More, Load New or Load All, keeping what was read. */
export async function cancelLoadingMore(): Promise<void> {
  if (!isTauri()) return standIns.cancelLoadingMore()
  await invoke("cancel_loading_more")
}

/** Whether a link is a channel, playlist or account, from its address alone, or null. */
export function listingKind(link: string): Promise<ListingKind | null> {
  if (!isTauri()) return Promise.resolve(standIns.listingKind(link))
  return invoke<ListingKind | null>("listing_kind", { link })
}

/** Opens a downloaded file in its default app. Rejects with a HistoryError. */
export async function openDownload(downloadId: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_download", { downloadId })
}

/** Opens File Explorer on a download's folder, with the file selected. Rejects with a HistoryError. */
export async function showDownloadInFolder(downloadId: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("show_download_in_folder", { downloadId })
}

export function onToolProgress(handler: (progress: ToolProgress) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<ToolProgress>(TOOL_PROGRESS_EVENT, (event) => handler(event.payload))
}

export function onToolsChanged(handler: () => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen(TOOLS_CHANGED_EVENT, () => handler())
}

/** The presets, the default and the download folder. */
export function getPresetsOverview(): Promise<PresetsOverview> {
  if (!isTauri()) return Promise.resolve(standIns.presetsOverview)
  return invoke<PresetsOverview>("presets_overview")
}

/** Saves a preset, replacing the one with its ID. Rejects with a PresetError. */
export function savePreset(preset: Preset): Promise<PresetsOverview> {
  if (!isTauri()) return outsideTauri()
  return invoke<PresetsOverview>("save_preset", { preset })
}

/** Adds a copy of a preset after it, under `name`, and resolves to the copy. */
export function duplicatePreset(id: string, name: string): Promise<Preset> {
  if (!isTauri()) return outsideTauri()
  return invoke<Preset>("duplicate_preset", { id, name })
}

/** Adds a preset at the end of the list, set up as Best Video ships. */
export function addPreset(name: string): Promise<Preset> {
  if (!isTauri()) return outsideTauri()
  return invoke<Preset>("add_preset", { name })
}

/** Saves a new custom preset drafted from the quality picker modal (`TSUN-113`). */
export function createCustomPreset(preset: Preset): Promise<Preset> {
  if (!isTauri()) return Promise.resolve(standIns.createCustomPreset(preset))
  return invoke<Preset>("create_custom_preset", { preset })
}

/** Moves a preset to `index` in the list; the default stays first. */
export function movePreset(id: string, index: number): Promise<PresetsOverview> {
  if (!isTauri()) return outsideTauri()
  return invoke<PresetsOverview>("move_preset", { id, index })
}

export function deletePreset(id: string): Promise<PresetsOverview> {
  if (!isTauri()) return outsideTauri()
  return invoke<PresetsOverview>("delete_preset", { id })
}

/** Puts a built-in preset back as it ships. */
export function resetPreset(id: string): Promise<PresetsOverview> {
  if (!isTauri()) return outsideTauri()
  return invoke<PresetsOverview>("reset_preset", { id })
}

export function setDefaultPreset(id: string): Promise<PresetsOverview> {
  if (!isTauri()) return outsideTauri()
  return invoke<PresetsOverview>("set_default_preset", { id })
}

/** The yt-dlp arguments a preset gives. Rejects with a PresetError when its extra arguments can't be used. */
export function getPresetArguments(preset: Preset): Promise<string[]> {
  if (!isTauri()) return Promise.resolve(preset.output.kind === "ask" ? [] : standIns.presetArguments)
  return invoke<string[]>("preset_arguments", { preset })
}

export function getQueueItems(): Promise<QueueItem[]> {
  // `?empty` shows an empty queue, `?queue=400` a long list.
  if (!isTauri()) {
    if (addressHas("empty")) return Promise.resolve([])
    const count = addressNumber("queue")
    return Promise.resolve(count ? manyQueueStandIns(count) : [...standIns.queueItems])
  }
  return invoke<QueueItem[]>("queue_items")
}

/** Adds a video to the download queue. Rejects with a DownloadError. */
export function addToQueue(
  video: VideoInfo,
  presetId: string,
  overwrite: boolean,
  folder: string | null = null,
  ruleId: string | null = null,
  password: string | null = null,
  packageId: number | null = null,
  cookieSource: CookieSource | null = null,
  quality: QualitySelection | null = null,
  mirrors: MirrorEntry[] = [],
  clipRange: ClipRange | null = null,
  exactCut = false,
): Promise<QueueItem> {
  if (!isTauri()) {
    return Promise.resolve(
      standInPackageActions.addToQueue(
        video,
        presetId,
        overwrite,
        folder,
        ruleId,
        packageId,
        cookieSource,
        quality,
        clipRange,
        exactCut,
      ),
    )
  }
  return invoke<QueueItem>("add_to_queue", {
    video,
    presetId,
    overwrite,
    options: {
      folder,
      ruleId,
      password,
      packageId,
      cookieSource,
      quality: quality ?? undefined,
      mirrors,
      clipRange: clipRange ?? undefined,
      exactCut,
    },
  })
}

/** Adds a post of images, with the files its `postFiles` tick (all of them when it lists none), into the folder the
 * rules give it. Rejects with a DownloadError, `nothingPicked` when every file is unticked. */
export function addPostToQueue(
  video: VideoInfo,
  folder: string | null = null,
  ruleId: string | null = null,
  password: string | null = null,
  packageId: number | null = null,
  cookieSource: CookieSource | null = null,
  mirrors: MirrorEntry[] = [],
): Promise<QueueItem> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.addToQueue(video, "best-video", false, folder, ruleId, packageId, cookieSource))
  return invoke<QueueItem>("add_post_to_queue", {
    video,
    options: { folder, ruleId, password, packageId, cookieSource, mirrors },
  })
}

/** Saves a download that isn't running in a folder picked for it, or back in the usual one (`null`). A stopped one
 * starts over, since its partial files are in the old folder. */
export function setQueueFolder(id: number, folder: string | null): Promise<QueueItem> {
  if (!isTauri()) return outsideTauri()
  return invoke<QueueItem>("set_queue_folder", { id, folder })
}

/** Renames a download's single file stem or multi-file folder across all states. Rejects with a DownloadError. */
/** Renames a download; with `followRules`, one that followed the defaults also moves to its new name's rule's folder
 * (`queueRenameMove`). */
export function renameQueueItem(id: number, name: string, followRules = false): Promise<QueueItem> {
  if (!isTauri()) return Promise.resolve(standIns.renameQueueItem(id, name))
  return invoke<QueueItem>("rename_queue_item", { id, name, followRules })
}

/** Where renaming a download to `name` would move it, or `null` when it stays where it is. */
export function queueRenameMove(id: number, name: string): Promise<RenameMove | null> {
  if (!isTauri()) return Promise.resolve(standIns.renameMove(name))
  return invoke<RenameMove | null>("queue_rename_move", { id, name })
}

/** The files of a post its downloads left out, by number, or null when they left none out (or there were none). */
export function getLeftOutFiles(video: VideoInfo): Promise<number[] | null> {
  if (!isTauri()) return Promise.resolve(standIns.leftOutFiles(video))
  return invoke<number[] | null>("left_out_files", { video })
}

/** The files of a shared folder its downloads didn't take, by their place in its list, or null when they took them
 * all (or there were none). */
export function getLeftOutSharedFiles(video: VideoInfo): Promise<number[] | null> {
  if (!isTauri()) return Promise.resolve(standIns.leftOutSharedFiles(video))
  return invoke<number[] | null>("left_out_shared_files", { video })
}

/** Adds the items picked from a channel, playlist or account (`source`, which the Queue shows them together under),
 * each as its own download, and answers how many were added. Rejects with a DownloadError once every other one is
 * in. */
export function addManyToQueue(
  picks: QueuePick[],
  source: QueueSource | null,
  packageId: number | null = null,
): Promise<number> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.addManyToQueue(picks, source, packageId))
  return invoke<number>("add_many_to_queue", { picks, source, packageId })
}

/** Active packages (in Pending or Downloads) and inactive past packages, newest first. */
export function getPackages(): Promise<PackagesOverview> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.overview())
  return invoke<PackagesOverview>("packages_overview")
}

/** Creates a new named package or resurrects a matching inactive one. */
export function createPackage(
  name: string,
  baseFolder: string,
  subfolderByName: boolean,
  resurrectId: number | null = null,
): Promise<Package> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.create(name, baseFolder, subfolderByName, resurrectId))
  return invoke<Package>("create_package", { name, baseFolder, subfolderByName, resurrectId })
}

/** Updates an existing package, optionally moving already-finished files on disk. */
export function editPackage(
  id: number,
  name: string,
  baseFolder: string,
  subfolderByName: boolean,
  moveDoneFiles: boolean,
): Promise<PackageEditSummary> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.edit(id, name, baseFolder, subfolderByName, moveDoneFiles))
  return invoke<PackageEditSummary>("edit_package", { id, name, baseFolder, subfolderByName, moveDoneFiles })
}

/** Detaches all items in Pending and Downloads from `id` without deleting items or downloaded files. */
export async function dissolvePackage(id: number): Promise<void> {
  if (!isTauri()) {
    standInPackageActions.dissolve(id)
    return
  }
  await invoke("dissolve_package", { id })
}

/** Assigns or removes a package on eligible pending links in `ids`. */
export function setPendingPackages(ids: number[], packageId: number | null): Promise<number> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.setPendingPackages(ids, packageId))
  return invoke<number>("set_pending_packages", { ids, packageId })
}

/** Assigns or removes a package on eligible queue items in `ids`. */
export function setQueuePackages(ids: number[], packageId: number | null): Promise<number> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.setQueuePackages(ids, packageId))
  return invoke<number>("set_queue_packages", { ids, packageId })
}

/** Opens the package's resolved folder in File Explorer (creating it if needed). */
export async function openPackageFolder(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_package_folder", { id })
}

export function onPackagesChanged(handler: (overview: PackagesOverview) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(subscribeStandInPackages(handler))
  return listen<PackagesOverview>(PACKAGES_CHANGED_EVENT, (event) => handler(event.payload))
}

/** The folder rules, in the order they're tried. */
export function getFolderRules(): Promise<FolderRule[]> {
  if (!isTauri()) return Promise.resolve(standIns.folderRules)
  return invoke<FolderRule[]>("folder_rules")
}

/** Settings → File Types, in their order. */
export function getFileTypes(): Promise<FileType[]> {
  if (!isTauri()) return Promise.resolve([...DEFAULT_FILE_TYPES])
  return invoke<FileType[]>("file_types")
}

/** Replaces every file type, and resolves to them as saved: tidied, new ones with their ID. Rejects with a
 * FileTypeError for a type without a name. */
export function saveFileTypes(types: FileType[]): Promise<FileType[]> {
  if (!isTauri()) return Promise.resolve(types)
  return invoke<FileType[]>("save_file_types", { types })
}

/** Puts the file types every install starts with back, and resolves to them. */
export function resetFileTypes(): Promise<FileType[]> {
  if (!isTauri()) return Promise.resolve([...DEFAULT_FILE_TYPES])
  return invoke<FileType[]>("reset_file_types")
}

/** Replaces every folder rule, and resolves to them as saved. Rejects with a RuleError for a rule without a folder
 * or with an empty condition. */
export function saveFolderRules(rules: FolderRule[]): Promise<FolderRule[]> {
  if (!isTauri()) {
    try {
      return Promise.resolve(standIns.saveFolderRules(rules))
    } catch (caught) {
      return Promise.reject(caught)
    }
  }
  return invoke<FolderRule[]>("save_folder_rules", { rules })
}

/** Built-in Skip from Clipboard and Leave to Browser rules. */
export function getSkipRules(): Promise<SkipRules> {
  if (!isTauri()) return Promise.resolve(standIns.getSkipRules())
  return invoke<SkipRules>("skip_rules")
}

/** Saves the built-in Skip from Clipboard and Leave to Browser rules. Rejects with a RuleError when a condition is
 * empty, a regex pattern is invalid, or a size can't be read. */
export function saveSkipRules(skipRules: SkipRules): Promise<SkipRules> {
  if (!isTauri()) {
    try {
      return Promise.resolve(standIns.saveSkipRules(skipRules))
    } catch (caught) {
      return Promise.reject(caught)
    }
  }
  return invoke<SkipRules>("save_skip_rules", { rules: skipRules })
}

/** Whether the built-in Skip from Clipboard rule ignores this link when copied automatically. */
export function getRuleSkipClipboard(link: string): Promise<boolean> {
  if (!isTauri()) return Promise.resolve(standIns.ruleSkipClipboard(link))
  return invoke<boolean>("rule_skip_clipboard", { link })
}

/** Read-only **Explain Rule Match** evaluation across Pending, Downloads, History, Torrents, and Seen in the Browser. */
export function explainRuleMatch(target: ExplainTarget): Promise<RuleExplanation> {
  if (!isTauri()) return Promise.resolve(standIns.explainRuleMatch(target))
  return invoke<RuleExplanation>("explain_rule_match", { target })
}

/** Where a download would go and what decided it: with a preset for a video, none for a post. */
export function getDownloadDestination(
  video: VideoInfo,
  presetId: string | null,
  ruleId: string | null = null,
): Promise<Destination> {
  if (!isTauri()) return Promise.resolve(standIns.destination(video, ruleId))
  return invoke<Destination>("download_destination", { video, presetId, ruleId })
}

/** Resolves destinations for several downloads in one IPC call, preserving order. */
export function getDownloadDestinations(queries: readonly DestinationQuery[]): Promise<Destination[]> {
  if (queries.length === 0) return Promise.resolve([])
  if (!isTauri()) return Promise.resolve(queries.map((query) => standIns.destination(query.video, query.ruleId)))
  return invoke<Destination[]>("download_destinations", { queries })
}

/** The preset a rule picks for a video, and which rule: null when no rule picks one, and for a post or a file host's
 * files. */
export function getRulePreset(video: VideoInfo, ruleId: string | null = null): Promise<RulePreset | null> {
  if (!isTauri()) return Promise.resolve(standIns.rulePreset(video, ruleId))
  return invoke<RulePreset | null>("rule_preset", { video, ruleId })
}

/** Resolves rule-picked presets for several videos in one IPC call, preserving order. */
export function getRulePresets(queries: readonly RulePresetQuery[]): Promise<(RulePreset | null)[]> {
  if (queries.length === 0) return Promise.resolve([])
  if (!isTauri()) return Promise.resolve(queries.map((query) => standIns.rulePreset(query.video, query.ruleId)))
  return invoke<(RulePreset | null)[]>("rule_presets", { queries })
}

/** Whether a rule makes copied and sent links of a video start once read, and which rule: null when Settings' Download
 * Right Away decides. `presetId` is the preset it would start with, none for a post or a file host's files. */
export function getRuleRightAway(video: VideoInfo, presetId: string | null): Promise<RightAwayRule | null> {
  if (!isTauri()) return Promise.resolve(standIns.ruleRightAway(video))
  return invoke<RightAwayRule | null>("rule_download_right_away", { video, presetId })
}

/** Whether a rule overrides Settings → Browser → Take Browser Downloads, and which rule: null when Settings decides. */
export function getRuleTakeBrowser(video: VideoInfo, presetId: string | null): Promise<TakeBrowserRule | null> {
  if (!isTauri()) return Promise.resolve(standIns.ruleTakeBrowser(video))
  return invoke<TakeBrowserRule | null>("rule_take_browser", { video, presetId })
}

/** Which rule picks the browser cookie source for a video, the one picked for it (`ruleId`) first, or null. */
export function getRuleCookiesFrom(
  video: VideoInfo,
  presetId: string | null,
  ruleId: string | null = null,
): Promise<CookiesFromRule | null> {
  if (!isTauri()) return Promise.resolve(standIns.ruleCookiesFrom(video, ruleId))
  return invoke<CookiesFromRule | null>("rule_cookies_from", { video, presetId, ruleId })
}

/** Whether a rule unpacks a video's archives, and where, and which rule, `ruleId`'s first when one was picked for
 * it: null when Settings → Archives decides. `presetId` is the preset it would start with, none for a post or a file
 * host's files. */
export function getRuleUnpacking(
  video: VideoInfo,
  presetId: string | null,
  ruleId: string | null = null,
): Promise<UnpackingRule | null> {
  if (!isTauri()) return Promise.resolve(standIns.ruleUnpacking(video, ruleId))
  return invoke<UnpackingRule | null>("rule_unpacking", { video, presetId, ruleId })
}

/** Whether a rule overrides Settings → Archives → Inspect Remote ZIP Contents for matching direct `.zip` links. */
export function getRuleInspectRemoteZip(
  video: VideoInfo,
  presetId: string | null,
  ruleId: string | null = null,
): Promise<InspectRemoteZipRule | null> {
  if (!isTauri()) return Promise.resolve(standIns.ruleInspectRemoteZip(video, ruleId))
  return invoke<InspectRemoteZipRule | null>("rule_inspect_remote_zip", { video, presetId, ruleId })
}

/** Inspects a direct HTTP `.zip` link's Central Directory on demand via HTTP `Range` requests (`TSUN-130`). */
export function inspectRemoteZip(
  video: VideoInfo,
  cookieSource: CookieSource | null = null,
): Promise<RemoteZipInspectOutcome> {
  if (!isTauri()) return standIns.inspectRemoteZip(video)
  return invoke<RemoteZipInspectOutcome>("inspect_remote_zip", { video, cookieSource })
}

/** Inspects a Ready direct HTTP `.zip` Pending link via HTTP `Range` requests and updates it in SQLite (`TSUN-130`). */
export function inspectPendingRemoteZip(id: number): Promise<RemoteZipInspectOutcome> {
  if (!isTauri()) return standIns.inspectPendingRemoteZip(id)
  return invoke<RemoteZipInspectOutcome>("inspect_pending_remote_zip", { id })
}

/** What the rules see of a read link (each condition's values, the size) and what they make of it besides the folder
 * and the rest: the automatic rules that match, and its file name. `presetId` is the preset it would start with, none
 * for a post or a file host's files; `ruleId` the rule picked for it, if any. For Rules' Test a Link. */
export function getRuleTrial(video: VideoInfo, presetId: string | null, ruleId: string | null = null): Promise<RuleTrial> {
  if (!isTauri()) return Promise.resolve(standIns.ruleTrial(video, presetId))
  return invoke<RuleTrial>("rule_trial", { video, presetId, ruleId })
}

/** Where downloads go when no folder is chosen: a Tsundoku folder in Downloads. */
export function getDefaultDownloadFolder(): Promise<string> {
  if (!isTauri()) return Promise.resolve(standIns.defaultDownloadFolder)
  return invoke<string>("default_download_folder")
}

/** Stops a running download, keeping its partial files, or holds a waiting one. */
export async function stopDownload(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("stop_download", { id })
}

export async function resumeDownload(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("resume_download", { id })
}

export async function retryDownload(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("retry_download", { id })
}

/** Switches a queue item to another known mirror URL, clearing partial files and requeuing it. */
export function switchQueueMirror(id: number, mirrorUrl: string): Promise<QueueItem> {
  if (!isTauri()) return Promise.resolve(standIns.switchQueueMirror(id, mirrorUrl))
  return invoke<QueueItem>("switch_queue_mirror", { id, mirrorUrl })
}

/** Switches a queue item to its next highest-ranked untried or ready alternate mirror. */
export function tryNextQueueMirror(id: number): Promise<QueueItem> {
  if (!isTauri()) return Promise.resolve(standIns.tryNextQueueMirror(id))
  return invoke<QueueItem>("try_next_queue_mirror", { id })
}

/** Verifies and swaps a paused or failed single-file download's URL while keeping partial bytes on disk. */
export function relinkDownload(id: number, options: RelinkOptions): Promise<QueueItem> {
  if (!isTauri()) return standIns.relinkDownload(id, options)
  return invoke<QueueItem>("relink_download", { id, options })
}

export function onMirrorFolded(handler: (folded: FoldedMirror) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<FoldedMirror>(MIRROR_FOLDED_EVENT, (event) => handler(event.payload))
}

/** Try Now: starts a download that waits to try again, or for its site, as soon as there's room. */
export async function tryDownloadNow(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("try_download_now", { id })
}

/** Enter Password, for a download that waits for one: it starts with it. Rejects with a DownloadError. */
export async function enterDownloadPassword(id: number, password: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("enter_download_password", { id, password })
}

/** A password for an archive a failed download brought, which none of the passwords Tsundoku knows opened: it's tried
 * with them, and the download retries, which only unpacks. Rejects with a DownloadError. */
export async function enterArchivePassword(id: number, password: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("enter_archive_password", { id, password })
}

/** How many passwords used before are kept (Settings → Passwords), never the passwords themselves. In a browser,
 * `?pastPasswords=3` shows that many. */
export function getPastPasswordCount(): Promise<number> {
  if (!isTauri()) return Promise.resolve(addressNumber("pastPasswords") ?? 0)
  return invoke<number>("past_password_count")
}

/** Forget Past Passwords: forgets every password used before. Rejects with a DownloadError. */
export async function forgetPastPasswords(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("forget_past_passwords")
}

/** Open Check: shows the check a download waits for (a site's check that you're a person) in Tsundoku's check window,
 * where the person passes it and starts the download on the site's page. */
export async function openCheckWindow(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_check_window", { id })
}

/** Removes a download that isn't done, with its partial files. */
export async function cancelDownload(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("cancel_download", { id })
}

/** Pause All: stops every running download, keeping its partial files, and holds every waiting one. */
export async function stopAllDownloads(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("stop_all_downloads")
}

export async function resumeAllDownloads(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("resume_all_downloads")
}

export async function retryFailedDownloads(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("retry_failed_downloads")
}

/** Pause All for some downloads only: those under one source's heading in the Queue. */
export async function stopTheseDownloads(ids: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("stop_these_downloads", { ids })
}

/** Resume All for the downloads under one source's heading. */
export async function resumeTheseDownloads(ids: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("resume_these_downloads", { ids })
}

/** Retry Failed for the downloads under one source's heading. */
export async function retryTheseDownloads(ids: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("retry_these_downloads", { ids })
}

/** Cancel for each of the downloads under one source's heading that isn't done, deleting their partial files. */
export async function cancelTheseDownloads(ids: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("cancel_these_downloads", { ids })
}

/** Clear Finished for the downloads under one source's heading, answering how many: restoreClearedDownloads puts
 * them back. */
export function clearTheseDownloads(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("clear_these_downloads", { ids })
}

/** Moves a waiting download to the front of the line, so it starts before the others waiting. */
export async function downloadNext(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("download_next", { id })
}

/** Removes the finished downloads and answers how many, which restoreClearedDownloads puts back. */
export function clearFinishedDownloads(): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("clear_finished_downloads")
}

/** Removes one finished download, which restoreClearedDownloads puts back. The history keeps it. */
export async function removeFinishedDownload(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("remove_finished_download", { id })
}

/** Undo for the last Clear Finished, or the last finished download removed: its downloads go back where they were, unless the queue has their video again. */
export async function restoreClearedDownloads(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("restore_cleared_downloads")
}

/** Opens a download's log in the default text editor. Rejects with a DownloadError. */
export async function openDownloadLog(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_download_log", { id })
}

/**
 * What a bug report about a failed download needs, as plain text with the user's name blanked out: the versions, the
 * link, the error as the row shows it and the end of its log. Takes a moment. Rejects with a DownloadError.
 */
export function getDownloadDetails(id: number, shownError: ShownError): Promise<string> {
  if (!isTauri()) return outsideTauri()
  return invoke<string>("download_details", { id, shownError })
}

export function onQueueChanged(handler: (items: QueueItem[]) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(subscribeStandInQueue(handler))
  return listen<QueueItem[]>(QUEUE_CHANGED_EVENT, (event) => handler(event.payload))
}

/** Links waiting to be started, oldest first. */
export function getPendingLinks(): Promise<PendingLink[]> {
  // `?empty` shows an empty Pending, `?pending=400` a long list.
  if (!isTauri()) {
    if (addressHas("empty")) return Promise.resolve([])
    const count = addressNumber("pending")
    return Promise.resolve(count ? manyPendingStandIns(count) : [...standIns.pendingLinks])
  }
  return invoke<PendingLink[]>("pending_links")
}

/** The links in typed or dropped text, each once, so one link can be told from several, and its magnet links, which go
 * to the torrents. */
export function linksInText(text: string): Promise<FoundLinks> {
  if (!isTauri()) return Promise.resolve(standIns.linksInText(text))
  return invoke<FoundLinks>("links_in_text", { text })
}

/**
 * The links in text that came off the clipboard without being read first (Paste Link, Ctrl+V outside a text field),
 * each once: those written with http:// or https://, or the text's one word when it looks like a link without them,
 * and its magnet links.
 */
export function linksInCopy(text: string): Promise<FoundLinks> {
  if (!isTauri()) return Promise.resolve(standIns.linksInCopy(text))
  return invoke<FoundLinks>("links_in_copy", { text })
}

/** Whether a dropped file can be read, and as what (a file of links, or a .torrent file), from its name and size,
 * before it's read. Rejects with a LinkFileError. */
export function checkLinkFile(name: string, size: number): Promise<LinkFileKind> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.checkLinkFile(name, size))
  return invoke<LinkFileKind>("check_link_file", { name, size })
}

/** A file's name as a request header takes it: JSON with every character past ASCII escaped, since a header value is
 * ASCII. */
function fileNameHeader(name: string): Record<string, string> {
  const asciiName = JSON.stringify(name).replace(
    /[\u0080-￿]/g,
    (character) => `\\u${character.charCodeAt(0).toString(16).padStart(4, "0")}`,
  )
  return { "tsundoku-file-name": asciiName }
}

/** The links and magnet links in a dropped file, read by the core from its bytes. Rejects with a LinkFileError. */
export function linksInLinkFile(name: string, bytes: Uint8Array): Promise<FoundLinks> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.linksInLinkFile(name, bytes))
  return invoke<FoundLinks>("links_in_link_file", bytes, { headers: fileNameHeader(name) })
}

/** The links and magnet links in a file chosen on this PC, read by the core. Rejects with a LinkFileError. */
export function linksInFileAt(path: string): Promise<FoundLinks> {
  if (!isTauri()) return outsideTauri()
  return invoke<FoundLinks>("links_in_file_at", { path })
}

/** Files of links to choose on this PC, several at once. None when the dialog is cancelled, and in a browser. */
export async function pickLinkFiles(title: string, filterName: string, extensions: string[]): Promise<string[]> {
  if (!isTauri()) return []
  return (await open({ title, multiple: true, directory: false, filters: [{ name: filterName, extensions }] })) ?? []
}

/** The text on the clipboard, or null when it holds none. In a browser, the browser's clipboard. */
export async function clipboardText(): Promise<string | null> {
  if (!isTauri()) return navigator.clipboard.readText().catch(() => null)
  return invoke<string | null>("clipboard_text")
}

/** Adds the links read from dropped files: they're checked as copied links are, and those with nothing to download
 * leave once read. Rejects with a DownloadError. */
export function addPendingLinksFromFiles(links: string[]): Promise<AddedLinks> {
  if (!isTauri()) return outsideTauri()
  return invoke<AddedLinks>("add_pending_links_from_files", { links })
}

/** Adds links to the pending ones, which are then read one at a time. Rejects with a DownloadError. */
export function addPendingLinks(links: string[], packageId: number | null = null): Promise<AddedLinks> {
  if (!isTauri()) return Promise.resolve(standIns.addPendingLinks(links, packageId))
  return invoke<AddedLinks>("add_pending_links", { links, packageId })
}

/** Removes links and answers how many, which restoreRemovedPendingLinks puts back. */
export function removePendingLinks(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("remove_pending_links", { ids })
}

/** Undo for the last removal: its links go back as they were, unless they're here again by another way. */
export async function restoreRemovedPendingLinks(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("restore_removed_pending_links")
}

/** Number of remembered removed links stored in `removed_links` (`TSUN-114`). */
export function getRemovedLinksCount(): Promise<number> {
  if (!isTauri()) return Promise.resolve(standIns.removedLinksCount())
  return invoke<number>("removed_links_count")
}

/** Clears remembered removed links so re-adds no longer land under Removed Before (`TSUN-114`). */
export function clearRemovedLinks(): Promise<number> {
  if (!isTauri()) return Promise.resolve(standIns.clearRemovedLinks())
  return invoke<number>("clear_removed_links")
}

/** Reads a link that couldn't be read again, after a fix such as signing in. */
export async function readPendingLinkAgain(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("read_pending_link_again", { id })
}

/** Switches a Pending link to another known mirror URL and re-reads it. */
export async function switchPendingMirror(id: number, mirrorUrl: string): Promise<void> {
  if (!isTauri()) {
    standIns.switchPendingMirror(id, mirrorUrl)
    return
  }
  await invoke("switch_pending_mirror", { id, mirrorUrl })
}

/** Switches a Pending link to its next highest-ranked untried or ready alternate mirror and re-reads it. */
export async function tryNextPendingMirror(id: number): Promise<void> {
  if (!isTauri()) {
    standIns.tryNextPendingMirror(id)
    return
  }
  await invoke("try_next_pending_mirror", { id })
}

/** A listing's picker downloaded what was ticked (`picked`) and left `skipped` unticked: the listing, by its page,
 * keeps them skipped for its picker's next time, and the source watching it skips those still new. Rejects with a
 * PreviewError. */
export async function skipListingItems(
  listing: string,
  skipped: ItemKey[],
  picked: ItemKey[],
  cookieSource: CookieSource | null = null,
): Promise<void> {
  if (!isTauri()) return
  await invoke("skip_listing_items", { listing, skipped, picked, cookieSource })
}

/** A channel, playlist or account added in the window: it waits in Pending's Needs Attention to be picked from (one
 * waiting already is kept), and resolves to its ID there. Rejects with a DownloadError. */
export function addLinkToPick(link: string, cookieSource: CookieSource | null = null): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("add_link_to_pick", { link, cookieSource })
}

/** Sets a Pending link's unified cookie source override (`null` follows Rules / Settings), dropping cached listings. */
export async function setPendingCookieSource(id: number, cookieSource: CookieSource | null): Promise<void> {
  if (!isTauri()) {
    standIns.setPendingCookieSource(id, cookieSource)
    return
  }
  await invoke("set_pending_cookie_source", { id, cookieSource })
}

/** A pending link that lists several items was dealt with in the preview card's picker (items picked from it joined
 * the queue, or it's watched now): it leaves Pending. Rejects with a DownloadError. */
export async function pendingLinkPicked(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("pending_link_picked", { id })
}

/** Unlock, for a pending link that needs a password: it's read again with it. Rejects with a DownloadError. */
export async function unlockPendingLink(id: number, password: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("unlock_pending_link", { id, password })
}

/** Picks which files of a read post one link downloads, by their number in the post. Rejects with a DownloadError. */
export async function setPendingPostFiles(id: number, picked: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("set_pending_post_files", { id, picked })
}

/** Picks which files of a read shared folder one link downloads, by their place in its list, from 0. Rejects with a
 * DownloadError. */
export async function setPendingSharedFiles(id: number, picked: number[]): Promise<void> {
  if (!isTauri()) {
    standIns.setPendingSharedFiles(id, picked)
    return
  }
  await invoke("set_pending_shared_files", { id, picked })
}

/** Picks one link's preset, or null for the one picked for them all. */
/** Picks one pending link's folder, or `null` for the one the rules give. */
export async function setPendingFolder(id: number, folder: string | null): Promise<void> {
  if (!isTauri()) {
    standIns.setPendingFolder(id, folder)
    return
  }
  await invoke("set_pending_folder", { id, folder })
}

/** Picks the rule that decides first what it sets for one link (its folder, preset and file name), or null for the
 * matching rules. */
export async function setPendingRule(id: number, ruleId: string | null): Promise<void> {
  if (!isTauri()) {
    standIns.setPendingRule(id, ruleId)
    return
  }
  await invoke("set_pending_rule", { id, ruleId })
}

export async function setPendingPreset(id: number, presetId: string | null): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("set_pending_preset", { id, presetId })
}

/** Renames a pending link's file stem or folder before starting. Rejects with a DownloadError. */
export async function renamePendingLink(id: number, name: string): Promise<void> {
  if (!isTauri()) {
    standIns.renamePendingLink(id, name)
    return
  }
  await invoke("rename_pending_link", { id, name })
}

/** Queues background initial-page pre-fetching for Pending Needs Attention profiles. Returns how many were queued. */
export async function prefetchPendingLinks(ids: number[], forceRefresh = false): Promise<number> {
  if (!isTauri()) return standIns.prefetchPendingLinks(ids, forceRefresh)
  return invoke<number>("prefetch_pending_links", { ids, forceRefresh })
}

/** Cancels queued or active background pre-fetching for Pending profiles. */
export async function cancelPendingPrefetch(ids: number[]): Promise<void> {
  if (!isTauri()) {
    standIns.cancelPendingPrefetch(ids)
    return
  }
  await invoke("cancel_pending_prefetch", { ids })
}

/** Picks one folder for every eligible pending link in `ids`, or `null` for the one the rules give. */
export async function setPendingFolders(ids: number[], folder: string | null): Promise<void> {
  if (!isTauri()) {
    standIns.setPendingFolders(ids, folder)
    return
  }
  await invoke("set_pending_folders", { ids, folder })
}

/** Picks one rule for every eligible pending link in `ids`, or `null` for the matching rules. */
export async function setPendingRules(ids: number[], ruleId: string | null): Promise<void> {
  if (!isTauri()) {
    standIns.setPendingRules(ids, ruleId)
    return
  }
  await invoke("set_pending_rules", { ids, ruleId })
}

/** Picks one preset for every eligible pending video link in `ids`, or `null` for the matching rules or Videos Start As. */
export async function setPendingPresets(ids: number[], presetId: string | null): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("set_pending_presets", { ids, presetId })
}

/**
 * Starts links: those read join the queue with their own preset or `presetId`, the others once they're read. A video
 * downloaded before with the same preset replaces its file, so ask first. Rejects with a DownloadError.
 */
export async function startPendingLinks(ids: number[], presetId: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("start_pending_links", { ids, presetId })
}

/** Starts one ready video link using a one-off `QualitySelection` (`TSUN-113`). */
export async function startPendingLinkWithQuality(
  id: number,
  presetId: string,
  quality: QualitySelection,
): Promise<void> {
  if (!isTauri()) return Promise.resolve(standInPackageActions.startPendingLinkWithQuality(id, presetId, quality))
  await invoke("start_pending_link_with_quality", { id, presetId, quality })
}

/** Every torrent, oldest first. */
export function getTorrents(): Promise<Torrent[]> {
  // `?empty` shows an empty Torrents view, `?torrents=400` a long list.
  if (!isTauri()) {
    if (addressHas("empty")) return Promise.resolve([])
    const count = addressNumber("torrents")
    return Promise.resolve(count ? manyTorrentStandIns(count) : [...standIns.torrents])
  }
  return invoke<Torrent[]>("torrents")
}

/** Adds magnet links to the torrents, which read their file lists at once. Rejects with a DownloadError. */
export function addTorrentLinks(links: string[]): Promise<AddedTorrents> {
  if (!isTauri()) return outsideTauri()
  return invoke<AddedTorrents>("add_torrent_links", { links })
}

/** Fetches web links to .torrent files: those that are torrents are added as dropped .torrent files are, and the
 * others are answered, to go on as web links. Rejects with a DownloadError. */
export function addTorrentWebLinks(links: string[]): Promise<FetchedTorrentLinks> {
  if (!isTauri()) return Promise.resolve(standIns.addTorrentWebLinks(links))
  return invoke<FetchedTorrentLinks>("add_torrent_web_links", { links })
}

/** Adds a dropped .torrent file to the torrents, read by the core from its bytes without the network. Rejects with a
 * DownloadError. */
export function addTorrentFile(name: string, bytes: Uint8Array): Promise<AddedTorrents> {
  if (!isTauri()) return outsideTauri()
  return invoke<AddedTorrents>("add_torrent_file", bytes, { headers: fileNameHeader(name) })
}

/** Removes torrents and answers how many, which restoreRemovedTorrents puts back; with `deleteFiles`, what they
 * downloaded is deleted too, once it is, and nothing can put them back. Rejects with a DownloadError. */
export function removeTorrents(ids: number[], deleteFiles = false): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("remove_torrents", { ids, deleteFiles })
}

/** What the details panel shows of a torrent: its files' progress, its peers and its trackers' answers. Rejects with
 * a DownloadError. */
export function getTorrentDetails(id: number): Promise<TorrentDetails> {
  if (!isTauri()) return Promise.resolve(standIns.torrentDetails(id))
  return invoke<TorrentDetails>("torrent_details", { id })
}

/** Start, for a torrent ready: it downloads in its turn, into the folder the rules give it now. Rejects with a
 * DownloadError. */
export async function startTorrent(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("start_torrent", { id })
}

/** Starts every eligible torrent in `ids`, returning how many started. */
export function startTorrents(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("start_torrents", { ids })
}

/** Stop, for a torrent downloading or waiting: what it downloaded is kept. Rejects with a DownloadError. */
export async function stopTorrent(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("stop_torrent", { id })
}

/** Pauses every waiting or running torrent in `ids`, returning how many paused. */
export function stopTorrents(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("stop_torrents", { ids })
}

/** Resume, for a torrent stopped. Rejects with a DownloadError. */
export async function resumeTorrent(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("resume_torrent", { id })
}

/** Resumes every paused torrent in `ids`, returning how many resumed. */
export function resumeTorrents(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("resume_torrents", { ids })
}

/** Stop Seeding, for a torrent seeding: it's Finished, with Resume Seeding. Rejects with a DownloadError. */
export async function stopSeeding(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("stop_seeding", { id })
}

/** Stops seeding across every seeding torrent in `ids`, returning how many stopped seeding. */
export function stopSeedingTorrents(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("stop_seeding_torrents", { ids })
}

/** Resume Seeding, for a finished torrent whose files are in its folder. Rejects with a DownloadError. */
export async function resumeSeeding(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("resume_seeding", { id })
}

/** Resumes seeding across every started finished torrent in `ids`, returning how many resumed seeding. */
export function resumeSeedingTorrents(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("resume_seeding_torrents", { ids })
}

/** Undo for the last removal: its torrents go back as they were, unless they're here again by another way. */
export async function restoreRemovedTorrents(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("restore_removed_torrents")
}

/** Try Again, for a magnet link whose file list couldn't be read, or a download that stopped on an error. Rejects with a
 * DownloadError. */
export async function tryTorrentAgain(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("try_torrent_again", { id })
}

/** Retries every eligible failed/missing torrent in `ids`, returning how many retried. */
export function tryTorrentsAgain(ids: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("try_torrents_again", { ids })
}

/** Picks which of a torrent's files its download takes, by their place in its list, from 0. Rejects with a
 * DownloadError. */
export async function setTorrentSharedFiles(id: number, picked: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("set_torrent_shared_files", { id, picked })
}

/** Picks a torrent's folder, or `null` for the one the rules give. Once it started, its files move there. Rejects
 * with a DownloadError. */
export async function setTorrentFolder(id: number, folder: string | null): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("set_torrent_folder", { id, folder })
}

/** Picks a folder across multiple torrents atomically, returning how many changed. */
export function setTorrentFolders(ids: number[], folder: string | null): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("set_torrent_folders", { ids, folder })
}

/** Picks the rule that decides first what it sets for a torrent, or null for the matching rules. Once it started, its
 * files move to the folder that gives it. Rejects with a DownloadError. */
export async function setTorrentRule(id: number, ruleId: string | null): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("set_torrent_rule", { id, ruleId })
}

/** Picks a rule across multiple torrents atomically, returning how many changed. */
export function setTorrentRules(ids: number[], ruleId: string | null): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("set_torrent_rules", { ids, ruleId })
}

/** Restart, for a torrent started: what it downloaded is deleted and it downloads again from the start. Rejects with a
 * DownloadError. */
export async function restartTorrent(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("restart_torrent", { id })
}

/** Locate Files…, for a torrent whose files went missing: the folder they're in now. Rejects with a DownloadError
 * (`notLocated` when they aren't there). */
export async function locateTorrentFiles(id: number, folder: string): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("locate_torrent_files", { id, folder })
}

/** Renames a torrent's single file stem or multi-file folder. Rejects with a DownloadError. */
export async function renameTorrent(id: number, name: string, followRules = false): Promise<void> {
  if (!isTauri()) {
    standIns.renameTorrent(id, name)
    return
  }
  await invoke("rename_torrent", { id, name, followRules })
}

/** Where renaming a torrent to `name` would move it, or `null` when it stays where it is. */
export function torrentRenameMove(id: number, name: string): Promise<RenameMove | null> {
  if (!isTauri()) return Promise.resolve(standIns.renameMove(name))
  return invoke<RenameMove | null>("torrent_rename_move", { id, name })
}

/** How links get added besides pasting them: the clipboard watcher and Download Right Away. */
export function getAddingOptions(): Promise<AddingSettings> {
  if (!isTauri()) return Promise.resolve(standIns.addingOptions)
  return invoke<AddingSettings>("adding_options")
}

/** Saves how links get added, and resolves to the options as saved. Rejects with a DownloadError, such as when
 * another app has the clipboard shortcut picked. */
export function saveAddingOptions(options: AddingSettings): Promise<AddingSettings> {
  if (!isTauri()) {
    standIns.addingOptions = options
    return Promise.resolve(options)
  }
  return invoke<AddingSettings>("save_adding_options", { options })
}

export function onAddingOptionsChanged(handler: (options: AddingSettings) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<AddingSettings>(ADDING_OPTIONS_CHANGED_EVENT, (event) => handler(event.payload))
}

/** Whether Click'n'Load buttons can send links here: listening, off, or the port taken by another app. In a browser,
 * `?portTaken` shows the port taken. */
export function getClickNLoadStatus(): Promise<ClickNLoadStatus> {
  if (!isTauri()) {
    return Promise.resolve({
      ...standIns.clickNLoadStatus,
      state: addressHas("portTaken") ? { kind: "portTaken" } : standIns.clickNLoadStatus.state,
    })
  }
  return invoke<ClickNLoadStatus>("click_n_load_status")
}

export function onClickNLoadChanged(handler: (status: ClickNLoadStatus) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<ClickNLoadStatus>(CLICK_N_LOAD_CHANGED_EVENT, (event) => handler(event.payload))
}

let standInBrowserTake: TakeBrowserAction | null = null

/** Where the browser's hand-over stands: the helper's registration, the last browser connected, the extension shipped.
 * In a browser, `?noBrowser` shows none connected yet. */
export function getBrowserStatus(): Promise<BrowserStatus> {
  if (!isTauri()) {
    const take = standInBrowserTake ?? standIns.browserStatus.take
    if (addressHas("noBrowser")) {
      return Promise.resolve({ ...standIns.browserStatus, take, last: null, connected: false, extensionOutdated: false })
    }
    if (addressHas("extensionOutdated")) {
      return Promise.resolve({
        ...standIns.browserStatus,
        take,
        last: standIns.browserStatus.last ? { ...standIns.browserStatus.last, extension: "0.5.4" } : null,
        extensionOutdated: true,
      })
    }
    return Promise.resolve({ ...standIns.browserStatus, take })
  }
  return invoke<BrowserStatus>("browser_status")
}

/** Saves Settings → Browser & Capture → Take Browser Downloads and tells any connected extension. */
export function setBrowserOptions(options: BrowserSettings): Promise<BrowserSettings> {
  if (!isTauri()) {
    standInBrowserTake = options.take
    return Promise.resolve(options)
  }
  return invoke<BrowserSettings>("set_browser_options", { options })
}

/** What the browser showed Tsundoku since it started, newest first. In a browser, `?noBrowser` shows none. */
export function getBrowserSeen(): Promise<SeenDownload[]> {
  if (!isTauri()) return Promise.resolve(addressHas("noBrowser") ? [] : standIns.browserSeen())
  return invoke<SeenDownload[]>("browser_seen")
}

/** Re-registers the native messaging helper for this copy and re-packs the extension, returning updated status. */
export function repairBrowserConnection(): Promise<BrowserStatus> {
  if (!isTauri()) return Promise.resolve(getBrowserStatus())
  return invoke<BrowserStatus>("repair_browser_connection")
}

/** Clears Seen in the Browser in memory. */
export function clearBrowserSeen(): Promise<void> {
  if (!isTauri()) return Promise.resolve()
  return invoke("clear_browser_seen")
}

/** Shows the packed extension in its folder. Rejects with why. */
export async function showBrowserExtension(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("show_browser_extension")
}

export function onBrowserSeen(handler: (download: SeenDownload) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<SeenDownload>(BROWSER_SEEN_EVENT, (event) => handler(event.payload))
}

export function onBrowserSeenCleared(handler: () => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen(BROWSER_SEEN_CLEARED_EVENT, () => handler())
}

export function onBrowserStatusChanged(handler: () => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen(BROWSER_STATUS_EVENT, () => handler())
}

/** In a browser, what the Pause button paused until the page reloads; `?paused` starts with everything paused. */
let standInPaused: Paused | null = null

function pausedInBrowser(): Paused {
  standInPaused ??= {
    downloads: addressHas("paused"),
    torrents: addressHas("paused"),
    seeding: addressHas("paused"),
    clipboard: addressHas("paused") && standIns.addingOptions.watchClipboard,
    watched: addressHas("paused") && hasActiveWatchedSchedule(standIns.watchedOptions.schedule, standIns.watchedSources(), standIns.watchedOptions.disabledSites),
  }
  return standInPaused
}

/** What the title bar's Pause button (or the tray's Pause Everything) paused. */
export function getPaused(): Promise<Paused> {
  if (!isTauri()) return Promise.resolve(pausedInBrowser())
  return invoke<Paused>("paused")
}

/** Pauses or resumes each part as `paused` says, and resolves to what's paused then. Rejects with a DownloadError when
 * it couldn't be saved. */
export function setPaused(paused: Paused): Promise<Paused> {
  if (!isTauri()) return Promise.resolve((standInPaused = paused))
  return invoke<Paused>("set_paused", { paused })
}

/** The tray's Pause Everything: resumes everything while anything is paused, else pauses everything. */
export function togglePaused(): Promise<Paused> {
  if (!isTauri()) {
    const now = pausedInBrowser()
    const pausing = !Object.values(now).some(Boolean)
    return setPaused({
      downloads: pausing,
      torrents: pausing,
      seeding: pausing,
      clipboard: pausing && standIns.addingOptions.watchClipboard,
      watched: pausing && hasActiveWatchedSchedule(standIns.watchedOptions.schedule, standIns.watchedSources(), standIns.watchedOptions.disabledSites),
    })
  }
  return invoke<Paused>("toggle_paused")
}

/** The Pause button's click: resumes transfers while any transfer is paused, else pauses transfers, leaving automation
 * monitors untouched. */
export function toggleTransfersPaused(): Promise<Paused> {
  if (!isTauri()) {
    const now = pausedInBrowser()
    const pausing = !(now.downloads || now.torrents || now.seeding)
    return setPaused({
      ...now,
      downloads: pausing,
      torrents: pausing,
      seeding: pausing,
    })
  }
  return invoke<Paused>("toggle_transfers_paused")
}

/** The background traffic's speed, in bytes a second, whenever it changes (the title bar's Background line). */
export function onBackgroundTraffic(handler: (speed: number) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<number>(BACKGROUND_TRAFFIC_EVENT, (event) => handler(event.payload))
}

export function onPausedChanged(handler: (paused: Paused) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<Paused>(PAUSED_CHANGED_EVENT, (event) => handler(event.payload))
}

/** The pixiv account Tsundoku is signed in to (Settings → Sign-Ins), or `null`. In a browser, `?pixiv` shows one. */
export function getPixivAccount(): Promise<PixivAccount | null> {
  if (!isTauri()) return Promise.resolve(addressHas("pixiv") ? standIns.pixivAccount : null)
  return invoke<PixivAccount | null>("pixiv_account")
}

/** Opens Pixiv's login page in a window of Tsundoku's; `onPixivAccountChanged` or `onPixivSignInFailed` tells how it
 * ended. */
export function signInToPixiv(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  return invoke<void>("sign_in_to_pixiv")
}

/** Forgets the sign-in, and the window's own. */
export function signOutOfPixiv(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  return invoke<void>("sign_out_of_pixiv")
}

export function onPixivAccountChanged(handler: (account: PixivAccount | null) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<PixivAccount | null>(PIXIV_ACCOUNT_CHANGED_EVENT, (event) => handler(event.payload))
}

export function onPixivSignInFailed(handler: (error: AccountError) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<AccountError>(PIXIV_SIGN_IN_FAILED_EVENT, (event) => handler(event.payload))
}

/** Whether the person signed in to Fanbox in Tsundoku's window, or `null`. In a browser, `?pixiv` shows it signed in. */
export function getFanboxSignIn(): Promise<FanboxSignIn | null> {
  if (!isTauri()) return Promise.resolve(addressHas("pixiv") ? standIns.fanboxSignIn : null)
  return invoke<FanboxSignIn | null>("fanbox_sign_in")
}

/** Opens Fanbox's sign-in in Tsundoku's window; `onFanboxSignInChanged` or `onFanboxSignInFailed` tells how it ended. */
export function signInToFanbox(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  return invoke<void>("sign_in_to_fanbox")
}

/** Forgets Tsundoku's Fanbox sign-in and clears Fanbox's cookies without touching Pixiv's sign-in. */
export function signOutOfFanbox(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  return invoke<void>("sign_out_of_fanbox")
}

export function onFanboxSignInChanged(handler: (signIn: FanboxSignIn | null) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<FanboxSignIn | null>(FANBOX_SIGN_IN_CHANGED_EVENT, (event) => handler(event.payload))
}

export function onFanboxSignInFailed(handler: (reason: string) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<string>(FANBOX_SIGN_IN_FAILED_EVENT, (event) => handler(event.payload))
}

/** Saved built-in site sign-ins and imported `cookies.txt` sessions. */
export function getSiteSignIns(): Promise<SiteSignIn[]> {
  if (!isTauri()) return Promise.resolve(standIns.listSiteSignIns())
  return invoke<SiteSignIn[]>("site_sign_ins")
}

/** Active WebView2 site sign-in session (open window or captured cookies awaiting save). */
export function getActiveSiteSignIn(): Promise<SiteSignInSessionState | null> {
  if (!isTauri()) return Promise.resolve(standIns.getActiveSiteSignIn())
  return invoke<SiteSignInSessionState | null>("active_site_sign_in")
}

/** Opens a WebView2 sign-in window for `url` so the user can log in and capture HttpOnly cookies. */
export function startSiteSignIn(params: {
  url: string
  site?: string | null
  label?: string | null
  existingId?: string | null
}): Promise<SiteSignInSessionState> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.startSiteSignIn(params))
  return invoke<SiteSignInSessionState>("start_site_sign_in", {
    url: params.url,
    site: params.site ?? null,
    label: params.label ?? null,
    existingId: params.existingId ?? null,
  })
}

/** Navigates the active WebView2 sign-in window to a different URL and focuses it. */
export function navigateSiteSignIn(url: string): Promise<SiteSignInSessionState> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.navigateSiteSignIn(url))
  return invoke<SiteSignInSessionState>("navigate_site_sign_in", { url })
}

/** Brings the open WebView2 site sign-in window to the foreground. */
export function focusSiteSignIn(): Promise<void> {
  if (!isTauri()) return Promise.resolve()
  return invoke<void>("focus_site_sign_in")
}

/** Captures all cookies from the active sign-in session, encrypts and saves them, and closes the window. */
export function finishSiteSignIn(label?: string | null): Promise<SiteSignIn> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.finishSiteSignIn(label ?? null))
  return invoke<SiteSignIn>("finish_site_sign_in", { label: label ?? null })
}

/** Cancels and discards the active WebView2 site sign-in session without saving. */
export function cancelSiteSignIn(): Promise<void> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.cancelSiteSignIn())
  return invoke<void>("cancel_site_sign_in")
}

/** Opens Windows' file picker for a Netscape `cookies.txt` file, returning null when cancelled. */
export function chooseCookiesFile(title: string, filterName: string): Promise<string | null> {
  if (!isTauri()) return Promise.resolve("C:\\Users\\You\\Downloads\\exhentai-cookies.txt")
  return open({ title, multiple: false, directory: false, filters: [{ name: filterName, extensions: ["txt"] }] })
}

/** Imports a Netscape `cookies.txt` file into Tsundoku's encrypted multi-site store. */
export function importSiteCookies(params: {
  path: string
  site?: string | null
  label?: string | null
  existingId?: string | null
}): Promise<SiteSignIn> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.importSiteCookies(params))
  return invoke<SiteSignIn>("import_site_cookies", {
    path: params.path,
    site: params.site ?? null,
    label: params.label ?? null,
    existingId: params.existingId ?? null,
  })
}

/** Renames a saved built-in or imported site sign-in. */
export function renameSiteSignIn(id: string, label: string): Promise<SiteSignIn> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.renameSiteSignIn(id, label))
  return invoke<SiteSignIn>("rename_site_sign_in", { id, label })
}

/** Deletes a saved site sign-in from encrypted storage. */
export function removeSiteSignIn(id: string): Promise<void> {
  if (!isTauri()) return Promise.resolve().then(() => standIns.removeSiteSignIn(id))
  return invoke<void>("remove_site_sign_in", { id })
}

export function onSiteSignInsChanged(handler: (items: SiteSignIn[]) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(subscribeStandInSiteSignIns(handler))
  return listen<SiteSignIn[]>(SITE_SIGN_INS_CHANGED_EVENT, (event) => handler(event.payload))
}

export function onSiteSignInSessionChanged(
  handler: (session: SiteSignInSessionState | null) => void,
): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(subscribeStandInSiteSignInSession(handler))
  return listen<SiteSignInSessionState | null>(SITE_SIGN_IN_SESSION_EVENT, (event) => handler(event.payload))
}

/** Where the person reads their Pixiv messages. */
export const PIXIV_MESSAGES_PAGE = "https://www.pixiv.net/messages.php"

/** The check of Pixiv's messages for a warning (Settings → Sign-Ins, and the notice over the views). In a browser,
 * `?pixivWarning` shows a warning. */
export function getPixivWarningStatus(): Promise<PixivWarningStatus> {
  if (!isTauri()) {
    return Promise.resolve(addressHas("pixivWarning") ? standIns.pixivWarned : standIns.pixivWarningChecked)
  }
  return invoke<PixivWarningStatus>("pixiv_warning_status")
}

/** Reads Pixiv's messages now, and gives the check's status after. */
export function checkPixivMessages(): Promise<PixivWarningStatus> {
  if (!isTauri()) return outsideTauri()
  return invoke<PixivWarningStatus>("check_pixiv_messages")
}

/** Goes on past Pixiv's warning: its downloads and reads go on. */
export function dismissPixivWarning(): Promise<PixivWarningStatus> {
  if (!isTauri()) return outsideTauri()
  return invoke<PixivWarningStatus>("dismiss_pixiv_warning")
}

export function onPixivWarningChanged(handler: (status: PixivWarningStatus) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<PixivWarningStatus>(PIXIV_WARNING_CHANGED_EVENT, (event) => handler(event.payload))
}

/** Puts text on the clipboard, such as the browser bookmark's address. Tsundoku's own copies never reach the
 * clipboard watcher. */
export function copyText(text: string): Promise<void> {
  return navigator.clipboard.writeText(text)
}

/** Whether closing the window keeps Tsundoku in the tray, and whether it starts with Windows. */
export function getBackgroundOptions(): Promise<BackgroundSettings> {
  if (!isTauri()) return Promise.resolve(standIns.backgroundOptions)
  return invoke<BackgroundSettings>("background_options")
}

/** Saves Settings → Running in the Background, and resolves to the options as saved. Rejects with a DownloadError. */
export function saveBackgroundOptions(options: BackgroundSettings): Promise<BackgroundSettings> {
  if (!isTauri()) return outsideTauri()
  return invoke<BackgroundSettings>("save_background_options", { options })
}

/** Whether Tsundoku is light, dark, or follows Windows. main.tsx reads it before the first render. */
export function getAppearanceOptions(): Promise<AppearanceSettings> {
  if (!isTauri()) {
    const virtualizeAbove = addressNonNegative("virtualizeAbove")
    return Promise.resolve(
      virtualizeAbove === null
        ? standIns.appearanceOptions
        : { ...standIns.appearanceOptions, virtualizeAbove },
    )
  }
  return invoke<AppearanceSettings>("appearance_options")
}

/** Saves Settings → Appearance, which also gives the window the theme, and resolves to the options as saved. Rejects
 * with a DownloadError. */
export function saveAppearanceOptions(options: AppearanceSettings): Promise<AppearanceSettings> {
  if (!isTauri()) {
    standIns.appearanceOptions = { ...options }
    return Promise.resolve(standIns.appearanceOptions)
  }
  return invoke<AppearanceSettings>("save_appearance_options", { options })
}

/** Opens Windows' color picker on `initial` (`#rrggbb`) and resolves to the color chosen, or null when it was cancelled.
 * WebView2 doesn't open a picker for a color input; in a browser, one does. */
export function pickColor(initial: string): Promise<string | null> {
  if (!isTauri()) return pickColorInBrowser(initial)
  return invoke<string | null>("pick_color", { initial })
}

function pickColorInBrowser(initial: string): Promise<string | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input")
    input.type = "color"
    input.value = initial
    // The native change event fires once a color is chosen; React-style input events fire while the picker is open.
    input.addEventListener("change", () => resolve(input.value), { once: true })
    input.addEventListener("cancel", () => resolve(null), { once: true })
    input.click()
  })
}

/** The watched channels, playlists and accounts, with their new and skipped items. `?empty` shows none; `?checkingFeeds=N`
 * marks the first `N` sources as actively checking. */
export function getWatchedSources(): Promise<WatchedSource[]> {
  if (!isTauri()) {
    if (addressHas("empty")) return Promise.resolve([])
    const sources = standIns.watchedSources()
    const checkingParam = new URLSearchParams(window.location.search).get("checkingFeeds")
    const checkingCount = checkingParam === null ? 0 : Number.parseInt(checkingParam, 10)
    if (Number.isFinite(checkingCount) && checkingCount > 0) {
      return Promise.resolve(
        sources.map((source, index) => (index < checkingCount ? { ...source, checking: true } : source)),
      )
    }
    return Promise.resolve(sources)
  }
  return invoke<WatchedSource[]>("watched_sources")
}

/** Watch, from the preview card's picker. Resolves to the new source's ID and any items queued immediately. */
export function addWatchedSource(source: NewWatchedSource): Promise<AddedWatchedSource> {
  if (!isTauri()) return Promise.resolve(standIns.addWatchedSource(source))
  return invoke<AddedWatchedSource>("add_watched_source", { source })
}

/** A source's custom Name (null for the site's name), Save In, Videos Start As, New Items Start, Unpack Archives,
 * and Cookie Container. */
export async function editWatchedSource(id: number, params: WatchedEditParams): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("edit_watched_source", { id, params })
}

/** Updates an existing watched source's cookie source override (`null` for Automatic). */
export async function setWatchedCookieSource(id: number, cookieSource: CookieSource | null): Promise<void> {
  if (!isTauri()) {
    standIns.setWatchedCookieSource(id, cookieSource)
    return
  }
  await invoke("set_watched_cookie_source", { id, cookieSource })
}

/** Updates only a watched source's per-source check schedule override (`null` = Follow Global). */
export async function setWatchedScheduleOverride(
  id: number,
  scheduleOverride: SourceScheduleOverride | null,
): Promise<void> {
  if (!isTauri()) {
    standIns.setWatchedScheduleOverride(id, scheduleOverride)
    return
  }
  await invoke("set_watched_schedule_override", { id, scheduleOverride })
}

/** Resolves a live Save In folder preview for a watched source or a listing being watched. */
export function previewWatchedFolder(request: WatchedFolderPreviewRequest): Promise<WatchedFolderPreview | null> {
  if (!isTauri()) return Promise.resolve(standIns.watchedFolderPreview(request))
  return invoke<WatchedFolderPreview | null>("preview_watched_folder", { request })
}

/** Settings → Watched: whether what checks find starts ticked, for every source without its own choice. */
export function getWatchedOptions(): Promise<WatchedSettings> {
  if (!isTauri()) return Promise.resolve(standIns.watchedOptions)
  return invoke<WatchedSettings>("watched_options")
}

/** Saves Settings → Watched, and resolves to the options as saved. Rejects with a DownloadError. */
export function saveWatchedOptions(options: WatchedSettings): Promise<WatchedSettings> {
  if (!isTauri()) {
    standIns.saveWatchedOptions(options)
    return Promise.resolve({ ...standIns.watchedOptions })
  }
  return invoke<WatchedSettings>("save_watched_options", { options })
}

export async function removeWatchedSource(id: number): Promise<void> {
  if (!isTauri()) {
    standIns.removeWatchedSource(id)
    return
  }
  await invoke("remove_watched_source", { id })
}

/** The pictures a source can show instead of its listing's: the listing's own, then its items', newest first, a
 * post's files one by one. */
export function getWatchedPictureChoices(id: number): Promise<string[]> {
  if (!isTauri()) return Promise.resolve(standIns.watchedPictureChoices(id))
  return invoke<string[]>("watched_picture_choices", { id })
}

/** Custom: one of `getWatchedPictureChoices`' pictures, read from its site and kept, showing `crop` of it. */
export async function pickWatchedPicture(id: number, url: string, crop: PictureCrop): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("pick_watched_picture", { id, url, crop })
}

/** Another area of the picture picked for a source. */
export async function cropWatchedPicture(id: number, crop: PictureCrop): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("crop_watched_picture", { id, crop })
}

/** Automatic: the source shows its listing's own picture again. */
export async function resetWatchedPicture(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("reset_watched_picture", { id })
}

/** Where the window reads a picture picked for a watched source (`SourcePicture.file`): the app's `picture` protocol.
 * None in a browser, where the listing's own picture shows instead. */
export function watchedPictureUrl(fileName: string): string | null {
  if (!isTauri()) return null
  return convertFileSrc(fileName, "picture")
}

/** Check Now: runs in the background; the source's `checking` says when it's done. */
export async function checkWatchedSource(id: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("check_watched_source", { id })
}

/** Check All: checks these sources in the background, one after the other in this order. */
export async function checkWatchedSources(ids: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("check_watched_sources", { ids })
}

/** Enables or disables a single watched source, independently of its site's toggle. */
export async function setWatchedSourceDisabled(id: number, disabled: boolean): Promise<void> {
  if (!isTauri()) {
    standIns.setWatchedSourceDisabled(id, disabled)
    return
  }
  await invoke("set_watched_source_disabled", { id, disabled })
}

/** Pins or unpins a single watched source into the top Pinned section in Feeds. */
export async function setWatchedSourcePinned(id: number, pinned: boolean): Promise<void> {
  if (!isTauri()) {
    standIns.setWatchedSourcePinned(id, pinned)
    return
  }
  await invoke("set_watched_source_pinned", { id, pinned })
}

/** Enables or disables every watched source on `siteName` independently of per-source toggles. */
export function setWatchedSiteDisabled(siteName: string, disabled: boolean): Promise<WatchedSettings> {
  if (!isTauri()) return Promise.resolve(standIns.setWatchedSiteDisabled(siteName, disabled))
  return invoke<WatchedSettings>("set_watched_site_disabled", { siteName, disabled })
}

/** Queues these items of a source and skips those of `skipped` that are new (the picker's other items shown). Resolves
 * to how many were queued. */
export function downloadWatchedItems(
  id: number,
  items: ItemKey[],
  skipped: ItemKey[],
  qualities: readonly ItemQuality[] = [],
): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("download_watched_items", {
    id,
    items,
    skipped,
    qualities: qualities.length > 0 ? qualities : undefined,
  })
}

/** Skip All: these items of the source, those its picker shows, are skipped. */
export async function skipWatchedItems(id: number, items: ItemKey[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("skip_watched_items", { id, items })
}

/** All New Items' Download Selected: queues these new items, whichever sources found them, each with its source's
 * folder and preset, and skips those of `skipped` (the other items shown). Resolves to how many were queued. */
export function downloadNewWatchedItems(
  items: ItemKey[],
  skipped: ItemKey[],
  qualities: readonly ItemQuality[] = [],
): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("download_new_watched_items", {
    items,
    skipped,
    qualities: qualities.length > 0 ? qualities : undefined,
  })
}

/** All New Items' Skip All: these items, those it shows, are skipped in every source where they're new. */
export async function skipNewWatchedItems(items: ItemKey[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("skip_new_watched_items", { items })
}

/** Skip Selected inside a source's Requires Subscription: moves these locked items to Skipped Before. */
export async function skipLockedWatchedItems(id: number, items: ItemKey[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("skip_locked_watched_items", { id, items })
}

/** All New Items' Requires Subscription Download Selected: queues each picked locked item once from the first source
 * that has it, leaving unticked items under Requires Subscription. Resolves to how many were queued. */
export function downloadLockedWatchedItems(
  items: ItemKey[],
  qualities: readonly ItemQuality[] = [],
): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("download_locked_watched_items", {
    items,
    qualities: qualities.length > 0 ? qualities : undefined,
  })
}

/** All New Items' Requires Subscription Skip Selected: moves these locked items to Skipped Before across sources. */
export async function skipLockedAllWatchedItems(items: ItemKey[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("skip_locked_all_watched_items", { items })
}

/** Saves manual picker ticks (`picked`) for items in `bucket`, syncing matching items across watched sources. */
export async function saveWatchedTicks(bucket: WatchedPickerBucket, changes: WatchedTickChange[]): Promise<void> {
  if (!isTauri() || changes.length === 0) return
  await invoke("save_watched_ticks", { bucket, changes })
}

export async function onWatchedChanged(
  handler: (sources: WatchedSource[], scheduled: boolean) => void,
): Promise<UnlistenFn> {
  if (!isTauri()) return subscribeStandInWatched(handler)
  const [unlistenManual, unlistenScheduled] = await Promise.all([
    listen<WatchedSource[]>(WATCHED_CHANGED_EVENT, (event) => handler(event.payload, false)),
    listen<WatchedSource[]>(WATCHED_SCHEDULED_CHANGED_EVENT, (event) => handler(event.payload, true)),
  ])
  return () => {
    unlistenManual()
    unlistenScheduled()
  }
}

export function onWatchedProgress(handler: (event: WatchedProgressEvent) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<WatchedProgressEvent>(WATCHED_PROGRESS_EVENT, (event) => handler(event.payload))
}

export function onTorrentsChanged(handler: (torrents: Torrent[]) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<Torrent[]>(TORRENTS_CHANGED_EVENT, (event) => handler(event.payload))
}

/** Every second while torrents download: how each one is coming along. */
export function onTorrentProgress(handler: (progress: TorrentProgress[]) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<TorrentProgress[]>(TORRENT_PROGRESS_EVENT, (event) => handler(event.payload))
}

export function onPendingChanged(handler: (links: PendingLink[]) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(subscribeStandInPending(handler))
  return listen<PendingLink[]>(PENDING_CHANGED_EVENT, (event) => handler(event.payload))
}

export function onDownloadProgress(handler: (event: DownloadProgressEvent) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<DownloadProgressEvent>(DOWNLOAD_PROGRESS_EVENT, (event) => handler(event.payload))
}

/** Asks for a folder. Resolves to its path, or null if the user cancelled. */
export async function pickFolder(title: string, defaultPath?: string): Promise<string | null> {
  if (!isTauri()) return null
  return open({ title, directory: true, multiple: false, defaultPath })
}

interface Confirmation {
  title: string
  message: string
  confirmLabel: string
  cancelLabel: string
}

/** Asks the user to confirm something with Windows' own dialog. In a browser, the page's. */
export async function confirmWithUser({ title, message, confirmLabel, cancelLabel }: Confirmation): Promise<boolean> {
  if (!isTauri()) return window.confirm(`${title}

${message}`)
  return ask(message, { title, kind: "warning", okLabel: confirmLabel, cancelLabel })
}

/** What closing the window does: closes Tsundoku, hides the window with Tsundoku running on in the tray, or nothing,
 * when the user would rather keep it open. */
export type CloseChoice = "close" | "hide" | "stay"

/** Lets the UI decide what closing the window does, such as asking first while downloads run. */
export async function onCloseRequested(choose: () => Promise<CloseChoice>): Promise<UnlistenFn> {
  if (!isTauri()) return () => {}
  const window = getCurrentWindow()
  return window.onCloseRequested(async (event) => {
    const choice = await choose()
    if (choice === "close") return
    event.preventDefault()
    if (choice === "hide") await window.hide()
  })
}

/** One page of the history matching a search, filters and a sort, from the `offset`th video on, each with its latest
 * download, and how many match in all. In a browser, `?history=5000` gives that many stand-ins. */
export function getHistoryPage(query: HistoryQuery, offset: number, limit: number): Promise<HistoryPage> {
  if (!isTauri()) return Promise.resolve(standIns.historyPage(query, offset, limit, addressNumber("history")))
  return invoke<HistoryPage>("history_page", { query, offset, limit })
}

function toBase64Url(text: string): string {
  const bytes = new TextEncoder().encode(text)
  let binary = ""
  for (const byte of bytes) binary += String.fromCharCode(byte)
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "")
}

/** A site picture's address the window can show: Pixiv's (i.pximg.net), which Pixiv serves only to its own pages,
 * through the `sitepicture` protocol (`history::serve_site_picture`), named by its address in base64url; any other as
 * it is. */
export function sitePictureUrl<T extends string | null | undefined>(url: T): T {
  if (!url || !isTauri() || !/^https:\/\/(?:[is]\.pximg\.net|pixiv\.pximg\.net|downloads\.fanbox\.cc)\//i.test(url)) return url
  return convertFileSrc(toBase64Url(url), "sitepicture") as T
}

/** Where the window reads a preview thumbnail cached on disk (`preview_thumbnails`), named by its HTTPS address in
 * base64url through the `previewthumbnail` protocol (`history::serve_preview_thumbnail`). Falls back to
 * `sitePictureUrl` outside Tauri or for non-HTTPS / oversized URLs. */
export function previewThumbnailUrl<T extends string | null | undefined>(url: T): T {
  if (!url || !isTauri() || !/^https:\/\//i.test(url) || url.length > 4096) return sitePictureUrl(url)
  return convertFileSrc(toBase64Url(url), "previewthumbnail") as T
}

/** Where the window reads the icon of the site a page is on: the `siteicon` protocol (`history::serve_site_icon`),
 * named by the page's host, which reads it from the site once and keeps it. None in a browser, or for an address that
 * isn't a web page's. */
export function siteIconUrl(page: string): string | null {
  let host: string
  try {
    const parsed = new URL(page)
    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") return null
    host = parsed.hostname
  } catch {
    return null
  }
  if (!isTauri()) return standInSiteIconUrl(host)
  return `${convertFileSrc(host, "siteicon")}?cors=1`
}

/** Where the window reads a creator's picture kept in the data folder (`PendingLink.creatorPicture`,
 * `HistoryVideo.creatorPicture`): the app's `creatorpicture` protocol. None in a browser. */
export function creatorPictureUrl(fileName: string): string | null {
  if (!isTauri()) return null
  return convertFileSrc(fileName, "creatorpicture")
}

export function keptThumbnailUrl(fileName: string): string | null {
  if (!isTauri()) return null
  return convertFileSrc(fileName, "thumbnail")
}

/** The sites and presets in the history, for its filters. */
export function getHistoryFilters(): Promise<HistoryFilters> {
  if (!isTauri()) return Promise.resolve(standIns.historyFilters)
  return invoke<HistoryFilters>("history_filters")
}

/** Every download of a video in the history, newest first. */
export function getVideoDownloads(videoId: number): Promise<PastDownload[]> {
  if (!isTauri()) return Promise.resolve(standIns.videoDownloads)
  return invoke<PastDownload[]>("video_downloads", { videoId })
}

/** Every file of a download, in order, with whether each is still there. */
export function getDownloadFiles(downloadId: number): Promise<HistoryFile[]> {
  if (!isTauri()) {
    const count = addressNumber("historyFiles")
    return Promise.resolve(count ? manyDownloadFilesStandIns(count) : standIns.downloadFiles)
  }
  return invoke<HistoryFile[]>("download_files", { downloadId })
}

/** Opens one file of a download in its default app. Rejects with a HistoryError. */
export async function openDownloadFile(downloadId: number, position: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("open_download_file", { downloadId, position })
}

/** Opens File Explorer on one file of a download, with it selected. Rejects with a HistoryError. */
export async function showDownloadFileInFolder(downloadId: number, position: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("show_download_file_in_folder", { downloadId, position })
}

/** Removes a video from the history and yt-dlp's archive, so it can be downloaded again. Its files stay. */
export async function forgetVideo(videoId: number): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("forget_video", { videoId })
}

/** The groups of the videos a query matches, in the order their videos come, each with how many it holds: none
 * ungrouped. */
export function getHistoryGroups(query: HistoryQuery): Promise<HistoryGroupCount[]> {
  if (!isTauri()) return Promise.resolve(standIns.historyGroups(query, addressNumber("history")))
  return invoke<HistoryGroupCount[]>("history_groups", { query })
}

/** The IDs of every video a query matches, for ticking them all. */
export function getHistoryIds(query: HistoryQuery): Promise<number[]> {
  if (!isTauri()) return Promise.resolve(standIns.historyIds(query, addressNumber("history")))
  return invoke<number[]>("history_ids", { query })
}

/** Deduplicated URLs for the selected History items, or all items matching `query` when `ids` is null. */
export function exportHistoryLinks(query: HistoryQuery, ids: number[] | null): Promise<string[]> {
  if (!isTauri()) return Promise.resolve(standIns.exportHistoryLinks(query, ids, addressNumber("history")))
  return invoke<string[]>("export_history_links", { query, ids })
}

/** Asks where to save an exported History file. Resolves to its path, or null if cancelled. */
export async function chooseHistoryExportPath(
  title: string,
  defaultName: string,
  filterName: string,
  format: HistoryExportFormat,
): Promise<string | null> {
  if (!isTauri()) return outsideTauri()
  return save({ title, defaultPath: defaultName, filters: [{ name: filterName, extensions: [format] }] })
}

/** Writes the selected or filtered History items as `.txt` or `.csv` to `path` and returns the exported count. */
export function exportHistoryFile(
  query: HistoryQuery,
  ids: number[] | null,
  format: HistoryExportFormat,
  path: string,
): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("export_history_file", { query, ids, format, path })
}

/** What the files of the videos a query matches take on the disk: every download's files still where they were saved.
 * In a browser, the stand-ins' latest downloads. */
export function getHistorySize(query: HistoryQuery): Promise<HistorySize> {
  if (!isTauri()) return Promise.resolve(standIns.historySize(query, addressNumber("history")))
  return invoke<HistorySize>("history_size", { query })
}

/** Per-site and per-folder storage breakdown for a History query (`TSUN-093`). */
export function getHistoryInsights(query: HistoryQuery): Promise<HistoryInsights> {
  if (!isTauri()) return Promise.resolve(standIns.historyInsights(query, addressNumber("history")))
  return invoke<HistoryInsights>("history_insights", { query })
}

/** What Tsundoku's data folder holds for the history: its database, kept thumbnails, downloads' logs and archive. */
export function getHistoryDataSize(): Promise<HistoryData> {
  if (!isTauri()) return Promise.resolve(standIns.historyData)
  return invoke<HistoryData>("history_data_size")
}

/** Forgets several videos, as forgetVideo does each, and resolves to how many were in the history. */
export function forgetVideos(videoIds: number[]): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("forget_videos", { videoIds })
}

/** History's Move Files…: moves the videos' files that are still there into `folder`, keeping each download's
 * subfolders, and says how it went. */
/** The end of a download's log, for the Queue's log viewer. */
export function getDownloadLog(id: number): Promise<DownloadLog> {
  if (!isTauri()) return Promise.resolve(standIns.downloadLog)
  return invoke<DownloadLog>("download_log", { id })
}

/** History's Locate Files…: finds an item's missing files in `folder` (where they were moved outside Tsundoku) and
 * records where they are; how many of its downloads were found. Rejects with a HistoryError (`notLocated`). */
export function locateHistoryFiles(videoRow: number, folder: string): Promise<number> {
  if (!isTauri()) return outsideTauri()
  return invoke<number>("locate_history_files", { videoRow, folder })
}

export function moveHistoryFiles(videoIds: number[], folder: string): Promise<MovedFiles> {
  if (!isTauri()) return outsideTauri()
  return invoke<MovedFiles>("move_history_files", { videoIds, folder })
}

/** Renames a History entry's file or dedicated folder on disk and updates its title/paths. Rejects with a HistoryError. */
export function renameHistoryItem(videoRow: number, name: string): Promise<string> {
  if (!isTauri()) return Promise.resolve(standIns.renameHistoryItem(videoRow, name))
  return invoke<string>("rename_history_item", { videoRow, name })
}

/** How many folders hold the videos' files that are still there. */
export function countHistoryFolders(videoIds: number[]): Promise<number> {
  if (!isTauri()) return Promise.resolve(videoIds.length === 0 ? 0 : Math.min(videoIds.length, 7))
  return invoke<number>("history_folder_count", { videoIds })
}

/** Opens each folder holding the videos' files once, with those files selected. Rejects with a HistoryError. */
export async function showVideosInFolders(videoIds: number[]): Promise<void> {
  if (!isTauri()) return outsideTauri()
  await invoke("show_videos_in_folders", { videoIds })
}

/** Opens a web page, such as a video's own page, in the default browser. */
export async function openWebPage(url: string): Promise<void> {
  if (!isTauri()) {
    window.open(url, "_blank", "noopener")
    return
  }
  await openUrl(url)
}

/** Every site the tools can read, with the browser profiles signed in to the sites that need an account. Takes a
 * few seconds: it runs both tools and reads the browsers' cookie names. */
/** What the Rules editor suggests for conditions' values: the history's sites and uploaders, the torrents' names and
 * their trackers' sites, the most used first. */
export function getRuleSuggestions(): Promise<RuleSuggestions> {
  if (!isTauri()) return Promise.resolve(standIns.ruleSuggestions)
  return invoke<RuleSuggestions>("rule_suggestions")
}

/** The history's newest downloads `rule`, as it's being edited, matches, with the folder and file name it would give
 * them (TSUN-103). */
export function getRuleExamples(rule: FolderRule): Promise<RuleExamples> {
  if (!isTauri()) return Promise.resolve(standIns.ruleExamples)
  return invoke<RuleExamples>("rule_examples", { rule })
}

export function getSupportedSites(): Promise<SupportedSites> {
  if (!isTauri()) {
    const extra = addressNumber("sites")
    return Promise.resolve(extra ? manySupportedSitesStandIn(extra) : standIns.supportedSites)
  }
  return invoke<SupportedSites>("supported_sites")
}

/** Browser profiles and Firefox/Zen containers discovered across all supported browsers on this machine. */
export function getBrowserCookieSources(): Promise<DiscoveredCookieSource[]> {
  if (!isTauri()) return Promise.resolve(standIns.browserCookieSources())
  return invoke<DiscoveredCookieSource[]>("browser_cookie_sources")
}

/** How downloads run: the download folder, how many at once, the speed limit, the cookies browser and the pause
 * between a post's files. */
export function getDownloadOptions(): Promise<DownloadSettings> {
  if (!isTauri()) return Promise.resolve(standIns.downloadOptions)
  return invoke<DownloadSettings>("download_options")
}

/** Settings → Torrents: when seeding stops, the speed limits and the engine's network. */
export function getTorrentOptions(): Promise<TorrentOptions> {
  if (!isTauri()) return Promise.resolve(standIns.torrentOptions)
  return invoke<TorrentOptions>("torrent_options")
}

/** Saves Settings → Torrents, applied at once to the torrents seeding, and resolves to the options as kept. Rejects
 * with a DownloadError. */
export function saveTorrentOptions(options: TorrentOptions): Promise<TorrentOptions> {
  if (!isTauri()) return outsideTauri()
  return invoke<TorrentOptions>("save_torrent_options", { options })
}

/** What the engine knows of its network, for Settings → Torrents: where it listens, the router's answer, whether a peer
 * from outside connected in. */
export function getTorrentNetworkStatus(): Promise<NetworkStatus> {
  if (!isTauri()) return Promise.resolve(standIns.torrentNetwork)
  return invoke<NetworkStatus>("torrent_network_status")
}

/** The folder .torrent files are taken from, for Settings → Torrents: which it is, and whether it's there. */
export function getTorrentFolderStatus(): Promise<TorrentFolderStatus> {
  if (!isTauri()) return Promise.resolve(standIns.torrentFolder)
  return invoke<TorrentFolderStatus>("torrent_folder_status")
}

/** Who Windows opens magnet links and .torrent files with, for Settings → Torrents. */
export function getTorrentHandlersStatus(): Promise<HandlersStatus> {
  if (!isTauri()) return Promise.resolve(standIns.torrentHandlers)
  return invoke<HandlersStatus>("torrent_handlers_status")
}

/** Opens Windows' Default Apps settings at Tsundoku's page. Rejects with Windows' reason. */
export function openDefaultApps(): Promise<void> {
  if (!isTauri()) return outsideTauri()
  return invoke<void>("open_default_apps")
}

/** What adding the magnet link or .torrent file Windows started Tsundoku with did, once; null otherwise. */
export function takeOpenedTorrents(): Promise<AddedTorrents | null> {
  if (!isTauri()) return Promise.resolve(null)
  return invoke<AddedTorrents | null>("opened_at_start")
}

const TORRENTS_OPENED_EVENT = "torrents-opened"

/** A magnet link clicked or a .torrent file opened while Tsundoku runs, which Windows opened with it, was added. */
export function onTorrentsOpened(handler: (added: AddedTorrents) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<AddedTorrents>(TORRENTS_OPENED_EVENT, (event) => handler(event.payload))
}

/** Saves how downloads run, and resolves to the options as saved. Rejects with a DownloadError for a speed limit
 * yt-dlp wouldn't understand. */
export function saveDownloadOptions(options: DownloadSettings): Promise<DownloadSettings> {
  if (!isTauri()) {
    standIns.downloadOptions = { ...options }
    return Promise.resolve({ ...standIns.downloadOptions })
  }
  return invoke<DownloadSettings>("save_download_options", { options })
}

/** How the Pending and Queue views group and sort their lists. */
export function getListArrangements(): Promise<ListArrangements> {
  if (!isTauri()) return Promise.resolve(standIns.listArrangements)
  return invoke<ListArrangements>("list_arrangements")
}

/** Saves how the Pending and Queue views arrange their lists, and resolves to them as saved. Rejects with a
 * DownloadError. In a browser, the choice lasts until the page reloads, to check each arrangement's layout. */
export function saveListArrangements(arrangements: ListArrangements): Promise<ListArrangements> {
  if (!isTauri()) return Promise.resolve(arrangements)
  return invoke<ListArrangements>("save_list_arrangements", { arrangements })
}

/** How the pickers show a listing's items and a post's files, and the Queue a source's downloads. */
export function getPickerLayouts(): Promise<PickerLayouts> {
  if (!isTauri()) return Promise.resolve(standIns.pickerLayouts)
  return invoke<PickerLayouts>("picker_layouts")
}

/** Saves how the pickers show what they offer, and resolves to it as saved. Rejects with a DownloadError. In a
 * browser, the choice lasts until the page reloads. */
export function savePickerLayouts(layouts: PickerLayouts): Promise<PickerLayouts> {
  if (!isTauri()) return Promise.resolve(layouts)
  return invoke<PickerLayouts>("save_picker_layouts", { layouts })
}

let standInFoldedHeaders: FoldedHeaders = { ...standIns.foldedHeaders }

function normalizedStandInHeaders(headers: FoldedHeaders): FoldedHeaders {
  const clean = (keys: string[]) => [...new Set(keys.filter((key) => key.trim() !== ""))].sort()
  return {
    pending: clean(headers.pending),
    queue: clean(headers.queue),
    watched: clean(headers.watched),
    history: clean(headers.history),
    torrents: clean(headers.torrents),
  }
}

/** Heading keys folded away across grouped list views, kept across launches. */
export function getFoldedHeaders(): Promise<FoldedHeaders> {
  if (!isTauri()) return Promise.resolve(standInFoldedHeaders)
  return invoke<FoldedHeaders>("folded_headers")
}

/** Saves which group, subgroup, and bundle headings are folded away across grouped list views. */
export function saveFoldedHeaders(headers: FoldedHeaders): Promise<FoldedHeaders> {
  if (!isTauri()) {
    standInFoldedHeaders = normalizedStandInHeaders(headers)
    return Promise.resolve(standInFoldedHeaders)
  }
  return invoke<FoldedHeaders>("save_folded_headers", { headers })
}

let standInNavigation: NavigationSettings = {
  startPage: "lastVisited",
  fixedView: "queue",
  lastVisited: null,
  switchWhenItemsArrive: true,
  switchToFeedsWhenFound: true,
}

/** Settings → Interface & Behavior → Start Page, and the working view visited last. In a browser, `?start=smart` (or
 * `fixed`) picks one. */
export function getNavigationOptions(): Promise<NavigationSettings> {
  if (!isTauri()) {
    const start = new URLSearchParams(window.location.search).get("start")
    if (start === "smart" || start === "fixed") standInNavigation = { ...standInNavigation, startPage: start }
    return Promise.resolve(standInNavigation)
  }
  return invoke<NavigationSettings>("navigation_options")
}

/** Saves the Start Page choice; the core keeps the last visited view as it is. */
export function saveNavigationOptions(options: NavigationSettings): Promise<NavigationSettings> {
  if (!isTauri()) {
    standInNavigation = { ...options, lastVisited: standInNavigation.lastVisited }
    return Promise.resolve(standInNavigation)
  }
  return invoke<NavigationSettings>("save_navigation_options", { options })
}

/** Remembers a view just opened, for Last Visited; the core keeps only the working views. */
export function saveVisitedView(view: StartView): Promise<void> {
  if (!isTauri()) {
    standInNavigation = { ...standInNavigation, lastVisited: view }
    return Promise.resolve()
  }
  return invoke<void>("save_visited_view", { view })
}

/** A newer release of Tsundoku, found on GitHub. */
export interface AppUpdate {
  version: string
  /** What changed: the release's CHANGELOG section, in Markdown, or null when it came without one. */
  notes: string | null
  /** The release's page on GitHub. */
  releasePage: string
  /** Downloads the update, reporting bytes received, then installs it and restarts the app. */
  install: (onProgress: (received: number, total: number | null) => void) => Promise<void>
}

/** Where a release of Tsundoku is on GitHub. */
function releasePageOf(version: string): string {
  return `https://github.com/Fuzen777/Tsundoku/releases/tag/v${version}`
}

/**
 * Asks GitHub for a newer release: installed copies use the updater's `latest.json`, while portable copies use
 * `portable-latest.json` and perform a signed in-place executable swap. Resolves to null when there's none, and always
 * in development. Rejects when GitHub can't be asked, as while the repository is private. In a browser, `?update` shows
 * one with notes (`?portable&update` for portable mode) and `?update=bare` one without.
 */
export async function checkForAppUpdate(portable = false): Promise<AppUpdate | null> {
  if (!isTauri()) {
    if (!addressHas("update")) return null
    const bare = new URLSearchParams(window.location.search).get("update") === "bare"
    const { version, notes } = standIns.appUpdate
    return { version, notes: bare ? null : notes, releasePage: releasePageOf(version), install: outsideTauri }
  }
  if (import.meta.env.DEV) return null
  if (portable) {
    const portableUpdate = await invoke<PortableUpdateInfo | null>("check_portable_update")
    if (!portableUpdate) return null
    return {
      version: portableUpdate.version,
      notes: portableUpdate.notes?.trim() || null,
      releasePage: releasePageOf(portableUpdate.version),
      install: async (onProgress) => {
        const unlisten = await listen<PortableUpdateProgress>(PORTABLE_UPDATE_PROGRESS_EVENT, (event) => {
          onProgress(event.payload.received, event.payload.total)
        })
        try {
          await invoke("install_portable_update", { update: portableUpdate })
        } finally {
          unlisten()
        }
      },
    }
  }
  const update = await check()
  if (!update) return null
  return {
    version: update.version,
    notes: update.body?.trim() || null,
    releasePage: releasePageOf(update.version),
    install: async (onProgress) => {
      let received = 0
      let total: number | null = null
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? null
        } else if (event.event === "Progress") {
          received += event.data.chunkLength
          onProgress(received, total)
        }
      })
      // On Windows the installer closes the app itself; elsewhere it has to restart.
      await relaunch()
    },
  }
}

let standInWhatsNewAutoOpen = true

/** What changed since the version that ran last, newest first, for the What's New dialog; empty on a first install or
 * once dismissed. In a browser, `?whatsnew` shows multi-patch stand-ins, `?whatsnew=single` a single release, and
 * `?whatsnew=quiet` tests the quiet fallback toast with auto-open turned off. */
export function getWhatsNew(): Promise<WhatsNew> {
  if (!isTauri()) {
    const param = new URLSearchParams(window.location.search).get("whatsnew")
    if (param === null && !addressHas("whatsnew")) {
      return Promise.resolve({ sections: [], previousVersion: null, autoOpen: standInWhatsNewAutoOpen })
    }
    if (param === "single") {
      return Promise.resolve({
        sections: standIns.whatsNew.slice(0, 1),
        previousVersion: "0.2.239",
        autoOpen: true,
      })
    }
    if (param === "quiet") {
      standInWhatsNewAutoOpen = false
      return Promise.resolve({
        sections: standIns.whatsNew,
        previousVersion: "0.2.238",
        autoOpen: false,
      })
    }
    return Promise.resolve({
      sections: standIns.whatsNew,
      previousVersion: "0.2.238",
      autoOpen: standInWhatsNewAutoOpen,
    })
  }
  return invoke<WhatsNew>("whats_new")
}

/** Saves Settings → Info → About's What's New preferences. Rejects with a DownloadError. */
export async function saveWhatsNewOptions(options: WhatsNewSettings): Promise<void> {
  if (!isTauri()) {
    standInWhatsNewAutoOpen = options.autoOpen
    return
  }
  await invoke("save_whats_new_options", { options })
}

/** Every version's changes up to the running one, newest first, for the What's New dialog opened by hand. In a browser,
 * stand-ins. */
export function getReleaseNotes(): Promise<ChangelogSection[]> {
  if (!isTauri()) return Promise.resolve(standIns.releaseNotes)
  return invoke<ChangelogSection[]>("release_notes")
}

/** Closes the What's New dialog until a newer version runs. Rejects with a DownloadError. */
export async function dismissWhatsNew(): Promise<void> {
  if (!isTauri()) return
  await invoke("dismiss_whats_new")
}

/** In a dev build or a portable copy built on a PC, the libtorrent it's built with and a newer release once one is out,
 * GitHub asked at most once a day; null in an installed copy or one the release workflow built. In a browser,
 * `?libtorrent` shows a stand-in with a newer release. */
export function getLibtorrentRelease(): Promise<LibtorrentNotice | null> {
  if (!isTauri()) return Promise.resolve(addressHas("libtorrent") ? standIns.libtorrentRelease : null)
  return invoke<LibtorrentNotice | null>("libtorrent_release")
}

/** Current custom stacking notifications for the `"toast-overlay"` window (`?window=toasts`). */
export function getToastNotifications(): Promise<NotificationToast[]> {
  if (!isTauri()) return Promise.resolve(standIns.toastNotifications)
  return invoke<NotificationToast[]>("get_toast_notifications")
}

/** Dismisses a custom stacking toast card without focusing Tsundoku. */
export function dismissToastNotification(id: number): Promise<void> {
  if (!isTauri()) return Promise.resolve()
  return invoke<void>("dismiss_toast_notification", { id })
}

/** Dismisses a custom toast card, brings Tsundoku's main window forward, and opens its target view. */
export function openToastNotification(id: number, target: NotificationTarget): Promise<void> {
  if (!isTauri()) return Promise.resolve()
  return invoke<void>("open_toast_notification", { id, target })
}

/** Updates the `"toast-overlay"` window height to fit its rendered cards. */
export function resizeToastOverlay(height: number): Promise<void> {
  if (!isTauri()) return Promise.resolve()
  return invoke<void>("resize_toast_overlay", { height })
}

/** Hides the `"toast-overlay"` window once all exit animations complete and no active cards remain. */
export function hideToastOverlay(): Promise<void> {
  if (!isTauri()) return Promise.resolve()
  return invoke<void>("hide_toast_overlay")
}

export function onToastNotificationsChanged(handler: (toasts: NotificationToast[]) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<NotificationToast[]>("toast-notifications-changed", (event) => handler(event.payload))
}

export function onAppearanceChanged(handler: (options: AppearanceSettings) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<AppearanceSettings>("appearance-changed", (event) => handler(event.payload))
}

export function onNavigateView(handler: (target: NotificationTarget) => void): Promise<UnlistenFn> {
  if (!isTauri()) return Promise.resolve(() => {})
  return listen<NotificationTarget>("navigate-to-view", (event) => handler(event.payload))
}

/** Resolves a `preview://` URL for an opaque preview token (`d-*`, `t-*`, `c-*`, `ad-*`, `at-*`), passing data URIs
 * and browser stand-in URLs straight through. */
export function previewAssetUrl(token: string): string {
  if (!isTauri() || token.startsWith("data:") || token.startsWith("blob:")) return token
  return convertFileSrc(token, "preview")
}

/** Resolves a `clippreview://` URL for an opaque clip-preview stream (`s-*`) or storyboard fragment (`sb-*`),
 * passing data/blob/http(s) stand-in URLs straight through. */
export function clipPreviewAssetUrl(token: string): string {
  if (!isTauri() || /^(?:data:|blob:|https?:)/i.test(token)) return token
  return convertFileSrc(token, "clippreview")
}

export function inspectFilePreview(source: PreviewSource, password: string | null = null): Promise<PreviewDescriptor> {
  if (!isTauri()) return Promise.resolve(standIns.inspectFilePreview(source, password))
  return invoke<PreviewDescriptor>("inspect_file_preview", { source, password })
}

export function inspectArchiveEntryPreview(
  source: PreviewSource,
  entryIndex: number,
  sessionToken: string | null = null,
): Promise<PreviewDescriptor> {
  if (!isTauri()) return Promise.resolve(standIns.inspectArchiveEntryPreview(source, entryIndex))
  return invoke<PreviewDescriptor>("inspect_archive_entry_preview", { source, entryIndex, sessionToken })
}

export function prepareMediaPreview(source: PreviewSource, cacheKey: string | null = null): Promise<PreparedPreview> {
  if (!isTauri()) return Promise.resolve(standIns.prepareMediaPreview(source, cacheKey))
  return invoke<PreparedPreview>("prepare_media_preview", { source, cacheKey })
}

export async function cancelFilePreview(source: PreviewSource, cacheKey: string | null = null): Promise<void> {
  if (!isTauri()) return
  await invoke("cancel_file_preview", { source, cacheKey })
}

export function readEpubChapter(
  source: PreviewSource,
  chapterIndex: number,
  cacheKey: string | null = null,
): Promise<EpubChapterContent> {
  if (!isTauri()) return Promise.resolve(standIns.readEpubChapter(source, chapterIndex))
  return invoke<EpubChapterContent>("read_epub_chapter", { source, cacheKey, chapterIndex })
}

export async function openTorrent(id: number): Promise<void> {
  if (!isTauri()) return
  await invoke("open_torrent", { id })
}

export async function showTorrentInFolder(id: number): Promise<void> {
  if (!isTauri()) return
  await invoke("show_torrent_in_folder", { id })
}

export async function openTorrentFile(id: number, fileIndex: number): Promise<void> {
  if (!isTauri()) return
  await invoke("open_torrent_file", { id, fileIndex })
}

export async function showTorrentFileInFolder(id: number, fileIndex: number): Promise<void> {
  if (!isTauri()) return
  await invoke("show_torrent_file_in_folder", { id, fileIndex })
}

export function getDownloadPreviewImages(downloadId: number): Promise<PostPreviewImage[]> {
  if (!isTauri()) return Promise.resolve(standIns.downloadPreviewImages(downloadId))
  return invoke<PostPreviewImage[]>("download_preview_images", { downloadId })
}

export function fetchFanboxPostImages(url: string): Promise<PostPreviewImage[]> {
  if (!isTauri()) return Promise.resolve(standIns.fetchFanboxPostImages(url))
  return invoke<PostPreviewImage[]>("fetch_fanbox_post_images", { url })
}

export function getLongPathsStatus(): Promise<LongPathsStatus> {
  if (!isTauri()) return Promise.resolve(standIns.getLongPathsStatus())
  return invoke<LongPathsStatus>("long_paths_status")
}

export function enableLongPaths(): Promise<EnableLongPathsOutcome> {
  if (!isTauri()) return Promise.resolve(standIns.enableLongPaths())
  return invoke<EnableLongPathsOutcome>("enable_long_paths")
}

export function dismissLongPathsOffer(): Promise<LongPathsStatus> {
  if (!isTauri()) return Promise.resolve(standIns.dismissLongPathsOffer())
  return invoke<LongPathsStatus>("dismiss_long_paths_offer")
}

export function onLongPathsNeeded(handler: (notice: LongPathsNotice) => void): Promise<UnlistenFn> {
  if (!isTauri()) {
    const initial = standIns.initialLongPathsNotice()
    if (initial) queueMicrotask(() => handler(initial))
    return Promise.resolve(() => {})
  }
  return listen<LongPathsNotice>(LONG_PATHS_NEEDED_EVENT, (event) => handler(event.payload))
}
