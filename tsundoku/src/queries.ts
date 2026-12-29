import { useCallback, useRef, useState } from "react"
import {
  keepPreviousData,
  useInfiniteQuery,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query"
import {
  clearBrowserSeen,
  detectTools,
  dismissWhatsNew,
  getAddingOptions,
  getClickNLoadStatus,
  getBrowserCookieSources,
  getBrowserSeen,
  getBrowserStatus,
  getActiveSiteSignIn,
  getFanboxSignIn,
  getPaused,
  getPixivAccount,
  getPixivWarningStatus,
  getSiteSignIns,
  getAppInfo,
  getAppearanceOptions,
  getBackgroundOptions,
  getDebugLogStatus,
  getDefaultDownloadFolder,
  getDownloadDestination,
  getDownloadDestinations,
  getDownloadFiles,
  getDownloadLog,
  getDownloadOptions,
  getTorrentOptions,
  getTorrentFolderStatus,
  getTorrentHandlersStatus,
  getTorrentNetworkStatus,
  getPastPasswordCount,
  getLeftOutFiles,
  getLeftOutSharedFiles,
  getFirstRunOptions,
  getFolderRules,
  getExactBandwidthStatus,
  getLongPathsStatus,
  getFileTypes,
  resetFileTypes,
  saveFileTypes,
  getListArrangements,
  getNavigationOptions,
  getPickerLayouts,
  getMirrorHosts,
  getSupportedSites,
  getRuleSuggestions,
  getRuleCookiesFrom,
  getRuleExamples,
  getHistoryFilters,
  getHistoryDataSize,
  getHistoryGroups,
  getHistoryInsights,
  getHistoryPage,
  getHistorySize,
  getVideoDownloads,
  getPresetArguments,
  getPendingLinks,
  getRemovedLinksCount,
  getTorrents,
  getTorrentDetails,
  getPresetsOverview,
  getPackages,
  getReleaseNotes,
  getQueueItems,
  getRulePreset,
  getRulePresets,
  getWatchedOptions,
  getWatchedSources,
  getWatchedPictureChoices,
  previewWatchedFolder,
  setWatchedSiteDisabled,
  setWatchedSourceDisabled,
  setWatchedSourcePinned,
  getRuleRightAway,
  getRuleInspectRemoteZip,
  getRuleSkipClipboard,
  getRuleTakeBrowser,
  getRuleUnpacking,
  getRuleTrial,
  getSkipRules,
  getToolDownloads,
  getToolsNeedSetup,
  getToolsOverview,
  getWhatsNew,
  getLibtorrentRelease,
  queryKeys,
  repairBrowserConnection,
  saveAddingOptions,
  saveAppearanceOptions,
  saveBackgroundOptions,
  saveNavigationOptions,
  saveDebugLogMode,
  saveDebugLogVerbose,
  saveDownloadOptions,
  saveTorrentOptions,
  saveListArrangements,
  savePickerLayouts,
  saveWatchedOptions,
  saveWhatsNewOptions,
  setBrowserOptions,
  setPaused,
  togglePaused,
  toggleTransfersPaused,
} from "./api"
import { DEFAULT_FILE_TYPES } from "./fileTypes"
import type { FileType } from "./bindings/FileType"
import { folderFromGroup, ruleGroup, STORED_ORDER, type GroupPlace } from "./arrange"
import { DEFAULT_PICKER_LAYOUTS, sizeStep } from "./pickerLayout"
import { DEFAULT_WATCHED_ARRANGEMENT, LATEST_DOWNLOADS, latestDownloadsQuery } from "./watchedSources"
import { DEFAULT_HISTORY_ARRANGEMENT } from "./historyList"
import { DEFAULT_TORRENT_ARRANGEMENT } from "./torrentList"
import { ruleLabel } from "./views/rules/ruleLabels"
import type { AddingSettings } from "./bindings/AddingSettings"
import type { AppearanceSettings } from "./bindings/AppearanceSettings"
import type { BackgroundSettings } from "./bindings/BackgroundSettings"
import type { BrowserSettings } from "./bindings/BrowserSettings"
import type { DebugLogMode } from "./bindings/DebugLogMode"
import type { Destination } from "./bindings/Destination"
import type { DestinationQuery } from "./bindings/DestinationQuery"
import type { DownloadSettings } from "./bindings/DownloadSettings"
import type { FolderFrom } from "./bindings/FolderFrom"
import type { FolderRule } from "./bindings/FolderRule"
import type { HistoryArrangement } from "./bindings/HistoryArrangement"
import type { DoubleClickSettings } from "./bindings/DoubleClickSettings"
import type { HistoryQuery } from "./bindings/HistoryQuery"
import type { ListArrangement } from "./bindings/ListArrangement"
import type { ListArrangements } from "./bindings/ListArrangements"
import type { NavigationSettings } from "./bindings/NavigationSettings"
import type { Paused } from "./bindings/Paused"
import type { PickerLayout } from "./bindings/PickerLayout"
import type { PickerLayouts } from "./bindings/PickerLayouts"
import type { Preset } from "./bindings/Preset"
import type { PresetsOverview } from "./bindings/PresetsOverview"
import type { RulePreset } from "./bindings/RulePreset"
import type { RulePresetQuery } from "./bindings/RulePresetQuery"
import type { SeenDownload } from "./bindings/SeenDownload"
import type { ToolCaches } from "./bindings/ToolCaches"
import type { ToolStatus } from "./bindings/ToolStatus"
import type { ToolsOverview } from "./bindings/ToolsOverview"
import type { UpdateChannel } from "./bindings/UpdateChannel"
import type { WhatsNew } from "./bindings/WhatsNew"
import type { WhatsNewSettings } from "./bindings/WhatsNewSettings"
import type { VideoInfo } from "./bindings/VideoInfo"
import type { TorrentArrangement } from "./bindings/TorrentArrangement"
import type { WatchedArrangement } from "./bindings/WatchedArrangement"
import type { WatchedSettings } from "./bindings/WatchedSettings"
import { describeDownloadError, describeFileTypeError, type ErrorDescription } from "./errors"
import { presentWatched, releaseHold } from "./heldChecks"
import { applyAppearance } from "./theme"
import { whenThemeRevealCovers } from "@fuzen/ui/core"

/*
  React Query hooks over api.ts. The tool queries never go stale on their own: they change only through the app's
  actions, which update them here, or the core's tools-changed event (main.tsx).
*/

/** The running app's version and backdrop. main.tsx reads it before the first render, so it's always there. */
export function useAppInfo() {
  return useQuery({ queryKey: queryKeys.appInfo, queryFn: getAppInfo, staleTime: Infinity })
}

/** Whether to show the first-run setup. main.tsx reads it before the first render. */
export function useToolsNeedSetup() {
  return useQuery({ queryKey: queryKeys.toolsNeedSetup, queryFn: getToolsNeedSetup, staleTime: Infinity })
}

/** The first-run choices. Saving them sets `needed` to false here, which moves the setup on to the tools. */
export function useFirstRunOptions() {
  return useQuery({ queryKey: queryKeys.firstRunOptions, queryFn: getFirstRunOptions, staleTime: Infinity })
}

export function useToolsOverview() {
  return useQuery({ queryKey: queryKeys.toolsOverview, queryFn: getToolsOverview, staleTime: Infinity })
}

export function useDetectedTools() {
  return useQuery({ queryKey: queryKeys.detectedTools, queryFn: detectTools, staleTime: Infinity })
}

export function useToolDownloads() {
  return useQuery({ queryKey: queryKeys.toolDownloads, queryFn: getToolDownloads, staleTime: Infinity })
}

/** Leaves the first-run setup for the app, with the tools' statuses read afresh. */
export function useFinishSetup() {
  const queryClient = useQueryClient()
  return useCallback(() => {
    void queryClient.invalidateQueries({ queryKey: queryKeys.toolsOverview })
    queryClient.setQueryData(queryKeys.toolsNeedSetup, false)
  }, [queryClient])
}

/** Puts a tool's status, as an action returned it, into the overview. */
export function useStoreToolStatus() {
  const queryClient = useQueryClient()
  return useCallback(
    (status: ToolStatus) => {
      queryClient.setQueryData<ToolsOverview>(
        queryKeys.toolsOverview,
        (overview) =>
          overview && { ...overview, tools: overview.tools.map((tool) => (tool.id === status.id ? status : tool)) },
      )
    },
    [queryClient],
  )
}

export function useStoreToolCaches() {
  const queryClient = useQueryClient()
  return useCallback(
    (caches: ToolCaches) => {
      queryClient.setQueryData<ToolsOverview>(queryKeys.toolsOverview, (overview) => overview && { ...overview, caches })
    },
    [queryClient],
  )
}

export function useStoreYtDlpChannel() {
  const queryClient = useQueryClient()
  return useCallback(
    (channel: UpdateChannel) => {
      queryClient.setQueryData<ToolsOverview>(
        queryKeys.toolsOverview,
        (overview) => overview && { ...overview, ytDlpChannel: channel },
      )
    },
    [queryClient],
  )
}

export function usePresets() {
  return useQuery({ queryKey: queryKeys.presets, queryFn: getPresetsOverview, staleTime: Infinity })
}

export function usePackages() {
  return useQuery({ queryKey: queryKeys.packages, queryFn: getPackages, staleTime: Infinity })
}

/** Puts the presets, as an action returned them, in place. A preset's folder can change where a download goes. */
export function useStorePresets() {
  const queryClient = useQueryClient()
  return useCallback(
    (overview: PresetsOverview) => {
      queryClient.setQueryData(queryKeys.presets, overview)
      refreshDestinations(queryClient)
      // A rule's preset may have been deleted.
      void queryClient.invalidateQueries({ queryKey: queryKeys.rulePreset })
    },
    [queryClient],
  )
}

/** Settings → File Types: the defaults until they're read, so a list's types never show empty. */
export function useFileTypes(): readonly FileType[] {
  return useQuery({ queryKey: queryKeys.fileTypes, queryFn: getFileTypes, staleTime: Infinity }).data ?? DEFAULT_FILE_TYPES
}

/** How long Saved shows once a change went through. */
const SAVED_SHOWN_FOR_MS = 2500

/** Saves the file types as they change, or puts the defaults back, with the error of the last save and whether one
 * just went through (Saved, for a moment). Where downloads go may change with them, so it's asked again. */
export function useSaveFileTypes() {
  const queryClient = useQueryClient()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const [saved, setSaved] = useState(false)
  const savedTimer = useRef<number | undefined>(undefined)
  const run = async (write: () => Promise<FileType[]>) => {
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.fileTypes, await write())
      setSaved(true)
      window.clearTimeout(savedTimer.current)
      savedTimer.current = window.setTimeout(() => setSaved(false), SAVED_SHOWN_FOR_MS)
      refreshDestinations(queryClient)
      return true
    } catch (caught) {
      setError(describeFileTypeError(caught))
      return false
    }
  }
  return {
    save: (types: FileType[]) => run(() => saveFileTypes(types)),
    reset: () => run(resetFileTypes),
    error,
    saved,
  }
}

