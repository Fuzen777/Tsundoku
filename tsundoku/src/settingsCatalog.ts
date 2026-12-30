import {
  isSettingsSection,
  SETTINGS_PLACES,
  SETTINGS_SECTIONS,
  type SettingsPlace,
  type SettingsSectionId,
  type SettingsTabId,
  type ViewId,
} from "./navigation"
import { strings } from "./strings"

const text = strings.settings

export interface SettingsTabMeta {
  id: SettingsTabId
  label: string
}

/** Ordered horizontal tabs across the top of SettingsView. */
export const SETTINGS_TABS: readonly SettingsTabMeta[] = [
  { id: "general", label: text.tabs.general },
  { id: "browserCapture", label: text.tabs.browserCapture },
  { id: "accounts", label: text.tabs.accounts },
  { id: "downloads", label: text.tabs.downloads },
  { id: "torrents", label: text.tabs.torrents },
  { id: "advanced", label: text.tabs.advanced },
  { id: "info", label: text.tabs.info },
]

export type TorrentAdvancedGroup = "health" | "connection" | "proxy"

export interface SettingsSearchEntry {
  id: string
  tab: SettingsTabId
  sectionId: SettingsSectionId
  /** Element ID inside the section to scroll to and focus when jumped to. */
  elementId?: string
  /** Torrents → Advanced disclosure group that must be opened before scrolling. */
  expandTorrentGroup?: TorrentAdvancedGroup
  title: string
  sectionTitle: string
  tabTitle: string
  keywords: readonly string[]
}

const SECTION_BY_ID = new Map(SETTINGS_SECTIONS.map((section) => [section.id, section]))
const TAB_LABEL_BY_ID = new Map(SETTINGS_TABS.map((tab) => [tab.id, tab.label]))

export function sectionsForSettingsTab(tab: SettingsTabId) {
  return SETTINGS_SECTIONS.filter((section) => section.tab === tab)
}

export function sectionForSettingsPlace(place: SettingsPlace): SettingsSectionId {
  if (isSettingsSection(place)) return place
  return "settings-adding"
}

export function tabForSettingsPlace(place: SettingsPlace): SettingsTabId {
  const sectionId = sectionForSettingsPlace(place)
  return SECTION_BY_ID.get(sectionId)?.tab ?? "general"
}

function entry(
  id: string,
  sectionId: SettingsSectionId,
  title: string,
  keywords: readonly string[],
  extra: { elementId?: string; expandTorrentGroup?: TorrentAdvancedGroup } = {},
): SettingsSearchEntry {
  const section = SECTION_BY_ID.get(sectionId)!
  const tabTitle = TAB_LABEL_BY_ID.get(section.tab) ?? ""
  return {
    id,
    tab: section.tab,
    sectionId,
    title,
    sectionTitle: section.title,
    tabTitle,
    keywords,
    ...extra,
  }
}

