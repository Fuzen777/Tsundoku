import { createContext, useContext } from "react"
import {
  FolderTree,
  History,
  Inbox,
  ListVideo,
  Magnet,
  Rss,
  Settings,
  SlidersHorizontal,
  type LucideIcon,
} from "lucide-react"
import type { CookieSource } from "./bindings/CookieSource"
import type { ExplainTarget } from "./bindings/ExplainTarget"
import type { FolderRule } from "./bindings/FolderRule"
import type { PreviewSource } from "./bindings/PreviewSource"
import type { LinkFilesRead } from "./linkFiles"
import type { MultiImageRequest } from "./multiImagePreview"
import { strings } from "./strings"
import type { RuleFilter } from "./views/rules/ruleFilters"

export type ViewId = "queue" | "pending" | "torrents" | "watched" | "history" | "presets" | "rules" | "settings"

export interface NavItem {
  id: ViewId
  label: string
  icon: LucideIcon
}

/** The views, as tabs along the top of the window (`ViewTabs`). */
export const mainNavItems: readonly NavItem[] = [
  { id: "queue", label: strings.nav.queue, icon: ListVideo },
  { id: "pending", label: strings.nav.pending, icon: Inbox },
  { id: "torrents", label: strings.nav.torrents, icon: Magnet },
  { id: "watched", label: strings.nav.watched, icon: Rss },
  { id: "history", label: strings.nav.history, icon: History },
  { id: "presets", label: strings.nav.presets, icon: SlidersHorizontal },
  { id: "rules", label: strings.nav.rules, icon: FolderTree },
]

/** Settings, at the right end of the views' tabs. */
export const settingsNavItem: NavItem = {
  id: "settings",
  label: strings.nav.settings,
  icon: Settings,
}

export type SettingsTabId = "general" | "browserCapture" | "accounts" | "downloads" | "torrents" | "advanced" | "info"

/** Settings' sections in display order inside each horizontal tab, as the sidebar lists them while that tab is open. */
export const SETTINGS_SECTIONS = [
  { id: "settings-appearance", title: strings.settings.appearance, tab: "general" },
  { id: "settings-background", title: strings.settings.backgroundShort, tab: "general" },
  { id: "settings-notifications", title: strings.settings.notifications, tab: "general" },
  { id: "settings-interface", title: strings.settings.interfaceBehavior, tab: "general" },
  { id: "settings-browser", title: strings.settings.browser.title, tab: "browserCapture" },
  { id: "settings-adding", title: strings.settings.adding, tab: "browserCapture" },
  { id: "settings-sign-ins", title: strings.settings.signIns.title, tab: "accounts" },
  { id: "settings-cookies", title: strings.settings.cookies, tab: "accounts" },
  { id: "settings-passwords", title: strings.settings.passwords, tab: "accounts" },
  { id: "settings-downloads", title: strings.settings.downloads, tab: "downloads" },
  { id: "settings-posts", title: strings.settings.posts, tab: "downloads" },
  { id: "settings-archives", title: strings.settings.archives, tab: "downloads" },
  { id: "settings-watched", title: strings.settings.watched, tab: "downloads" },
  { id: "settings-torrents", title: strings.settings.torrentsSeeding, tab: "torrents" },
  { id: "settings-torrents-speed", title: strings.settings.torrentsSpeed, tab: "torrents" },
  { id: "settings-torrents-folders", title: strings.settings.torrentsFolders, tab: "torrents" },
  { id: "settings-torrents-advanced", title: strings.settings.torrentsAdvanced, tab: "torrents" },
  { id: "settings-pacing", title: strings.settings.pacing, tab: "advanced" },
  { id: "settings-file-types", title: strings.settings.fileTypes, tab: "advanced" },
  { id: "settings-performance", title: strings.settings.performance, tab: "advanced" },
  { id: "settings-tools", title: strings.settings.tools, tab: "advanced" },
  { id: "settings-data", title: strings.settings.dataMaintenance, tab: "advanced" },
  { id: "settings-about", title: strings.settings.about, tab: "info" },
  { id: "settings-shortcuts", title: strings.settings.keyboardShortcuts, tab: "info" },
  { id: "settings-sites", title: strings.settings.sites.title, tab: "info" },
] as const satisfies readonly { id: string; title: string; tab: SettingsTabId }[]

export type SettingsSectionId = (typeof SETTINGS_SECTIONS)[number]["id"]

/** Places in Settings that another view sends the user to, as the IDs of their elements. */
export const SETTINGS_PLACES = {
  clipboardShortcut: "settings-clipboard-shortcut",
  sendPage: "settings-send-page",
  sendButtons: "settings-send-buttons",
} as const