export function useFolderRules() {
  return useQuery({ queryKey: queryKeys.folderRules, queryFn: getFolderRules, staleTime: Infinity })
}

/** Asks again where downloads go, after the rules, the presets or the download folder changed: the preview card's and
 * Pending's folders, and the torrents', which come with them. */
export function refreshDestinations(queryClient: QueryClient) {
  void queryClient.invalidateQueries({ queryKey: queryKeys.downloadDestination })
  void queryClient.invalidateQueries({ queryKey: queryKeys.ruleTrial })
  void queryClient.invalidateQueries({ queryKey: queryKeys.torrents })
}

/** Where a download would go, kept while the next answer loads so the preview card doesn't flicker. */
export function useDownloadDestination(
  video: VideoInfo,
  presetId: string | null,
  enabled = true,
  ruleId: string | null = null,
) {
  return useQuery(destinationQuery({ video, presetId, enabled, ruleId }))
}

/** Live Save In folder preview for a watched source or listing being watched. Refreshed automatically by
 * `refreshDestinations` when rules, presets, file types, or the download folder change. */
export function useWatchedFolderPreview({
  sourceId,
  sampleVideo,
  sampleIndex,
  folder,
  presetId,
  refreshKey = null,
  enabled = true,
}: {
  sourceId: number | null
  sampleVideo: VideoInfo | null
  sampleIndex: number
  folder: string
  presetId: string | null
  refreshKey?: number | null
  enabled?: boolean
}) {
  return useQuery({
    queryKey: [
      ...queryKeys.downloadDestination,
      "watched",
      sourceId,
      sampleVideo?.site ?? null,
      sampleVideo?.videoId ?? null,
      sampleIndex,
      folder,
      presetId,
      refreshKey,
    ],
    queryFn: () =>
      previewWatchedFolder({
        sourceId,
        sampleVideo,
        sampleIndex,
        folder: folder.trim() || null,
        presetId,
      }),
    placeholderData: keepPreviousData,
    enabled: enabled && (sourceId !== null || sampleVideo !== null),
  })
}

/** A download whose folder is asked: the video, the preset it would start with (none for a post or a file host's
 * files), and the rule picked for it, if any. */
export interface DestinationRequest {
  video: VideoInfo
  presetId: string | null
  enabled: boolean
  ruleId?: string | null
}