export const SETTINGS_SEARCH_INDEX: readonly SettingsSearchEntry[] = [
  // General
  entry("theme", "settings-appearance", text.theme, ["auto", "light", "dark", "mode", "color scheme", "appearance"]),
  entry("backdrop", "settings-appearance", text.backdrop, ["mica", "mica alt", "acrylic", "translucent", "transparent", "blur", "strength", "backdrop", "off", "window"]),
  entry("accent", "settings-appearance", text.accent, ["indigo", "teal", "green", "amber", "rose", "purple", "custom", "color", "swatch"]),
  entry("progress-bar-height", "settings-appearance", text.progressBarHeight, ["progress", "bar", "height", "normal", "medium", "tall", "thick", "thin", "size"]),
  entry("keep-in-tray", "settings-background", text.keepInTray, ["tray", "background", "minimize", "close", "running"]),
  entry("start-with-windows", "settings-background", text.startWithWindows, ["startup", "boot", "windows", "autostart", "login"]),
  entry(
    "notifications-custom",
    "settings-notifications",
    text.desktopNotificationMode,
    ["notifications", "toast", "stacking", "cards", "overlay", "native", "off", "mode"],
    { elementId: "settings-notifications-custom" },
  ),
  entry(
    "notifications-corner",
    "settings-notifications",
    text.notificationCorner,
    ["notifications", "corner", "position", "bottom", "top", "left", "right"],
    { elementId: "settings-notifications-corner" },
  ),
  entry(
    "notifications-notify",
    "settings-notifications",
    text.notify,
    ["notifications", "copied", "clipboard", "browser", "alerts"],
    { elementId: "settings-notifications-notify" },
  ),
  entry(
    "notifications-failures",
    "settings-notifications",
    text.notifyFailures,
    ["notifications", "error", "failed", "download"],
    { elementId: "settings-notifications-failures" },
  ),
  entry(
    "notifications-finished",
    "settings-notifications",
    text.notifyFinished,
    ["notifications", "done", "completed", "finish"],
    { elementId: "settings-notifications-finished" },
  ),
  entry(
    "notifications-watched",
    "settings-notifications",
    text.watchedSchedule.notifyNew,
    ["notifications", "feeds", "follow", "watched", "schedule", "new items", "check"],
    { elementId: "settings-notifications-watched" },
  ),
  entry(
    "start-page",
    "settings-interface",
    text.startPage.title,
    ["start", "open", "launch", "tab", "last visited", "smart", "home", "landing", "interface"],
    { elementId: "settings-start-page" },
  ),
  entry(
    "switch-tabs",
    "settings-interface",
    text.startPage.switchWhenItemsArrive,
    ["switch", "tab", "arrive", "new", "background", "focus", "feeds", "downloads", "pending", "torrents"],
    { elementId: "settings-switch-tabs" },
  ),
  entry(
    "double-click-preview",
    "settings-interface",
    text.doubleClick.title,
    [
      "double click",
      "in-app",
      "system",
      "folder",
      "preview",
      "previewer",
      "built-in",
      "open file",
      "lightbox",
      "images",
      "videos",
      "audio",
      "documents",
      "text",
      "code",
      "archives",
      "executables",
      "confirm",
    ],
    { elementId: "settings-double-click-preview" },
  ),
  entry(
    "size-totals",
    "settings-interface",
    text.showSizeTotals,
    ["size", "total", "bytes", "headers", "groups", "downloads", "pending", "torrents", "feeds", "interface"],
    { elementId: "settings-size-totals" },
  ),
  entry(
    "pick-full-page",
    "settings-interface",
    text.pickInFullPage,
    ["picker", "full page", "channel", "playlist", "account", "interface"],
    { elementId: "settings-pick-in-full-page" },
  ),
  entry(
    "prefetch-profiles",
    "settings-interface",
    text.prefetchProfiles,
    ["prefetch", "pre-fetch", "profiles", "needs attention", "pending", "automatic"],
    { elementId: "settings-prefetch-profiles" },
  ),

  // Browser & Capture
  entry("browser-extension", "settings-browser", text.browser.title, ["extension", "zen", "firefox", "handover", "intercept", "repair", "seen"]),
  entry("take-browser-downloads", "settings-browser", text.browser.take, ["take", "adopt", "leave", "intercept", "browser downloads", "alt", "direct"]),
  entry("watch-clipboard", "settings-adding", text.watchClipboard, ["clipboard", "copy", "watch", "capture", "links"]),
  entry(
    "clipboard-shortcut",
    "settings-adding",
    text.clipboardShortcut,
    ["shortcut", "hotkey", "ctrl+alt+d", "clipboard", "key"],
    { elementId: SETTINGS_PLACES.clipboardShortcut },
  ),
  entry("download-right-away", "settings-adding", text.downloadRightAway, ["auto download", "immediate", "right away", "queue"]),
  entry(
    "send-bookmark",
    "settings-adding",
    text.browserBookmark,
    ["bookmark", "bookmarklet", "send to tsundoku", "browser"],
    { elementId: SETTINGS_PLACES.sendPage },
  ),
  entry(
    "send-buttons",
    "settings-adding",
    text.sendButtons,
    ["userscript", "tampermonkey", "violentmonkey", "instagram", "youtube", "x"],
    { elementId: SETTINGS_PLACES.sendButtons },
  ),
  entry("click-n-load", "settings-adding", text.clickNLoad, ["clicknload", "click'n'load", "filecrypt", "jdownloader", "9666"]),

  // Accounts
  entry(
    "sign-ins-sites",
    "settings-sign-ins",
    text.signIns.siteSignIns,
    ["site", "login", "sign in", "cookies.txt", "import", "webview", "exhentai", "account"],
  ),
  entry("sign-ins-pixiv", "settings-sign-ins", text.signIns.pixiv, ["pixiv", "login", "account", "warning", "messages", "oauth"]),
  entry("sign-ins-fanbox", "settings-sign-ins", text.signIns.fanbox, ["fanbox", "pixiv", "login", "account", "supporter"]),
  entry("cookies", "settings-cookies", text.cookies, ["cookies", "browser", "firefox", "zen", "chrome", "edge", "signed in", "age"]),
  entry("passwords", "settings-passwords", text.passwords, ["password", "passwords", "past passwords", "archive", "mega", "vimeo"]),

  // Downloads
  entry("download-folder", "settings-downloads", text.folder, ["folder", "directory", "save in", "destination", "default folder"]),
  entry(
    "clean-up-empty-folders",
    "settings-downloads",
    text.cleanUpEmptyFolders,
    ["empty", "folders", "clean", "cleanup", "prune", "remove", "maintenance", "download folder"],
    { elementId: "settings-clean-up-empty-folders" },
  ),
  entry(
    "preferred-hosts",
    "settings-downloads",
    text.preferredHosts.label,
    ["mirror", "mirrors", "host", "hosts", "preferred", "priority", "order", "mediafire", "mega", "multiup"],
    { elementId: "settings-preferred-hosts" },
  ),
  entry("downloads-concurrency", "settings-downloads", text.atOnce, ["at once", "concurrent", "per site", "parallel", "downloads"]),
  entry("default-preset", "settings-downloads", text.defaultPreset, ["preset", "quality", "format", "video", "audio"]),
  entry("download-rate-limit", "settings-downloads", text.rateLimit, ["speed limit", "bandwidth", "throttle", "rate", "kb", "mb"]),
  entry("posts-file-name", "settings-posts", text.posts, ["post", "file name", "template", "placeholder", "account", "date", "tags", "images"]),
  entry(
    "pixiv-banned-tags",
    "settings-posts",
    text.pixivBannedTags,
    ["pixiv", "banned", "tags", "block", "filter", "hide", "exclude", "wildcard", "feeds", "picker"],
    { elementId: "settings-pixiv-banned-tags" },
  ),
  entry("windows-long-paths", "settings-posts", strings.settings.longPaths.title, ["long paths", "max_path", "260", "windows", "truncate", "uac"]),
  entry("archives", "settings-archives", text.archives, ["archive", "unpack", "extract", "zip", "rar", "7z", "recycle bin"]),
  entry("inspect-remote-zip", "settings-archives", text.inspectRemoteZip, [
    "remote archive",
    "remote zip",
    "inspect",
    "peek",
    "range",
    "selective",
    "zip",
    "7z",
    "rar",
    "archive",
  ]),
  entry("watched", "settings-watched", text.watched, ["feeds", "follow", "rss", "watched", "schedule", "check automatically", "new items start", "show new items once checks finish", "check in progress", "dormant", "inactive", "wake up", "unticked", "ticked", "daily"]),

  // Torrents
  entry("torrents-seeding", "settings-torrents", text.torrentsSeeding, ["seed", "seeding", "ratio", "hours", "extracted archives", "cleanup"]),
  entry("torrents-speed", "settings-torrents-speed", text.torrentsSpeed, ["speed limit", "download limit", "upload limit", "torrents at once", "queue"]),
  entry("torrents-root", "settings-torrents-folders", text.torrentRoot, ["torrent folder", "root", "seed folder", "seeding", "drive"]),
  entry("torrents-unfinished", "settings-torrents-folders", text.unfinished, ["unfinished", "incomplete", "temp folder", "move"]),
  entry("torrents-watch-folder", "settings-torrents-folders", text.fromFolder, [".torrent", "watch folder", "auto add", "recycle"]),
  entry("torrents-open-with", "settings-torrents-folders", text.openWith, ["magnet", ".torrent", "handler", "default apps", "file association"]),
  entry(
    "torrents-health",
    "settings-torrents-advanced",
    text.healthColors,
    ["health", "slow below", "for at least", "stalled", "no peers", "amber", "red"],
    { elementId: "settings-slow-below", expandTorrentGroup: "health" },
  ),
  entry(
    "torrents-connection",
    "settings-torrents-advanced",
    text.connection,
    ["port", "upnp", "nat-pmp", "dht", "lpd", "local peer discovery", "encryption", "peers", "firewall"],
    { elementId: "settings-torrent-port", expandTorrentGroup: "connection" },
  ),
  entry(
    "torrents-proxy",
    "settings-torrents-advanced",
    text.socks5Proxy,
    ["proxy", "socks5", "vpn", "host", "port", "username", "password"],
    { elementId: "settings-proxy-host", expandTorrentGroup: "proxy" },
  ),

  // Advanced
  entry("pacing", "settings-pacing", text.pacing, ["pacing", "instagram", "x", "pixiv", "tumblr", "fanbox", "hourly limit", "cooldown", "delay"]),
  entry("file-types", "settings-file-types", text.fileTypes, ["file types", "extensions", "video", "image", "audio", "archive", "disc", "subtitle"]),
  entry(
    "virtualize-above",
    "settings-performance",
    text.virtualizeAbove,
    ["virtualize", "virtualization", "performance", "scrolling", "threshold", "lists", "300"],
    { elementId: "virtualize-above" },
  ),
  entry("tools", "settings-tools", text.tools, ["yt-dlp", "gallery-dl", "ffmpeg", "deno", "nightly", "stable", "update", "caches"]),
  entry("data-folder", "settings-data", text.dataFolder, ["data folder", "appdata", "settings", "database"], {
    elementId: "settings-data-folder",
  }),
  entry(
    "debug-log",
    "settings-data",
    text.debugLog,
    ["debug", "log", "logging", "verbose", "troubleshoot", "diagnostics", "export", "privacy", "redact", "share", "bug report", "zip"],
    {
      elementId: "settings-debug-log",
    },
  ),
  entry("backup", "settings-data", text.backup, ["backup", "back up", "restore", "export", "import", "zip"], {
    elementId: "settings-backup",
  }),
  entry("removed-links", "settings-data", text.removedLinks, ["removed", "removed before", "pending", "clear", "cleanup"], {
    elementId: "settings-removed-links",
  }),

  // Info
  entry("about", "settings-about", text.about, ["version", "update", "what's new", "libtorrent", "changelog", "portable"]),
  entry(
    "whats-new-auto-open",
    "settings-about",
    strings.whatsNew.autoOpen,
    ["what's new", "changelog", "release notes", "auto open", "after updating", "toast", "modal"],
    { elementId: "settings-whats-new-auto-open" },
  ),
  entry("shortcuts", "settings-shortcuts", text.keyboardShortcuts, ["keyboard", "shortcuts", "ctrl+v", "ctrl+l", "hotkeys"]),
  entry("supported-sites", "settings-sites", text.sites.title, ["supported sites", "extractors", "sites", "signed in"]),
]