export type SettingsPlace = (typeof SETTINGS_PLACES)[keyof typeof SETTINGS_PLACES] | SettingsSectionId

/** Whether a place is one of Settings' sections, which opens at its top, rather than a control in one. */
export function isSettingsSection(place: SettingsPlace): place is SettingsSectionId {
  return SETTINGS_SECTIONS.some((section) => section.id === place)
}

/** A place Settings was asked to open at: a new object each time, so asking again scrolls there again. */
export interface SettingsTarget {
  place: SettingsPlace
}

/** What any view can ask of the app around it. */
export interface AppActions {
  /** Opens a view; Settings at a place in it (a section or a control), when one is given. */
  navigate: (view: ViewId, place?: SettingsPlace) => void
  /** Fetches a link's preview, as a dropped link's is, and keeps it as the add bar's field's text. */
  showLink: (link: string) => void
  /** Shows a pending link that lists several items in the preview card, to pick from: once what's picked joins the
   * queue, or it's watched, the pending link leaves Pending. */
  pickFromPending: (id: number, link: string, cookieSource?: CookieSource | null) => void
  /** The pending link whose picker shows above Pending, which Needs Attention leaves out while it does. */
  openPickerId: number | null
  /** Adds what the clipboard holds, as the add bar's Paste Link does: one link's preview, or several links to
   * Pending. With no link there, the add bar says so. */
  pasteFromClipboard: () => Promise<void>
  /** Adds links read from files to Pending, as a dropped file's are (asking first for many), or says why there were
   * none. */
  addFileLinks: (read: LinkFilesRead) => void
  /** Opens the history at a watched source's downloads: its Source filter set, the others cleared. */
  showWatchedDownloads: (sourceId: number) => void
  /** Opens Rules with a quick filter chip pre-selected (such as Torrent Rules from Torrents) or a pre-filled draft rule. */
  showRules: (filter: RuleFilter) => void
  /** Opens Rules with a pre-filled rule editor draft (`Create Rule…` from the quality picker). */
  createRule: (draft: FolderRule) => void
  /** Opens Presets with `presetId` selected (`Open Presets` toast after Save as Preset…). */
  showPreset: (presetId: string) => void
  /** Opens the What's New dialog to browse every version's changes. */
  showWhatsNew: () => void
  /** Opens the Update Offer dialog for an available Tsundoku update. */
  showUpdateOffer: () => void
  /** Opens Tsundoku's built-in file previewer lightbox for a completed download or torrent file. */
  previewFile: (source: PreviewSource) => void
  /** Opens the full-window multi-image gallery lightbox for a post across any view. */
  previewImages: (request: MultiImageRequest) => void
  /** Opens the in-place **Explain Rule Match** modal for a stored item without losing scroll position. */
  explainRule: (target: ExplainTarget) => void
  /** Navigates to Rules, clears filters, scrolls to `#rule-N`, and opens that rule's editor. */
  editRuleNumber: (ruleNumber: number) => void
  /** Navigates to Rules and opens a built-in skip rule (`Skip from Clipboard` / `Leave to Browser`). */
  editSkipRule: (which: "skipClipboard" | "leaveBrowser") => void
  /** Navigates to Rules → Test a Link pre-filled with `link`. */
  testLinkInRules: (link: string) => void
}

/** What the history opens showing, when another view sends the user there: a new object each time, so the history
 * starts again from it. */
export interface HistoryTarget {
  watchedSource?: number
  /** What it's searched for, and when that was asked, so that asking again starts it again. */
  search?: { text: string; askedAt: number }
}

/** What Rules opens filtered to or editing, when another view sends the user there: a new object each time. */
export interface RulesTarget {
  filter: RuleFilter
  draftRule?: FolderRule
  editRuleNumber?: number
  editSkipRule?: "skipClipboard" | "leaveBrowser"
  testLink?: string
}

/** What Presets opens selecting, when another view sends the user there: a new object each time. */
export interface PresetsTarget {
  presetId: string
}

export const AppActionsContext = createContext<AppActions>({
  navigate: () => {},
  showLink: () => {},
  pickFromPending: () => {},
  openPickerId: null,
  pasteFromClipboard: () => Promise.resolve(),
  addFileLinks: () => {},
  showWatchedDownloads: () => {},
  showRules: () => {},
  createRule: () => {},
  showPreset: () => {},
  showWhatsNew: () => {},
  showUpdateOffer: () => {},
  previewFile: () => {},
  previewImages: () => {},
  explainRule: () => {},
  editRuleNumber: () => {},
  editSkipRule: () => {},
  testLinkInRules: () => {},
})

export function useAppActions(): AppActions {
  return useContext(AppActionsContext)
}