/** Deduplicates enabled destination requests into one batch query plus a slot-to-key lookup array. */
export function planDestinationBatch(requests: readonly DestinationRequest[]): {
  keys: (string | null)[]
  uniqueKeys: string[]
  uniqueQueries: DestinationQuery[]
  batchKey: string
} {
  const keys: (string | null)[] = []
  const uniqueKeys: string[] = []
  const uniqueQueries: DestinationQuery[] = []
  const seen = new Set<string>()
  for (const request of requests) {
    if (!request.enabled) {
      keys.push(null)
      continue
    }
    const ruleId = request.ruleId ?? null
    const key = `${request.video.site}\0${request.video.videoId}\0${request.presetId ?? ""}\0${ruleId ?? ""}`
    keys.push(key)
    if (!seen.has(key)) {
      seen.add(key)
      uniqueKeys.push(key)
      uniqueQueries.push({ video: request.video, presetId: request.presetId, ruleId })
    }
  }
  return { keys, uniqueKeys, uniqueQueries, batchKey: uniqueKeys.join("\n") }
}

/** Where several downloads would go, in the order asked, each undefined until it's known, resolved in one batch call. */
export function useDownloadDestinations(requests: readonly DestinationRequest[]): (Destination | undefined)[] {
  const { keys, uniqueKeys, uniqueQueries, batchKey } = planDestinationBatch(requests)
  const { data } = useQuery({
    queryKey: [...queryKeys.downloadDestination, "batch", batchKey],
    queryFn: async () => {
      const answers = await getDownloadDestinations(uniqueQueries)
      return new Map(uniqueKeys.map((key, index) => [key, answers[index]]))
    },
    placeholderData: keepPreviousData,
    enabled: uniqueQueries.length > 0,
  })
  return keys.map((key) => (key === null ? undefined : data?.get(key)))
}

function destinationQuery({ video, presetId, enabled, ruleId = null }: DestinationRequest) {
  return {
    queryKey: [...queryKeys.downloadDestination, video.site, video.videoId, presetId, ruleId],
    queryFn: () => getDownloadDestination(video, presetId, ruleId),
    placeholderData: keepPreviousData,
    enabled,
  }
}

/** The files of a post its downloads left out (`getLeftOutFiles`), asked only for a post downloaded before. */
export function useLeftOutFiles(video: VideoInfo, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.leftOutFiles, video.site, video.videoId],
    queryFn: () => getLeftOutFiles(video),
    enabled,
  })
}

/** The files of a shared folder its downloads didn't take (`getLeftOutSharedFiles`), asked only for a folder downloaded
 * before. */
export function useLeftOutSharedFiles(video: VideoInfo, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.leftOutSharedFiles, video.site, video.videoId],
    queryFn: () => getLeftOutSharedFiles(video),
    enabled,
  })
}

/** Whether a rule makes copied and sent links of a video start once read, and which rule: null when Settings decides. */
export function useRuleRightAway(video: VideoInfo | null, presetId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.ruleRightAway, video?.site, video?.videoId, presetId],
    queryFn: () => (video ? getRuleRightAway(video, presetId) : null),
    enabled: enabled && video !== null,
  })
}

/** Whether a rule overrides Settings → Browser → Take Browser Downloads, and which rule: null when Settings decides. */
export function useRuleTakeBrowser(video: VideoInfo | null, presetId: string | null, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.ruleTakeBrowser, video?.site, video?.videoId, presetId],
    queryFn: () => (video ? getRuleTakeBrowser(video, presetId) : null),
    enabled: enabled && video !== null,
  })
}

/** Whether a rule overrides Settings → Cookies for matching links, and which rule: null when Settings decides. */
export function useRuleCookiesFrom(
  video: VideoInfo | null,
  presetId: string | null,
  enabled: boolean,
  ruleId: string | null = null,
) {
  return useQuery({
    queryKey: [...queryKeys.ruleCookiesFrom, video?.site, video?.videoId, presetId, ruleId],
    queryFn: () => (video ? getRuleCookiesFrom(video, presetId, ruleId) : null),
    enabled: enabled && video !== null,
  })
}

/** Built-in Skip from Clipboard and Leave to Browser rules. */
export function useSkipRules() {
  return useQuery({ queryKey: queryKeys.skipRules, queryFn: getSkipRules, staleTime: Infinity })
}

/** Whether the built-in Skip from Clipboard rule ignores a link when Watch Clipboard picks it up. */
export function useRuleSkipClipboard(link: string | null, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.ruleSkipClipboard, link],
    queryFn: () => (link ? getRuleSkipClipboard(link) : false),
    enabled: enabled && Boolean(link),
  })
}

/** Whether a rule unpacks a video's archives, and where, and which rule, the one picked for it (`ruleId`) first: null
 * when Settings → Archives decides. */
export function useRuleUnpacking(
  video: VideoInfo | null,
  presetId: string | null,
  enabled: boolean,
  ruleId: string | null = null,
) {
  return useQuery({
    queryKey: [...queryKeys.ruleUnpacking, video?.site, video?.videoId, presetId, ruleId],
    queryFn: () => (video ? getRuleUnpacking(video, presetId, ruleId) : null),
    enabled: enabled && video !== null,
  })
}

/** Whether a rule overrides Settings → Archives → Inspect Remote ZIP Contents for matching direct `.zip` links. */
export function useRuleInspectRemoteZip(
  video: VideoInfo | null,
  presetId: string | null,
  enabled: boolean,
  ruleId: string | null = null,
) {
  return useQuery({
    queryKey: [...queryKeys.ruleInspectRemoteZip, video?.site, video?.videoId, presetId, ruleId],
    queryFn: () => (video ? getRuleInspectRemoteZip(video, presetId, ruleId) : null),
    enabled: enabled && video !== null,
  })
}

/** What the rules see of a read link and what they make of it besides (`getRuleTrial`), for Rules' Test a Link. Kept
 * while the next answer loads, so the tester doesn't flicker as rules are edited. */
export function useRuleTrial(video: VideoInfo, presetId: string | null, enabled: boolean, ruleId: string | null) {
  return useQuery({
    queryKey: [...queryKeys.ruleTrial, video.site, video.videoId, video.url, presetId, ruleId],
    queryFn: () => getRuleTrial(video, presetId, ruleId),
    placeholderData: keepPreviousData,
    enabled,
  })
}

/** The watched sources, kept current by `watched-changed`. */
export function useWatchedSources() {
  return useQuery({ queryKey: queryKeys.watched, queryFn: async () => presentWatched(await getWatchedSources()), staleTime: Infinity })
}