function entryScore(item: SettingsSearchEntry, tokens: readonly string[]): number {
  const title = item.title.toLowerCase()
  const section = item.sectionTitle.toLowerCase()
  const tab = item.tabTitle.toLowerCase()
  const keywords = item.keywords.map((keyword) => keyword.toLowerCase())

  let score = 0
  for (const token of tokens) {
    if (title === token) score += 120
    else if (title.startsWith(token)) score += 90
    else if (title.includes(token)) score += 60
    else if (section.includes(token)) score += 40
    else if (keywords.some((keyword) => keyword === token || keyword.startsWith(token))) score += 30
    else if (keywords.some((keyword) => keyword.includes(token))) score += 20
    else if (tab.includes(token)) score += 10
    else return -1
  }
  return score
}

/** Matches settings across all tabs by title, section, tab, and keywords, ranked by relevance. */
export function searchSettings(query: string): SettingsSearchEntry[] {
  const tokens = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((token) => token.length > 0)
  if (tokens.length === 0) return []

  const ranked: { entry: SettingsSearchEntry; score: number }[] = []
  for (const item of SETTINGS_SEARCH_INDEX) {
    const score = entryScore(item, tokens)
    if (score >= 0) ranked.push({ entry: item, score })
  }
  ranked.sort((first, second) => second.score - first.score)
  return ranked.map((item) => item.entry)
}