/** Show What's Found So Far: stops holding back what the running check finds. */
export function useShowFoundSoFar() {
  const queryClient = useQueryClient()
  return () => {
    const sources = releaseHold()
    if (sources) queryClient.setQueryData(queryKeys.watched, sources)
  }
}

/** The pictures a watched source can show instead of its listing's, read once its picture is being picked. */
export function useWatchedPictureChoices(id: number, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.watched, id, "pictures"],
    queryFn: () => getWatchedPictureChoices(id),
    enabled,
  })
}

/** The preset a rule picks for a video, the one picked for it (`ruleId`) first, and which rule: null when none does.
 * Not asked for a post or a file host's files, which have no preset. */
export function useRulePreset(video: VideoInfo, ruleId: string | null = null) {
  return useQuery(rulePresetQuery(video, ruleId))
}

/** Deduplicates eligible (non-post, non-files) videos into one batch rule-preset query. */
export function planRulePresetBatch(
  videos: readonly VideoInfo[],
  ruleIds: readonly (string | null)[] = [],
): {
  keys: (string | null)[]
  uniqueKeys: string[]
  uniqueQueries: RulePresetQuery[]
  batchKey: string
} {
  const keys: (string | null)[] = []
  const uniqueKeys: string[] = []
  const uniqueQueries: RulePresetQuery[] = []
  const seen = new Set<string>()
  for (let index = 0; index < videos.length; index += 1) {
    const video = videos[index]
    if (video.post || video.files) {
      keys.push(null)
      continue
    }
    const ruleId = ruleIds[index] ?? null
    const key = `${video.site}\0${video.videoId}\0${ruleId ?? ""}`
    keys.push(key)
    if (!seen.has(key)) {
      seen.add(key)
      uniqueKeys.push(key)
      uniqueQueries.push({ video, ruleId })
    }
  }
  return { keys, uniqueKeys, uniqueQueries, batchKey: uniqueKeys.join("\n") }
}

/** The presets rules pick for several videos, in the order asked, each with the rule picked for it in `ruleIds`
 * first, if any: undefined until known, null when no rule picks one. Resolved in one batch call. */
export function useRulePresets(
  videos: readonly VideoInfo[],
  ruleIds: readonly (string | null)[] = [],
): (RulePreset | null | undefined)[] {
  const { keys, uniqueKeys, uniqueQueries, batchKey } = planRulePresetBatch(videos, ruleIds)
  const { data } = useQuery({
    queryKey: [...queryKeys.rulePreset, "batch", batchKey],
    queryFn: async () => {
      const answers = await getRulePresets(uniqueQueries)
      return new Map(uniqueKeys.map((key, index) => [key, answers[index]]))
    },
    placeholderData: keepPreviousData,
    enabled: uniqueQueries.length > 0,
  })
  return keys.map((key) => (key === null ? undefined : data?.get(key)))
}

function rulePresetQuery(video: VideoInfo, ruleId: string | null = null) {
  return {
    queryKey: [...queryKeys.rulePreset, video.site, video.videoId, ruleId],
    queryFn: () => getRulePreset(video, ruleId),
    enabled: !video.post && !video.files,
  }
}

/** The yt-dlp arguments a preset gives, kept while the next ones load so the editor doesn't flicker. */
export function usePresetArguments(preset: Preset) {
  return useQuery({
    queryKey: [...queryKeys.presetArguments, preset],
    queryFn: () => getPresetArguments(preset),
    placeholderData: keepPreviousData,
    retry: false,
  })
}

/** Live count of remembered removed links for Settings → Advanced → Data & Maintenance (`TSUN-114`). */
export function useRemovedLinksCount() {
  return useQuery({
    queryKey: queryKeys.removedLinksCount,
    queryFn: getRemovedLinksCount,
  })
}

/** The download queue. The core's queue-changed events keep it current (queueEvents.ts). */
export function useQueue() {
  return useQuery({ queryKey: queryKeys.queue, queryFn: getQueueItems, staleTime: Infinity })
}

/** Links waiting to be started. The core's pending-changed events keep them current (queueEvents.ts). */
export function usePendingLinks() {
  return useQuery({ queryKey: queryKeys.pending, queryFn: getPendingLinks, staleTime: Infinity })
}

/** Every torrent, kept current by torrents-changed (`queueEvents.ts`). */
export function useTorrents() {
  return useQuery({ queryKey: queryKeys.torrents, queryFn: getTorrents, staleTime: Infinity })
}

/** What the details panel shows of a torrent, read again every second while `live` (it runs). */
export function useTorrentDetails(id: number, live: boolean) {
  return useQuery({
    queryKey: [...queryKeys.torrentDetails, id],
    queryFn: () => getTorrentDetails(id),
    refetchInterval: live ? 1000 : false,
  })
}

/** How the Pending or Queue view groups and sorts its list (the stored order until it's read), and a change to it,
 * which takes effect at once and is saved, or undone with the error if saving failed. */
export function useListArrangement(list: "pending" | "queue") {
  const { arrangements, change, error } = useListArrangements()
  return {
    arrangement: arrangements?.[list] ?? STORED_ORDER,
    ready: arrangements !== undefined,
    change: (changes: Partial<ListArrangement>) =>
      change((current) => ({ ...current, [list]: { ...current[list], ...changes } })),
    error,
  }
}

/** How the History view groups and sorts the videos (its defaults until it's read), and a change to it, saved as the
 * lists' arrangements are. */
export function useHistoryArrangement() {
  const { arrangements, change, error } = useListArrangements()
  return {
    arrangement: arrangements?.history ?? DEFAULT_HISTORY_ARRANGEMENT,
    ready: arrangements !== undefined,
    change: (changes: Partial<HistoryArrangement>) =>
      change((current) => ({ ...current, history: { ...current.history, ...changes } })),
    error,
  }
}

/** How the Watched view shows its sources (its defaults until it's read), and a change to it, saved as the lists'
 * arrangements are. */
export function useWatchedArrangement() {
  const { arrangements, change, error } = useListArrangements()
  return {
    arrangement: arrangements?.watched ?? DEFAULT_WATCHED_ARRANGEMENT,
    ready: arrangements !== undefined,
    change: (changes: Partial<WatchedArrangement>) =>
      change((current) => ({ ...current, watched: { ...current.watched, ...changes } })),
    error,
  }
}

/** How the Torrents view groups and sorts the torrents (the stored order until it's read), and a change to it, saved as
 * the lists' arrangements are. */
export function useTorrentArrangement() {
  const { arrangements, change, error } = useListArrangements()
  return {
    arrangement: arrangements?.torrents ?? DEFAULT_TORRENT_ARRANGEMENT,
    ready: arrangements !== undefined,
    change: (changes: Partial<TorrentArrangement>) =>
      change((current) => ({ ...current, torrents: { ...current.torrents, ...changes } })),
    error,
  }
}

/** Every list's arrangement, and a change to them, which takes effect at once and is saved, or undone with the error
 * if saving failed. */
function useListArrangements() {
  const queryClient = useQueryClient()
  const { data: arrangements } = useQuery({
    queryKey: queryKeys.listArrangements,
    queryFn: getListArrangements,
    staleTime: Infinity,
  })
  const [error, setError] = useState<ErrorDescription | null>(null)
  const change = async (update: (current: ListArrangements) => ListArrangements) => {
    if (!arrangements) return
    setError(null)
    try {
      await changeListArrangements(queryClient, update)
    } catch (caught) {
      setError(describeDownloadError(caught))
    }
  }
  return { arrangements, change, error }
}

/** A change to every list's arrangement, made from the latest one (read first if it isn't yet), which takes effect at
 * once and is saved; if saving fails, it's undone and the promise rejects with the error. */
export async function changeListArrangements(
  queryClient: QueryClient,
  update: (current: ListArrangements) => ListArrangements,
): Promise<void> {
  const arrangements = await queryClient.ensureQueryData({
    queryKey: queryKeys.listArrangements,
    queryFn: getListArrangements,
  })
  const changed = update(arrangements)
  queryClient.setQueryData(queryKeys.listArrangements, changed)
  try {
    await saveListArrangements(changed)
  } catch (caught) {
    queryClient.setQueryData(queryKeys.listArrangements, arrangements)
    throw caught
  }
}

/** The pickers' layouts being saved, one after another, so quick clicks on the size buttons are saved in order. */
let pickerSaves: Promise<unknown> = Promise.resolve()

/** How one picker shows what it offers (as the core starts it until the settings are read), and a change to it, made
 * from the latest layout so quick clicks build on each other, which takes effect at once and is saved. A change that can't be saved still lasts while the app runs: the picker works
 * the same either way, so it isn't worth a message. */
export function usePickerLayout(picker: keyof PickerLayouts) {
  const queryClient = useQueryClient()
  const { data: layouts } = useQuery({
    queryKey: queryKeys.pickerLayouts,
    queryFn: getPickerLayouts,
    staleTime: Infinity,
  })
  const change = useCallback(
    (update: (layout: PickerLayout) => PickerLayout) => {
      const current = queryClient.getQueryData<PickerLayouts>(queryKeys.pickerLayouts) ?? DEFAULT_PICKER_LAYOUTS
      const changed = { ...current, [picker]: update({ ...current[picker], size: sizeStep(current[picker].size) }) }
      queryClient.setQueryData(queryKeys.pickerLayouts, changed)
      pickerSaves = pickerSaves.then(() => savePickerLayouts(changed)).catch(() => undefined)
    },
    [picker, queryClient],
  )
  const layout = layouts?.[picker] ?? DEFAULT_PICKER_LAYOUTS[picker]
  return { layout: { ...layout, size: sizeStep(layout.size) }, change }
}

/** How many videos the history view reads at a time. */
const HISTORY_PAGE_SIZE = 100

/** The history view's results, read a page at a time as the list scrolls, the last results kept while new ones load.
 * Refetched when a download finishes or a video is forgotten (queueEvents.ts). */
export function useHistory(query: HistoryQuery) {
  return useInfiniteQuery({
    queryKey: [...queryKeys.history, query],
    queryFn: ({ pageParam }) => getHistoryPage(query, pageParam, HISTORY_PAGE_SIZE),
    initialPageParam: 0,
    getNextPageParam: (lastPage, pages) => {
      const loaded = pages.reduce((count, page) => count + page.videos.length, 0)
      return lastPage.videos.length === HISTORY_PAGE_SIZE && loaded < lastPage.total ? loaded : undefined
    },
    placeholderData: keepPreviousData,
  })
}

/** The groups of the history view's results, in their order, with how many each holds (none ungrouped), the last
 * answer kept while the next is read. Read again with the history, so they stay in step with its pages. */
export function useHistoryGroups(query: HistoryQuery) {
  return useQuery({
    queryKey: [...queryKeys.history, "groups", query],
    queryFn: () => getHistoryGroups(query),
    placeholderData: keepPreviousData,
    enabled: query.group !== "none",
  })
}

/** A watched source's latest downloads, the latest first, for the strip on its folded card. Read again with the history
 * (queueEvents.ts), as a download finishes or a video is forgotten. */
export function useLatestWatchedDownloads(sourceId: number) {
  return useQuery({
    queryKey: [...queryKeys.history, "watchedSource", sourceId],
    queryFn: () => getHistoryPage(latestDownloadsQuery(sourceId), 0, LATEST_DOWNLOADS),
    select: (page) => page.videos,
  })
}

/** What the files of the videos the history view's query matches take on the disk, the last answer kept while the next
 * is worked out. Read again with the history (queueEvents.ts), as a download finishes or a video is forgotten or moved,
 * and each time the view opens, since files may have been deleted meanwhile. */
export function useHistorySize(query: HistoryQuery) {
  return useQuery({
    queryKey: [...queryKeys.history, "size", query],
    queryFn: () => getHistorySize(query),
    placeholderData: keepPreviousData,
  })
}

/** Per-site and per-folder storage breakdown for the active History filters (`TSUN-093`). */
export function useHistoryInsights(query: HistoryQuery, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.history, "insights", query],
    queryFn: () => getHistoryInsights(query),
    enabled,
  })
}

/** What Tsundoku's data folder holds for the history, read again with the history, as useHistorySize is. */
export function useHistoryDataSize() {
  return useQuery({ queryKey: [...queryKeys.history, "data"], queryFn: getHistoryDataSize })
}

export function useHistoryFilters() {
  return useQuery({ queryKey: queryKeys.historyFilters, queryFn: getHistoryFilters })
}

/** Every download of a video, loaded when its row is expanded. */
/** A download's log, read again every second while `live` (it's running). */
export function useDownloadLog(downloadId: number, live: boolean) {
  return useQuery({
    queryKey: [...queryKeys.downloadLog, downloadId],
    queryFn: () => getDownloadLog(downloadId),
    refetchInterval: live ? 1000 : false,
  })
}

export function useDownloadFiles(downloadId: number, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.downloadFiles, downloadId],
    queryFn: () => getDownloadFiles(downloadId),
    enabled,
  })
}

export function useVideoDownloads(videoId: number, enabled: boolean) {
  return useQuery({
    queryKey: [...queryKeys.videoDownloads, videoId],
    queryFn: () => getVideoDownloads(videoId),
    enabled,
  })
}

/** The supported sites, read again when Settings opens after a minute, since sign-ins change in the browser. */
/** What the Rules editor suggests for conditions' values, read again each time the editor opens. */
export function useRuleSuggestions() {
  return useQuery({ queryKey: queryKeys.ruleSuggestions, queryFn: getRuleSuggestions })
}