/** Views whose `<Page>` header exposes a context-aware quick-settings gear popover. */
export type QuickSettingsViewId = "queue" | "pending" | "torrents" | "watched" | "history"

/** Settings surfaced inside per-view quick-settings popovers (`ViewSettingsPopover`). */
export type QuickSettingControlId =
  | "showSizeTotals"
  | "unpackArchives"
  | "inspectRemoteZip"
  | "doubleClickGlobal"
  | "confirmLaunchExecutables"
  | "switchWhenItemsArrive"
  | "switchToFeedsWhenFound"
  | "notifyFailures"
  | "notifyFinished"
  | "downloadRightAway"
  | "pickInFullPage"
  | "prefetchProfiles"
  | "seedingMode"
  | "unfinishedOn"
  | "fromFolderOn"
  | "openMagnets"
  | "openTorrentFiles"
  | "newItemsStart"
  | "watchedScheduleMode"
  | "notifyNew"

export interface ViewQuickSettingsConfig {
  view: QuickSettingsViewId
  settingsSection: SettingsSectionId
  controls: readonly QuickSettingControlId[]
}

/** Centralized mapping of each working view's quick-settings controls and full Settings destination. */
export const VIEW_QUICK_SETTINGS: Record<QuickSettingsViewId, ViewQuickSettingsConfig> = {
  queue: {
    view: "queue",
    settingsSection: "settings-downloads",
    controls: [
      "showSizeTotals",
      "unpackArchives",
      "inspectRemoteZip",
      "doubleClickGlobal",
      "switchWhenItemsArrive",
      "notifyFailures",
      "notifyFinished",
    ],
  },
  pending: {
    view: "pending",
    settingsSection: "settings-adding",
    controls: [
      "showSizeTotals",
      "downloadRightAway",
      "pickInFullPage",
      "prefetchProfiles",
      "inspectRemoteZip",
      "switchWhenItemsArrive",
    ],
  },
  torrents: {
    view: "torrents",
    settingsSection: "settings-torrents",
    controls: [
      "showSizeTotals",
      "seedingMode",
      "unfinishedOn",
      "fromFolderOn",
      "openMagnets",
      "openTorrentFiles",
      "switchWhenItemsArrive",
    ],
  },
  watched: {
    view: "watched",
    settingsSection: "settings-watched",
    controls: [
      "newItemsStart",
      "watchedScheduleMode",
      "notifyNew",
      "switchToFeedsWhenFound",
    ],
  },
  history: {
    view: "history",
    settingsSection: "settings-interface",
    controls: ["doubleClickGlobal", "confirmLaunchExecutables"],
  },
}

/** Returns the quick-settings configuration for `view`, or `null` for views without a quick-settings popover. */
export function quickSettingsForView(view: ViewId): ViewQuickSettingsConfig | null {
  if (view === "queue" || view === "pending" || view === "torrents" || view === "watched" || view === "history") {
    return VIEW_QUICK_SETTINGS[view]
  }
  return null
}