/** The Rules editor's examples from the history for `rule` as it's being edited (TSUN-103), the last ones kept while
 * the next are read. */
export function useRuleExamples(rule: FolderRule) {
  return useQuery({
    queryKey: [...queryKeys.ruleExamples, rule],
    queryFn: () => getRuleExamples(rule),
    placeholderData: keepPreviousData,
  })
}

/** The hosts Preferred Hosts offers, which don't change while the app runs. */
export function useMirrorHosts() {
  return useQuery({ queryKey: queryKeys.mirrorHosts, queryFn: getMirrorHosts, staleTime: Infinity })
}

export function useSupportedSites() {
  return useQuery({ queryKey: queryKeys.supportedSites, queryFn: getSupportedSites, staleTime: 60_000 })
}

export function useDefaultDownloadFolder() {
  return useQuery({ queryKey: queryKeys.defaultDownloadFolder, queryFn: getDefaultDownloadFolder, staleTime: Infinity })
}

export function useDownloadOptions() {
  return useQuery({ queryKey: queryKeys.downloadOptions, queryFn: getDownloadOptions, staleTime: Infinity })
}

export function useBrowserCookieSources() {
  return useQuery({ queryKey: queryKeys.browserCookieSources, queryFn: getBrowserCookieSources, staleTime: Infinity })
}

export const DEFAULT_DOUBLE_CLICK_SETTINGS: DoubleClickSettings = {
  global: "inApp",
  images: null,
  videos: null,
  audio: null,
  documents: null,
  textAndCode: null,
  archives: null,
  executables: "system",
  confirmLaunchExecutables: false,
}

/** Global and per-family double-click routing settings. */
export function useDoubleClickSettings(): DoubleClickSettings {
  return useDownloadOptions().data?.doubleClick ?? DEFAULT_DOUBLE_CLICK_SETTINGS
}

/** How many past passwords are kept (Settings → Passwords), counted again each time it's shown: downloads and links
 * add to them while Save Past Passwords is on. `forgotten` sets it to none, after Forget Past Passwords. */
export function usePastPasswordCount() {
  const queryClient = useQueryClient()
  const { data: count = 0 } = useQuery({ queryKey: queryKeys.pastPasswordCount, queryFn: getPastPasswordCount })
  const forgotten = useCallback(() => queryClient.setQueryData(queryKeys.pastPasswordCount, 0), [queryClient])
  return { count, forgotten }
}

/** Saves download options as they change (Settings → Downloads, Archives, Passwords, Posts of Images, Pacing,
 * Cookies), with the error if it failed. Each place shows its own error. `save` answers whether it saved. */
export function useSaveDownloadOptions() {
  const queryClient = useQueryClient()
  const { data: options } = useDownloadOptions()
  const saved = useSavedOptions(queryKeys.downloadOptions, options, saveDownloadOptions)
  const save = useCallback(
    async (patch: Partial<DownloadSettings>) => {
      const ok = await saved.save(patch)
      if (ok && ("cookiesBrowser" in patch || "siteCookieSources" in patch)) {
        void queryClient.invalidateQueries({ queryKey: queryKeys.browserCookieSources })
      }
      return ok
    },
    [saved, queryClient],
  )
  return { ...saved, save }
}

/** Settings → Torrents, saved as it changes, as Settings → Downloads' options are. */
/** Settings → Torrents as kept. */
export function useTorrentOptions() {
  return useQuery({ queryKey: queryKeys.torrentOptions, queryFn: getTorrentOptions, staleTime: Infinity })
}

export function useSaveTorrentOptions() {
  const { data: options } = useTorrentOptions()
  return useSavedOptions(queryKeys.torrentOptions, options, saveTorrentOptions)
}

/** What the engine knows of its network, read again every 2 seconds while Settings → Torrents shows it. */
export function useTorrentNetworkStatus() {
  return useQuery({ queryKey: queryKeys.torrentNetwork, queryFn: getTorrentNetworkStatus, refetchInterval: 2000 })
}

/** The folder .torrent files are taken from, read again every 2 seconds while Settings → Torrents shows it. */
export function useTorrentFolderStatus() {
  return useQuery({ queryKey: queryKeys.torrentFolder, queryFn: getTorrentFolderStatus, refetchInterval: 2000 })
}

/** Who Windows opens magnet links and .torrent files with, read again every 2 seconds while Settings → Torrents shows
 * it. */
export function useTorrentHandlersStatus() {
  return useQuery({ queryKey: queryKeys.torrentHandlers, queryFn: getTorrentHandlersStatus, refetchInterval: 2000 })
}

/** Options read into `queryKey`, saved whole with the changes given (`write` answering what it kept), with the error
 * of the last save. `save` answers whether it saved. */
function useSavedOptions<Options extends object>(
  queryKey: readonly string[],
  options: Options | undefined,
  write: (options: Options) => Promise<Options>,
) {
  const queryClient = useQueryClient()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (changes: Partial<Options>) => {
    if (!options) return false
    setError(null)
    try {
      queryClient.setQueryData(queryKey, await write({ ...options, ...changes }))
      return true
    } catch (caught) {
      setError(describeDownloadError(caught))
      return false
    }
  }
  return { options, save, error }
}

export function useAddingOptions() {
  return useQuery({ queryKey: queryKeys.addingOptions, queryFn: getAddingOptions, staleTime: Infinity })
}

/** The pixiv account Tsundoku is signed in to; the app's event keeps it current (main.tsx). */
export function usePixivAccount() {
  return useQuery({ queryKey: queryKeys.pixivAccount, queryFn: getPixivAccount, staleTime: Infinity })
}

/** Whether Tsundoku is signed in to Fanbox; the app's event keeps it current (main.tsx). */
export function useFanboxSignIn() {
  return useQuery({ queryKey: queryKeys.fanboxSignIn, queryFn: getFanboxSignIn, staleTime: Infinity })
}

/** Saved built-in site sign-ins and imported cookies.txt sessions (Settings → Sign-Ins). */
export function useSiteSignIns() {
  return useQuery({ queryKey: queryKeys.siteSignIns, queryFn: getSiteSignIns, staleTime: Infinity })
}

/** Active WebView2 site sign-in session while a sign-in window is open or awaiting confirmation. */
export function useActiveSiteSignIn() {
  return useQuery({ queryKey: queryKeys.activeSiteSignIn, queryFn: getActiveSiteSignIn, staleTime: Infinity })
}

/** The check of Pixiv's messages for a warning; the app's event keeps it current (main.tsx). */
export function usePixivWarning() {
  return useQuery({ queryKey: queryKeys.pixivWarning, queryFn: getPixivWarningStatus, staleTime: Infinity })
}

/** Where the browser's hand-over stands; the app's event keeps it current (main.tsx). */
export function useBrowserStatus() {
  return useQuery({ queryKey: queryKeys.browserStatus, queryFn: getBrowserStatus, staleTime: Infinity })
}

/** Saves Settings → Browser (Take Browser Downloads) and refreshes the status cache. */
export function useSaveBrowserOptions() {
  const queryClient = useQueryClient()
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (options: BrowserSettings) => {
    setError(null)
    setSaving(true)
    try {
      const saved = await setBrowserOptions(options)
      await queryClient.invalidateQueries({ queryKey: queryKeys.browserStatus })
      return saved
    } catch (caught) {
      setError(describeDownloadError(caught))
      return null
    } finally {
      setSaving(false)
    }
  }
  return { save, saving, error }
}

/** What the browser showed Tsundoku, newest first; the app's event keeps it current (main.tsx). */
export function useBrowserSeen() {
  return useQuery({ queryKey: queryKeys.browserSeen, queryFn: getBrowserSeen, staleTime: Infinity })
}

/** Repairs the browser native messaging host registration and re-packs the extension. */
export function useRepairBrowserConnection() {
  const queryClient = useQueryClient()
  const [repairing, setRepairing] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const repair = async () => {
    setError(null)
    setRepairing(true)
    try {
      const status = await repairBrowserConnection()
      queryClient.setQueryData(queryKeys.browserStatus, status)
      return status
    } catch (caught) {
      setError(describeDownloadError(caught))
      return null
    } finally {
      setRepairing(false)
    }
  }
  return { repair, repairing, error }
}

/** Clears the in-memory Seen in the Browser list. */
export function useClearBrowserSeen() {
  const queryClient = useQueryClient()
  const [clearing, setClearing] = useState(false)
  const clear = async () => {
    setClearing(true)
    try {
      await clearBrowserSeen()
      queryClient.setQueryData<SeenDownload[]>(queryKeys.browserSeen, [])
    } finally {
      setClearing(false)
    }
  }
  return { clear, clearing }
}

/** Whether Click'n'Load buttons can send links here; the app's event keeps it current (main.tsx). */
export function useClickNLoadStatus() {
  return useQuery({ queryKey: queryKeys.clickNLoad, queryFn: getClickNLoadStatus, staleTime: Infinity })
}

/** What the title bar's Pause button paused; the app's event keeps it current (main.tsx), whatever changed it. */
export function usePaused() {
  return useQuery({ queryKey: queryKeys.paused, queryFn: getPaused, staleTime: Infinity })
}

/** The Pause button's click and its menu's choices, each calling `onError` when it couldn't be saved. */
export function useChangePaused(onError: (error: ErrorDescription) => void) {
  const queryClient = useQueryClient()
  const change = async (changing: () => Promise<Paused>) => {
    try {
      queryClient.setQueryData(queryKeys.paused, await changing())
    } catch (caught) {
      onError(describeDownloadError(caught))
    }
  }
  return {
    toggle: () => change(togglePaused),
    toggleTransfers: () => change(toggleTransfersPaused),
    set: (paused: Paused) => change(() => setPaused(paused)),
  }
}

/** Saves changes to how links get added, from Settings or the Pending view's switch, with the error if it failed. */
export function useSaveAddingOptions() {
  const queryClient = useQueryClient()
  const { data: options } = useAddingOptions()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (changes: Partial<AddingSettings>) => {
    if (!options) return
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.addingOptions, await saveAddingOptions({ ...options, ...changes }))
    } catch (caught) {
      setError(describeDownloadError(caught))
    }
  }
  return { options, save, error }
}

export function useNavigationOptions() {
  return useQuery({ queryKey: queryKeys.navigationOptions, queryFn: getNavigationOptions, staleTime: Infinity })
}

/** Saves the Start Page choice (Settings → Interface & Behavior), with the error if it failed. */
export function useSaveNavigationOptions() {
  const queryClient = useQueryClient()
  const { data: options } = useNavigationOptions()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (changes: Partial<NavigationSettings>) => {
    if (!options) return
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.navigationOptions, await saveNavigationOptions({ ...options, ...changes }))
    } catch (caught) {
      setError(describeDownloadError(caught))
    }
  }
  return { options, save, error }
}

export function useBackgroundOptions() {
  return useQuery({ queryKey: queryKeys.backgroundOptions, queryFn: getBackgroundOptions, staleTime: Infinity })
}

/** Saves changes to Settings → Running in the Background, with the error if it failed. */
export function useSaveBackgroundOptions() {
  const queryClient = useQueryClient()
  const { data: options } = useBackgroundOptions()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (changes: Partial<BackgroundSettings>) => {
    if (!options) return
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.backgroundOptions, await saveBackgroundOptions({ ...options, ...changes }))
    } catch (caught) {
      setError(describeDownloadError(caught))
    }
  }
  return { options, save, error }
}

/** Settings → Watched: whether what checks find starts ticked, for the sources without their own choice. */
export function useWatchedOptions() {
  return useQuery({ queryKey: queryKeys.watchedOptions, queryFn: getWatchedOptions, staleTime: Infinity })
}

/** Saves changes to Settings → Watched, with the error if it failed. */
export function useSaveWatchedOptions() {
  const queryClient = useQueryClient()
  const { data: options } = useWatchedOptions()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (changes: Partial<WatchedSettings>) => {
    if (!options) return
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.watchedOptions, await saveWatchedOptions({ ...options, ...changes }))
    } catch (caught) {
      setError(describeDownloadError(caught))
    }
  }
  return { options, save, error }
}

/** Toggles an individual watched source's `disabled` flag. */
export function useSetWatchedSourceDisabled() {
  const queryClient = useQueryClient()
  return async (id: number, disabled: boolean) => {
    await setWatchedSourceDisabled(id, disabled)
    await queryClient.invalidateQueries({ queryKey: queryKeys.watched })
  }
}

/** Pins or unpins an individual watched source into the top Pinned section in Feeds. */
export function useSetWatchedSourcePinned() {
  const queryClient = useQueryClient()
  return async (id: number, pinned: boolean) => {
    await setWatchedSourcePinned(id, pinned)
    await queryClient.invalidateQueries({ queryKey: queryKeys.watched })
  }
}

/** Toggles a whole site in `WatchedSettings.disabledSites` independently of per-source flags. */
export function useSetWatchedSiteDisabled() {
  const queryClient = useQueryClient()
  return async (siteName: string, disabled: boolean) => {
    const saved = await setWatchedSiteDisabled(siteName, disabled)
    queryClient.setQueryData(queryKeys.watchedOptions, saved)
    await queryClient.invalidateQueries({ queryKey: queryKeys.watched })
  }
}

/**
 * Settings → About → Debug Log: where it stands, read again whenever About shows, since On turns itself off once its
 * log's 7 days are over. Saving a choice gives its error, Windows' reason, when the settings couldn't be saved.
 */
export function useDebugLog() {
  const queryClient = useQueryClient()
  const { data: status } = useQuery({ queryKey: queryKeys.debugLog, queryFn: getDebugLogStatus, staleTime: 0 })
  const [error, setError] = useState<string | null>(null)
  const save = async (mode: DebugLogMode) => {
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.debugLog, await saveDebugLogMode(mode))
    } catch (caught) {
      setError(String(caught))
    }
  }
  const saveVerbose = async (verbose: boolean) => {
    setError(null)
    try {
      queryClient.setQueryData(queryKeys.debugLog, await saveDebugLogVerbose(verbose))
    } catch (caught) {
      setError(String(caught))
    }
  }
  return { status, save, saveVerbose, error }
}

/** Light, dark or Windows' theme. main.tsx reads it before the first render, so it's always there. */
export function useAppearanceOptions() {
  return useQuery({ queryKey: queryKeys.appearanceOptions, queryFn: getAppearanceOptions, staleTime: Infinity })
}

/** Counts the saves of Settings → Appearance: only the latest one's answer is kept, so dragging Transparency Strength
 * never jumps back to a value it passed. */
let appearanceSaves = 0

/** Saves changes to Settings → Appearance, with the error if it failed. The UI takes them at once, and goes back to the
 * saved ones if saving fails. The window's own theme waits for the reveal to hide it, except for Auto, whose reveal has
 * to learn Windows' theme from the window. */
export function useSaveAppearanceOptions() {
  const queryClient = useQueryClient()
  const { data: options } = useAppearanceOptions()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (changes: Partial<AppearanceSettings>): Promise<boolean> => {
    const before = queryClient.getQueryData<AppearanceSettings>(queryKeys.appearanceOptions)
    if (!before) return false
    const changed = { ...before, ...changes }
    const save = ++appearanceSaves
    const show = (shown: AppearanceSettings) => {
      if (save !== appearanceSaves) return
      queryClient.setQueryData(queryKeys.appearanceOptions, shown)
      applyAppearance(shown)
    }
    setError(null)
    show(changed)
    try {
      if (changed.theme !== before.theme && changed.theme !== "auto") await whenThemeRevealCovers()
      show(await saveAppearanceOptions(changed))
      return true
    } catch (caught) {
      show(before)
      setError(describeDownloadError(caught))
      return false
    }
  }
  return { options, save, error }
}

/** What changed since the version that ran last, read once at startup, for the What's New card. */
export function useWhatsNew() {
  return useQuery({ queryKey: queryKeys.whatsNew, queryFn: getWhatsNew, staleTime: Infinity })
}

/** Every version's changes up to the running one, for the What's New card opened by hand: read when it first opens. */
export function useReleaseNotes() {
  return useQuery({ queryKey: queryKeys.releaseNotes, queryFn: getReleaseNotes, staleTime: Infinity })
}

/** How often a copy that looks asks the core again about libtorrent's releases; the core asks GitHub once a day at
 * most. */
const LIBTORRENT_LOOK_EVERY_MS = 60 * 60 * 1000

/** In a dev build or a portable copy built on a PC, what's known of libtorrent's releases (null elsewhere): read at
 * startup, then every hour while the window shows and when it shows again, so a copy left in the tray hears of a new
 * one too. */
export function useLibtorrentRelease() {
  return useQuery({
    queryKey: queryKeys.libtorrentRelease,
    queryFn: getLibtorrentRelease,
    staleTime: LIBTORRENT_LOOK_EVERY_MS,
    refetchInterval: LIBTORRENT_LOOK_EVERY_MS,
    retry: false,
  })
}

/** Closes the What's New dialog until a newer version runs, preserving the auto-open preference. */
export function useDismissWhatsNew() {
  const queryClient = useQueryClient()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const dismiss = async () => {
    setError(null)
    try {
      await dismissWhatsNew()
      queryClient.setQueryData<WhatsNew>(queryKeys.whatsNew, (current) =>
        current ? { ...current, sections: [] } : { sections: [], previousVersion: null, autoOpen: true },
      )
    } catch (caught) {
      setError(describeDownloadError(caught))
    }
  }
  return { dismiss, error }
}

/** Saves Settings → Info → About's What's New preferences and updates cached query state. */
export function useSaveWhatsNewOptions() {
  const queryClient = useQueryClient()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const save = async (options: WhatsNewSettings) => {
    setError(null)
    const previous = queryClient.getQueryData<WhatsNew>(queryKeys.whatsNew)
    queryClient.setQueryData<WhatsNew>(queryKeys.whatsNew, (current) =>
      current ? { ...current, autoOpen: options.autoOpen } : { sections: [], previousVersion: null, autoOpen: options.autoOpen },
    )
    try {
      await saveWhatsNewOptions(options)
    } catch (caught) {
      if (previous) queryClient.setQueryData(queryKeys.whatsNew, previous)
      setError(describeDownloadError(caught))
    }
  }
  return { save, error }
}

/** Groups a download by what picks its folder (`ruleGroup`), once the rules and the download folder are known. */
export function useRuleGroupOf(enabled: boolean): ((destination: Destination) => GroupPlace) | null {
  const { data: rules } = useFolderRules()
  const { data: presets } = usePresets()
  if (!enabled || !rules || !presets) return null
  return (destination) => ruleGroup(destination, rules, presets.defaultFolder)
}

/** Groups a download by what gave it its folder when it was added (`folderFromGroup`), once the rules and the download
 * folder are known. */
export function useFolderFromGroupOf(enabled: boolean): ((from: FolderFrom, folder: string) => GroupPlace) | null {
  const { data: rules } = useFolderRules()
  const { data: presets } = usePresets()
  if (!enabled || !rules || !presets) return null
  return (from, folder) => folderFromGroup(from, folder, rules, presets.defaultFolder)
}

/** What a rule is called by its number (`ruleLabel`): its name, else "Rule 3". */
export function useRuleLabel(): (number: number) => string {
  const { data: rules } = useFolderRules()
  return (number) => ruleLabel(rules, number)
}

/** Live Windows Long Paths status and dismissal state (`TSUN-107`). */
export function useExactBandwidthStatus() {
  return useQuery({ queryKey: queryKeys.exactBandwidth, queryFn: getExactBandwidthStatus, staleTime: Infinity })
}

export function useLongPathsStatus() {
  return useQuery({
    queryKey: queryKeys.longPathsStatus,
    queryFn: getLongPathsStatus,
  })
}
