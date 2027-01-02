import type { PageFiles } from "./bindings/PageFiles"
import type { ExplainTarget } from "./bindings/ExplainTarget"
import type { RuleExplanation } from "./bindings/RuleExplanation"
import type { FanboxSignIn } from "./bindings/FanboxSignIn"
import type { RuleTrial } from "./bindings/RuleTrial"
import type { PixivAccount } from "./bindings/PixivAccount"
import type { PixivWarningStatus } from "./bindings/PixivWarningStatus"
import type { SiteSignIn } from "./bindings/SiteSignIn"
import type { SiteSignInSessionState } from "./bindings/SiteSignInSessionState"
import type { AddingSettings } from "./bindings/AddingSettings"
import type { AppInfo } from "./bindings/AppInfo"
import type { DebugLogExportOptions } from "./bindings/DebugLogExportOptions"
import type { DebugLogExportPreview } from "./bindings/DebugLogExportPreview"
import type { DebugLogStatus } from "./bindings/DebugLogStatus"
import { buildStandInDebugLogExport, previewStandInDebugLogExport } from "./debugLog"
import type { AppearanceSettings } from "./bindings/AppearanceSettings"
import type { BackgroundSettings } from "./bindings/BackgroundSettings"
import type { ChangelogSection } from "./bindings/ChangelogSection"
import type { LibtorrentNotice } from "./bindings/LibtorrentNotice"
import type { BrowserStatus } from "./bindings/BrowserStatus"
import type { ClipRange } from "./bindings/ClipRange"
import type { CookieAttribution } from "./bindings/CookieAttribution"
import type { CookieSource } from "./bindings/CookieSource"
import type { CookiesFromRule } from "./bindings/CookiesFromRule"
import type { DiscoveredCookieSource } from "./bindings/DiscoveredCookieSource"
import type { ListingProgress } from "./bindings/ListingProgress"
import { DEFAULT_CONTAINER_STORE_ID, findDiscoveredCookieSource, normalizeCookieSource } from "./cookieSources"
import type { SeenDownload } from "./bindings/SeenDownload"
import type { ClickNLoadStatus } from "./bindings/ClickNLoadStatus"
import type { Destination } from "./bindings/Destination"
import type { DetectedTool } from "./bindings/DetectedTool"
import type { DownloadLog } from "./bindings/DownloadLog"
import type { DownloadError } from "./bindings/DownloadError"
import type { RelinkOptions } from "./bindings/RelinkOptions"
import type { DownloadSettings } from "./bindings/DownloadSettings"
import type { FetchedTorrentLinks } from "./bindings/FetchedTorrentLinks"
import type { FirstRunOptions } from "./bindings/FirstRunOptions"
import type { FolderRule } from "./bindings/FolderRule"
import type { FoundLinks } from "./bindings/FoundLinks"
import type { FileAssociationsStatus } from "@fuzen/ui/core"
import type { HistoryFile } from "./bindings/HistoryFile"
import type { HistoryData } from "./bindings/HistoryData"
import type { HistoryFilters } from "./bindings/HistoryFilters"
import type { HistoryGroupCount } from "./bindings/HistoryGroupCount"
import type { HistoryInsights } from "./bindings/HistoryInsights"
import type { HistoryPage } from "./bindings/HistoryPage"
import type { HistoryQuery } from "./bindings/HistoryQuery"
import type { HistorySize } from "./bindings/HistorySize"
import type { HistoryStorageEntry } from "./bindings/HistoryStorageEntry"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { InspectRemoteZipRule } from "./bindings/InspectRemoteZipRule"
import type { RemoteZipInspectOutcome } from "./bindings/RemoteZipInspectOutcome"
import type { LinkFileError } from "./bindings/LinkFileError"
import type { LinkFileKind } from "./bindings/LinkFileKind"
import type { LinkPreview } from "./bindings/LinkPreview"
import type { Package } from "./bindings/Package"
import type { PackageEditSummary } from "./bindings/PackageEditSummary"
import type { PackagesOverview } from "./bindings/PackagesOverview"
import type { ListArrangements } from "./bindings/ListArrangements"
import type { PickerLayouts } from "./bindings/PickerLayouts"
import type { FoldedHeaders } from "./bindings/FoldedHeaders"
import type { ListedItem } from "./bindings/ListedItem"
import type { Listing } from "./bindings/Listing"
import type { ListingKind } from "./bindings/ListingKind"
import type { ListingMore } from "./bindings/ListingMore"
import type { MoreItems } from "./bindings/MoreItems"
import type { MoreRead } from "./bindings/MoreRead"
import type { PastDownload } from "./bindings/PastDownload"
import type { PendingLink } from "./bindings/PendingLink"
import type { Preset } from "./bindings/Preset"
import type { PresetsOverview } from "./bindings/PresetsOverview"
import type { QualitySelection } from "./bindings/QualitySelection"
import type { RenameMove } from "./bindings/RenameMove"
import type { QueueItem } from "./bindings/QueueItem"
import type { QueueSource } from "./bindings/QueueSource"
import type { RightAwayRule } from "./bindings/RightAwayRule"
import type { RuleCondition } from "./bindings/RuleCondition"
import type { RulePreset } from "./bindings/RulePreset"
import type { RuleSuggestions } from "./bindings/RuleSuggestions"
import type { RuleExamples } from "./bindings/RuleExamples"
import type { SharedFile } from "./bindings/SharedFile"
import type { SkipRule } from "./bindings/SkipRule"
import type { SkipRules } from "./bindings/SkipRules"
import type { SupportedSites } from "./bindings/SupportedSites"
import type { MirrorHost } from "./bindings/MirrorHost"
import type { TakeBrowserRule } from "./bindings/TakeBrowserRule"
import type { TorrentFolderStatus } from "./bindings/TorrentFolderStatus"
import type { TorrentOptions } from "./bindings/TorrentOptions"
import type { NetworkStatus } from "./bindings/NetworkStatus"
import type { ToolDownload } from "./bindings/ToolDownload"
import type { ToolId } from "./bindings/ToolId"
import type { ToolStatus } from "./bindings/ToolStatus"
import type { Torrent } from "./bindings/Torrent"
import type { TorrentDetails } from "./bindings/TorrentDetails"
import type { TorrentProgress } from "./bindings/TorrentProgress"
import type { EpubChapterContent } from "./bindings/EpubChapterContent"
import type { PostPreviewImage } from "./bindings/PostPreviewImage"
import type { PreparedPreview } from "./bindings/PreparedPreview"
import type { PreviewDescriptor } from "./bindings/PreviewDescriptor"
import type { PreviewSource } from "./bindings/PreviewSource"
import type { ToolsOverview } from "./bindings/ToolsOverview"
import type { UnpackingRule } from "./bindings/UnpackingRule"
import type { VideoInfo } from "./bindings/VideoInfo"
import type { AddedLinks } from "./bindings/AddedLinks"
import type { AddedWatchedSource } from "./bindings/AddedWatchedSource"
import type { EnableLongPathsOutcome } from "./bindings/EnableLongPathsOutcome"
import type { ExactBandwidthOutcome } from "./bindings/ExactBandwidthOutcome"
import type { ExactBandwidthStatus } from "./bindings/ExactBandwidthStatus"
import type { ItemKey } from "./bindings/ItemKey"
import type { LongPathsNotice } from "./bindings/LongPathsNotice"
import type { LongPathsStatus } from "./bindings/LongPathsStatus"
import type { NewWatchedSource } from "./bindings/NewWatchedSource"
import type { SourceScheduleOverride } from "./bindings/SourceScheduleOverride"
import type { WatchedFolderPreview } from "./bindings/WatchedFolderPreview"
import type { WatchedFolderPreviewRequest } from "./bindings/WatchedFolderPreviewRequest"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedSource } from "./bindings/WatchedSource"
import type { WatchedSettings } from "./bindings/WatchedSettings"
import { computeStandInScheduleInfo } from "./watchedSchedule"
import type { VideoFormats } from "./bindings/VideoFormats"
import type { VideoFormatsParams } from "./bindings/VideoFormatsParams"
import type { VideoPreview } from "./bindings/VideoPreview"
import { fillPlaceholders } from "./placeholders"
import { findWatchedSource, orderedSampleVideos } from "./watchedSources"

const previewStandIn: VideoPreview = {
  video: {
    site: "youtube",
    siteName: "youtube.com",
    videoId: "jNQXAC9IVRw",
    url: "https://www.youtube.com/watch?v=jNQXAC9IVRw",
    title: "Me at the zoo",
    uploader: "jawed",
    durationSeconds: 19,
    uploadDate: "2005-04-24",
    thumbnailUrl: "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg",
    bestHeight: 240,
    post: null,
    files: null,
  },
  lastDownload: {
    id: 1,
    preset: "Best Video",
    filePath: String.raw`D:\Videos\Me at the zoo [jNQXAC9IVRw].mkv`,
    fileSize: 791_201,
    format: "240p · av01 + opus",
    downloadedAt: 1_793_876_473,
    fileExists: true,
    fileCount: 1,
  },
  inQueue: false,
  missingJsRuntime: true,
  mirrors: [],
}

function presetStandIn(id: string, name: string, output: Preset["output"]): Preset {
  return {
    id,
    name,
    output,
    fileName: "%(title).150B [%(id)s].%(ext)s",
    folder: null,
    embedMetadata: true,
    embedThumbnail: true,
    embedChapters: output.kind !== "audio",
    embedSubtitles: false,
    subtitleLanguages: "en.*",
    sponsorBlock: "off",
    extraArguments: "",
  }
}

const presetStandIns: Preset[] = [
  presetStandIn("best-video", "Best Video", { kind: "video", maxHeight: null, container: "mkv" }),
  presetStandIn("1080p-mp4", "1080p MP4", { kind: "video", maxHeight: 1080, container: "mp4" }),
  presetStandIn("best-audio", "Best Audio", { kind: "audio", format: "original" }),
  presetStandIn("audio-mp3", "Audio MP3", { kind: "audio", format: "mp3" }),
  presetStandIn("ask-every-time", "Ask Every Time", { kind: "ask" }),
]

/** A channel and an account some stand-in downloads were picked from. */
const channelSourceStandIn: QueueSource = {
  url: "https://www.youtube.com/@jawed/videos",
  kind: "channel",
  name: "jawed",
  siteName: "youtube.com",
  thumbnailUrl: "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg",
  cookieSource: null,
}
const accountSourceStandIn: QueueSource = {
  url: "https://www.instagram.com/someaccount/",
  kind: "account",
  name: "Some Account",
  siteName: "instagram.com",
  thumbnailUrl: null,
  cookieSource: null,
}

/** A stand-in download's result, its file named after it. */
function finishedStandIn(id: number): QueueItem["result"] {
  return { filePath: String.raw`C:\Users\You\Videos\video${id}.mkv`, fileSize: 8_000_000 + id * 1_000_000, downloadId: id }
}

/** What a stand-in post's download starts with: the post, no preset. */
function postQueueStandIn(id: number, title: string): Partial<QueueItem> {
  return {
    video: { ...postStandIn.video, videoId: `post${id}`, title },
    preset: null,
  }
}

function queueStandIn(id: number, state: QueueItem["state"], title: string, extra: Partial<QueueItem> = {}): QueueItem {
  return {
    id,
    video: { ...previewStandIn.video, videoId: `video${id}`, title },
    preset: presetStandIns[id % presetStandIns.length],
    folder: id % 2 ? String.raw`C:\Users\You\Videos` : String.raw`C:\Users\You\Downloads\Tsundoku\youtube.com`,
    folderChosen: false,
    ruleId: null,
    // The catch-all's {site} folder, or the download folder; a rule deleted since for a few, and one added before what
    // gave its folder was kept.
    folderFrom:
      id % 5 === 0
        ? { kind: "rule", id: "rule-deleted" }
        : id === 4
          ? null
          : id % 2
            ? { kind: "downloadFolder" }
            : { kind: "rule", id: "catch-all" },
    source: null,
    customName: null,
    state,
    overwrite: false,
    addedAt: 1_793_876_473 + id * 60,
    result: null,
    error: null,
    progress: null,
    hold: null,
    packageId: null,
    cookieSource: null,
    mirrors: [],
    exactCut: false,
    ...extra,
  }
}

function historyStandIn(id: number, title: string, preset: string, count: number, fileExists = true): HistoryVideo {
  return {
    id,
    ...previewStandIn.video,
    videoId: `video${id}`,
    title,
    uploader: id % 2 ? "jawed" : "Blender Foundation",
    durationSeconds: 19 + id * 97,
    firstDownloadedAt: 1_793_000_000 + id * 86_400,
    lastDownload: {
      id,
      preset,
      filePath: ["C:", "Users", "You", "Videos", `${title} [video${id}].mkv`].join("\\"),
      fileSize: 1_000_000 * id * 7,
      format: "1080p · avc1 + mp4a",
      downloadedAt: 1_793_000_000 + id * 86_400,
      fileExists,
      fileCount: 1,
    },
    downloadCount: count,
    thumbnailFile: null,
    creatorPicture: null,
    aliases: [],
  }
}

const postHistoryStandIn: HistoryVideo = {
  ...historyStandIn(4, "A carousel of photos and clips from this week", "", 1),
  site: "instagram",
  siteName: "instagram.com",
  uploader: "Instagram",
  durationSeconds: null,
  bestHeight: null,
  post: { images: 2, videos: 1, others: 0 },
  lastDownload: {
    id: 4,
    preset: "",
    filePath: String.raw`C:\Users\You\Pictures\Instagram\3780_1.jpg`,
    fileSize: 9_400_000,
    format: null,
    downloadedAt: 1_793_400_000,
    fileExists: true,
    fileCount: 3,
  },
}

const downloadFileStandIns: HistoryFile[] = ["3780_1.jpg", "3780_2.mp4", "3780_3.jpg"].map((name, position) => ({
  position,
  path: ["C:", "Users", "You", "Pictures", "Instagram", name].join("\\"),
  size: 1_200_000 * (position + 1),
  exists: position !== 2,
}))

const browserHistoryStandIn: HistoryVideo = {
  ...historyStandIn(5, "Ubuntu_Installer.zip", "", 1),
  site: "example.com",
  siteName: "example.com",
  uploader: null,
  durationSeconds: null,
  bestHeight: null,
  files: { count: 1, bytes: 24_000_000 },
  direct: {
    fromBrowser: true,
    page: "https://example.com/downloads",
    sizeUnknown: false,
    remoteZipInspectable: false,
    remoteZipInspected: false,
  },
  lastDownload: {
    id: 5,
    preset: "",
    filePath: String.raw`C:\Users\You\Downloads\Tsundoku\example.com\Ubuntu_Installer.zip`,
    fileSize: 24_000_000,
    format: null,
    downloadedAt: Math.floor(Date.now() / 1000) - 3_600,
    fileExists: true,
    fileCount: 1,
  },
  aliases: [
    {
      url: "https://mega.nz/file/ubuntu2026#ExampleKey",
      hostName: "mega.nz",
      kind: "mirror",
      site: "mega",
      videoId: "ubuntu2026",
    },
    {
      url: "https://multiup.io/en/mirror/ubuntu2026",
      hostName: "MultiUp",
      kind: "aggregator",
    },
  ],
}

const torrentHistoryStandIn: HistoryVideo = {
  ...historyStandIn(6, "Ubuntu 26.04.1 Live Server", "", 1),
  site: "torrent",
  siteName: "Torrents",
  uploader: null,
  durationSeconds: null,
  bestHeight: null,
  url: "magnet:?xt=urn:btih:ubuntu2604",
  lastDownload: {
    id: 6,
    preset: "",
    filePath: String.raw`C:\Users\You\Downloads\Tsundoku\Torrents\ubuntu-26.04.1.iso`,
    fileSize: 2_800_000_000,
    format: null,
    downloadedAt: 1_793_250_000,
    fileExists: true,
    fileCount: 1,
  },
}

const executableHistoryStandIn: HistoryVideo = {
  ...historyStandIn(7, "App Setup 2.4", "", 1),
  site: "github",
  siteName: "github.com",
  uploader: null,
  durationSeconds: null,
  bestHeight: null,
  thumbnailUrl: null,
  url: "https://github.com/example/app/releases/download/v2.4/AppSetup_2.4.exe",
  direct: {
    fromBrowser: true,
    page: "https://github.com/example/app/releases",
    sizeUnknown: false,
    remoteZipInspectable: false,
    remoteZipInspected: false,
  },
  lastDownload: {
    id: 7,
    preset: "",
    filePath: String.raw`C:\Users\You\Downloads\Tsundoku\github.com\AppSetup_2.4.exe`,
    fileSize: 18_500_000,
    format: null,
    downloadedAt: Math.floor(Date.now() / 1000) - 1_800,
    fileExists: true,
    fileCount: 1,
  },
}

const historyStandIns: HistoryVideo[] = [
  postHistoryStandIn,
  historyStandIn(3, "Big Buck Bunny 60fps 4K", "1080p MP4", 2),
  historyStandIn(2, "Me at the zoo", "Best Video", 1),
  historyStandIn(1, "A Song Saved as MP3", "Audio MP3", 1, false),
  browserHistoryStandIn,
  torrentHistoryStandIn,
  executableHistoryStandIn,
]

/** A long history, to check how the view copes: a third of it posts, one in ten with its file missing. */
function manyHistoryStandIns(count: number): HistoryVideo[] {
  return Array.from({ length: count }, (_, index) => {
    const id = index + 100
    const video = historyStandIn(id, `Video number ${id}`, "Best Video", index % 10 === 1 ? 2 : 1, index % 10 !== 7)
    return index % 3 === 0
      ? { ...postHistoryStandIn, id, videoId: `post${id}`, title: `Post number ${id}`, lastDownload: video.lastDownload }
      : video
  })
}

function normalizeHistoryFolderKey(folder: string): string {
  return folder.trim().replace(/[\\/]+$/, "").toLowerCase()
}

function standInFolderPath(filePath: string): string {
  const folder = filePath.replace(/[\\/][^\\/]*$/, "").replace(/[\\/]+$/, "")
  return /^[A-Za-z]:$/.test(folder) ? `${folder}\\` : folder
}

function matchesStandInSite(videoSite: string, filterSite: string): boolean {
  const a = videoSite.toLowerCase().replace(/\.[a-z]+$/, "")
  const b = filterSite.toLowerCase().replace(/\.[a-z]+$/, "")
  return videoSite.toLowerCase() === filterSite.toLowerCase() || a === b
}

function standInOriginOf(video: HistoryVideo): "tsundoku" | "browser" | "torrent" {
  if (video.site === "torrent") return "torrent"
  if (video.direct?.fromBrowser) return "browser"
  return "tsundoku"
}

/** The stand-in history the query matches, by origin, title, site, preset, folder, date bounds, kind, and missing file. */
function matchingHistory(query: HistoryQuery, count: number | null): HistoryVideo[] {
  const videos =
    query.watchedSource !== null
      ? watchedHistoryStandIns(query.watchedSource)
      : count === null
        ? historyStandIns
        : manyHistoryStandIns(count)
  const words = (query.search ?? "").trim().toLowerCase().split(/\s+/).filter(Boolean)
  const wantedFolder = query.folder ? normalizeHistoryFolderKey(query.folder) : null
  const found = videos.filter(
    (video) =>
      words.every((word) =>
        [
          video.title,
          video.uploader ?? "",
          video.url,
          video.site,
          video.siteName,
          video.lastDownload.filePath,
        ].some((field) => field.toLowerCase().includes(word)),
      ) &&
      (query.origin === null || standInOriginOf(video) === query.origin) &&
      (query.site === null || matchesStandInSite(video.site, query.site)) &&
      (query.preset === null || video.lastDownload.preset === query.preset) &&
      (wantedFolder === null || normalizeHistoryFolderKey(standInFolderPath(video.lastDownload.filePath)) === wantedFolder) &&
      (query.kind === null ||
        (query.kind === "post" && video.post !== null) ||
        (query.kind === "torrent" && video.site === "torrent") ||
        (query.kind === "file" && video.post === null && video.site !== "torrent" && video.files !== null) ||
        ((query.kind === "video" || query.kind === "audio") &&
          video.post === null &&
          video.site !== "torrent" &&
          video.files === null)) &&
      (query.files === null || (query.files === "missing") !== video.lastDownload.fileExists) &&
      (query.downloadedFrom === null || video.lastDownload.downloadedAt >= query.downloadedFrom) &&
      (query.downloadedUntil === null || video.lastDownload.downloadedAt < query.downloadedUntil),
  )
  // Grouped, each group's videos come together, as the core gives them.
  if (query.group === "none") return found
  const order = new Map(historyGroupsOf(query, found).map((group, index) => [group.key, index]))
  return found
    .map((video, index) => ({ video, index, group: order.get(standInGroup(query, video).key) ?? 0 }))
    .sort((first, second) => first.group - second.group || first.index - second.index)
    .map(({ video }) => video)
}

/** A stand-in video's group, roughly as the core works it out. */
function standInGroup(query: HistoryQuery, video: HistoryVideo): { key: string | null; label: string | null } {
  const folder = video.lastDownload.filePath.replace(/[\\/][^\\/]*$/, "")
  const month = new Date(video.lastDownload.downloadedAt * 1000).toISOString().slice(0, 7)
  switch (query.group) {
    case "site":
      return { key: video.site, label: video.siteName }
    case "destination":
      return { key: folder.toLowerCase(), label: folder }
    case "uploader":
      return { key: video.uploader?.toLowerCase() || null, label: video.uploader }
    case "month":
      return { key: month, label: month }
    case "none":
      return { key: null, label: null }
  }
}

/** The stand-in videos' groups, by key, months newest first and the rest by name, the videos without one last. */
function historyGroupsOf(query: HistoryQuery, videos: readonly HistoryVideo[]): HistoryGroupCount[] {
  const groups = new Map<string | null, HistoryGroupCount>()
  for (const video of videos) {
    const { key, label } = standInGroup(query, video)
    const group = groups.get(key)
    if (group) group.count += 1
    else groups.set(key, { key, label, count: 1 })
  }
  const sorted = [...groups.values()].sort((first, second) =>
    first.key === null || second.key === null
      ? Number(first.key === null) - Number(second.key === null)
      : (first.label ?? "").localeCompare(second.label ?? ""),
  )
  return query.group === "month" ? sorted.reverse() : sorted
}

/** A watched source's downloads: as many as its card counts, from its stand-in listing's items (an account's posts,
 * a channel's videos), the latest downloaded first, the fifth one's file gone. */
function watchedHistoryStandIns(sourceId: number): HistoryVideo[] {
  const source = watchedStandIns().find((watched) => watched.id === sourceId)
  if (!source) return []
  const listing = listingStandIn(source.kind === "account" && source.siteName === "instagram.com" ? "account" : "channel")
  const now = Math.floor(Date.now() / 1000)
  return listing.items.slice(10 + sourceId, 10 + sourceId + source.downloadedCount).map((item, index) => ({
    ...item.video,
    id: 1000 * sourceId + index,
    firstDownloadedAt: now - (index + 1) * 86_400,
    lastDownload: {
      ...historyStandIns[1].lastDownload,
      id: 1000 * sourceId + index,
      downloadedAt: now - (index + 1) * 86_400,
      fileExists: index !== 4,
    },
    downloadCount: 1,
    thumbnailFile: null,
    creatorPicture: null,
    aliases: [],
  }))
}

const pastDownloadStandIns: PastDownload[] = [
  historyStandIns[0].lastDownload,
  { ...historyStandIns[0].lastDownload, id: 9, preset: "Best Audio", format: "opus", downloadedAt: 1_792_800_000 },
]

const postStandIn: VideoPreview = {
  video: {
    site: "instagram",
    siteName: "instagram.com",
    videoId: "DfPQchkG1tg",
    url: "https://www.instagram.com/p/DfPQchkG1tg/",
    title: "A carousel of photos and clips from this week",
    uploader: "Instagram",
    durationSeconds: null,
    uploadDate: "2026-11-02",
    thumbnailUrl: "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg",
    bestHeight: null,
    post: { images: 2, videos: 4, others: 0 },
    files: null,
    postFiles: [
      "jNQXAC9IVRw",
      "dQw4w9WgXcQ",
      "aqz-KE-bpKQ",
      null,
      "M7lc1UVf-VE",
      "9bZkp7q19f0",
    ].map((id, index) => ({
      number: index + 1,
      video: index > 0 && index < 5,
      thumbnailUrl: id && `https://i.ytimg.com/vi/${id}/hqdefault.jpg`,
      picked: true,
    })),
  },
  lastDownload: null,
  inQueue: false,
  missingJsRuntime: false,
  mirrors: [],
}

/** The carousel again, downloaded before with two of its files left out (`leftOutFiles`). */
const postAgainStandIn: VideoPreview = {
  ...postStandIn,
  video: { ...postStandIn.video, videoId: "DfPQchkAgain", url: "https://www.instagram.com/p/DfPQchkAgain/" },
  lastDownload: { ...historyStandIns[0].lastDownload, preset: "", format: null, fileCount: 4 },
}

/** A shared folder's `count` files as a host lists them, its own name first in each path: two at its top, the rest in
 * nested folders, a block each. */
function sharedFolderFiles(count: number): SharedFile[] {
  const folders = ["Desktop/4K", "Desktop/Ultrawide", "Phone", "Extras/Sketches", "Extras/Process Videos"]
  const top = ["Read Me.txt", "Credits.txt"].slice(0, count)
  const perFolder = Math.max(1, Math.ceil((count - top.length) / folders.length))
  const inFolders = Array.from({ length: count - top.length }, (_, index) => {
    const folder = folders[Math.min(folders.length - 1, Math.floor(index / perFolder))]
    const number = String((index % perFolder) + 1).padStart(String(perFolder).length, "0")
    const video = folder.endsWith("Videos")
    return {
      path: `Wallpapers 2026/${folder}/${video ? "Timelapse" : "Wallpaper"} ${number}.${video ? "mp4" : "jpg"}`,
      size: video ? 48_000_000 + index * 1_234_567 : 1_500_000 + ((index * 7919) % 97) * 61_440,
      picked: true,
    }
  })
  return [...top.map((name, index) => ({ path: `Wallpapers 2026/${name}`, size: 2_048 + index * 517, picked: true })), ...inFolders]
}

/** A MEGA folder of `count` files (`?folder=2000` in the address for a big one). */
function sharedFolderStandInOf(count: number): VideoPreview {
  const sharedFiles = sharedFolderFiles(count)
  return {
    video: {
      site: "mega",
      siteName: "mega.nz",
      videoId: "AbCdEfGh",
      url: "https://mega.nz/folder/AbCdEfGh#key",
      title: "Wallpapers 2026",
      uploader: null,
      durationSeconds: null,
      uploadDate: "2026-10-30",
      thumbnailUrl: null,
      bestHeight: null,
      post: null,
      files: { count: sharedFiles.length, bytes: sharedFiles.reduce((sum, file) => sum + file.size, 0) },
      sharedFiles,
    },
    lastDownload: null,
    inQueue: false,
    missingJsRuntime: false,
    mirrors: [],
  }
}

const sharedFolderStandIn = sharedFolderStandInOf(25)

/** The folder again, downloaded before without five of its files (`leftOutSharedFiles`). */
const sharedFolderAgainStandIn: VideoPreview = {
  ...sharedFolderStandIn,
  video: { ...sharedFolderStandIn.video, videoId: "AgainAgain", url: "https://mega.nz/folder/AgainAgain#key" },
  lastDownload: { ...historyStandIns[0].lastDownload, preset: "", format: null, fileCount: 20 },
}

/** The files the folder downloaded before (`sharedFolderAgainStandIn`) didn't take. */
const sharedFolderLeftOut = [1, 7, 8, 15, 24]

/** A folder on Gofile as gallery-dl reads it: a post of files that aren't all pictures, each with its name and size
 * (the last with neither), so its files show as a list. */
const filePostStandIn: VideoPreview = {
  video: {
    site: "gofile",
    siteName: "gofile.io",
    videoId: "Ab12Cd",
    url: "https://gofile.io/d/Ab12Cd",
    title: "Game Jam Build",
    uploader: null,
    durationSeconds: null,
    uploadDate: "2026-11-01",
    thumbnailUrl: null,
    bestHeight: null,
    post: { images: 1, videos: 1, others: 4 },
    files: null,
    postFiles: (
      [
        ["Game Jam Build (Windows).zip", 734_003_200, false],
        ["Read Me.txt", 2_150, false],
        ["Cover.jpg", 412_000, false],
        ["Trailer.mp4", 96_468_992, true],
        ["Manual.pdf", 5_242_880, false],
        [null, null, false],
      ] as const
    ).map(([name, size, video], index) => ({
      number: index + 1,
      video,
      thumbnailUrl: null,
      picked: true,
      ...(name && { name }),
      ...(size && { size }),
    })),
  },
  lastDownload: null,
  inQueue: false,
  missingJsRuntime: false,
  mirrors: [],
}

/** The Gofile folder again, downloaded before with its second and sixth files left out (`leftOutFiles`). */
const filePostAgainStandIn: VideoPreview = {
  ...filePostStandIn,
  video: { ...filePostStandIn.video, videoId: "AgainAgain", url: "https://gofile.io/d/AgainAgain" },
  lastDownload: { ...historyStandIns[0].lastDownload, preset: "", format: null, fileCount: 4 },
}

/** The folder with only the files at `picked` ticked. */
function withSharedFilesPicked(video: VideoInfo, picked: number[]): VideoInfo {
  return { ...video, sharedFiles: video.sharedFiles?.map((file, index) => ({ ...file, picked: picked.includes(index) })) }
}

/** A magnet link to a torrent whose hash is `hash`, named `name`. */
function magnetStandIn(hash: string, name: string): string {
  return `magnet:?xt=urn:btih:${hash}&dn=${encodeURIComponent(name)}`
}

/** A torrent of `files` (paths inside its folder and sizes), read: as a shared folder is, its files ticked unless
 * `unticked` says otherwise. */
function torrentVideoStandIn(hash: string, name: string, files: [string, number][], unticked: number[] = []): VideoInfo {
  const sharedFiles = files.map(([path, size], index) => ({
    path: files.length > 1 ? `${name}/${path}` : path,
    size,
    picked: !unticked.includes(index),
  }))
  return {
    site: "torrent",
    siteName: "Torrent",
    videoId: hash,
    url: magnetStandIn(hash, name),
    title: name,
    uploader: null,
    durationSeconds: null,
    uploadDate: null,
    thumbnailUrl: null,
    bestHeight: null,
    post: null,
    files: { count: sharedFiles.length, bytes: sharedFiles.reduce((sum, file) => sum + file.size, 0) },
    sharedFiles: sharedFiles.length > 1 ? sharedFiles : [],
  }
}

function torrentStandIn(id: number, hash: string, fields: Partial<Torrent> = {}): Torrent {
  return {
    id,
    infoHash: hash,
    v1Hash: hash.length === 40 ? hash : null,
    v2Hash: hash.length === 64 ? hash : null,
    link: null,
    magnetLink: `magnet:?xt=urn:btih:${hash}`,
    name: null,
    customName: null,
    state: "ready",
    problem: null,
    readingSince: null,
    video: null,
    destination: null,
    folder: null,
    ruleId: null,
    downloadFolder: null,
    trackers: [],
    progress: null,
    hold: null,
    addedAt: Math.floor(Date.now() / 1000) - id * 60,
    finishedAt: null,
    lastDownload: null,
    startWhenRead: false,
    unpacking: false,
    unpackProblem: null,
    filesChanged: null,
    moveTo: null,
    moved: null,
    extractedTo: null,
    archivesCleaned: false,
    copied: false,
    ...fields,
  }
}

/** A started torrent's progress: `done` of `wanted` bytes, nothing moving unless `fields` says so. */
function torrentProgressStandIn(
  id: number,
  done: number,
  wanted: number,
  fields: Partial<TorrentProgress> = {},
): TorrentProgress {
  return {
    id,
    done,
    wanted,
    checked: null,
    downloadSpeed: 0,
    uploadSpeed: 0,
    peers: 0,
    seeds: 0,
    downloaded: done,
    uploaded: 0,
    secondsLeft: null,
    stalled: false,
    refused: null,
    seededSeconds: 0,
    seedingTarget: null,
    health: null,
    pieces: null,
    ...fields,
  }
}

/** A torrent of one file, started into the torrents' folder, as `fields` has it. */
function startedTorrentStandIn(id: number, hash: string, name: string, size: number, fields: Partial<Torrent>): Torrent {
  return torrentStandIn(id, hash, {
    link: magnetStandIn(hash, name),
    magnetLink: magnetStandIn(hash, name),
    name,
    video: torrentVideoStandIn(hash, name, [[name, size]]),
    destination: { folder: TORRENTS_FOLDER, source: { kind: "rule", number: 1 } },
    downloadFolder: TORRENTS_FOLDER,
    trackers: [{ url: "https://torrent.example.org/announce", name: "torrent.example.org" }],
    ...fields,
  })
}

const TORRENTS_FOLDER = String.raw`C:\Users\You\Downloads\Tsundoku\Torrent`

function pendingStandIn(id: number, link: string, fields: Partial<PendingLink> = {}): PendingLink {
  return {
    id,
    link,
    state: "ready",
    preview: null,
    error: null,
    presetId: null,
    folder: null,
    ruleId: null,
    startWhenRead: false,
    addedAt: 1_793_876_473 + id * 60,
    caught: false,
    fromFile: false,
    fromPage: false,
    hold: null,
    listing: null,
    creator: null,
    creatorPicture: null,
    savedListing: null,
    packageId: null,
    cookieSource: null,
    removedBefore: false,
    mirrors: [],
    ...fields,
  }
}

/** Web links with those whose path ends in .torrent set apart, as the core sorts them. */
function sortedLinks(links: string[], magnets: string[]): FoundLinks {
  const isTorrentFile = (link: string) => /\.torrent$/i.test(link.split(/[?#]/)[0])
  return { links: links.filter((link) => !isTorrentFile(link)), magnets, torrentFiles: links.filter(isTorrentFile) }
}

/** What api.ts returns when the UI runs in a plain browser, to check layouts without the app. */
const STAND_IN_LONG_PATHS_COMMAND = String.raw`Set-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem" -Name "LongPathsEnabled" -Value 1 -Type DWord`
const exactParameter = () =>
  typeof window === "undefined" ? null : new URLSearchParams(window.location.search).get("exact")
let standInExactBandwidth: ExactBandwidthStatus = {
  enabled: exactParameter() === "on",
  offerDismissed: exactParameter() === "dismissed",
  problem: null,
}

let standInLongPathsState: LongPathsStatus = {
  enabled: false,
  offerDismissed: false,
  fallbackCommand: STAND_IN_LONG_PATHS_COMMAND,
}
let standInRemovedLinksCount = 3

export const standIns = {
  /** A newer release, with `?update` in the address. */
  appUpdate: {
    version: "0.3.1",
    notes: [
      "### Added",
      "",
      "- **Batch Tag Editor** - Update tags across multiple queued items from the right-click menu.",
      "- **Proxy Health Check** - Test your SOCKS5 proxy directly from **Settings → Torrents**.",
      "",
      "### Fixed",
      "",
      "- **Long Titles** - Long titles no longer push row action buttons out of narrow cards. See the [README](https://github.com/Fuzen777/Tsundoku#readme).",
    ].join("\n"),
  },
  /** What changed since the last run, with `?whatsnew` in the address. */
  whatsNew: [
    {
      version: "0.3.0",
      date: "2026-12-20",
      body: [
        "Rolls up everything since 0.2.0 into the shared What's New experience.",
        "",
        "### Added",
        "",
        "- **What's New & Update Dialog** - Centered modal for post-update highlights, searchable changelog history, and update offers with live download progress.",
        "- **Download Options & Clip Trimmer** - Pick video **Resolution** pills, **Codec & Format** cards, and trim clips with live preview.",
        "",
        "### Improved",
        "",
        "- **Separate Pause Transfers** - Left-clicking the title bar Pause button pauses transfers while keeping **Watching the Clipboard** and **Scheduled Checks** running.",
      ].join("\n"),
    },
    {
      version: "0.2.239",
      date: "2026-12-20",
      body: "### Fixed\n\n- **Original Audio Track Priority** - Original audio tracks stay pinned first and marked **Best** even when a dubbed track has a higher bitrate.",
    },
  ] satisfies ChangelogSection[],
  /** Every version's changes, for the What's New dialog opened from Settings → Info → About. */
  releaseNotes: [
    {
      version: "0.3.0",
      date: "2026-12-20",
      body: [
        "Rolls up everything since 0.2.0 into the shared What's New experience.",
        "",
        "### Added",
        "",
        "- **What's New & Update Dialog** - Centered modal for post-update highlights, searchable changelog history, and update offers with live download progress.",
        "- **Torrents** - Download and seed torrents via built-in libtorrent with **Slots**, **Rings**, and **Compact** layouts.",
        "",
        "### Improved",
        "",
        "- **Feeds & Adaptive Scheduling** - Renamed Watched to **Feeds** with **Cards** and **Compact** layouts and per-source **Auto** / **Manual** / **Off** schedules.",
        "",
        "### Fixed",
        "",
        "- **Browser Hand-Over & Toast Stacking** - Fixed slow-connection hand-over races and unified extension toast stacking.",
      ].join("\n"),
    },
    {
      version: "0.2.0",
      date: "2026-11-18",
      body: [
        "Everything since 0.1.0.",
        "",
        "### Added",
        "",
        "- **Posts of images**: Instagram, X, Bluesky, Pixiv, Tumblr and other image posts preview and download.",
        "- **Shared files and folders**: MEGA, MediaFire, Google Drive, Dropbox, OneDrive and more download directly.",
      ].join("\n"),
    },
    {
      version: "0.1.0",
      date: "2026-11-05",
      body: "The first release.\n\n### New\n\n- **Install and update**: a per-user installer with automatic update checks.",
    },
  ] satisfies ChangelogSection[],
  /** A copy that looks: its word on libtorrent, with `?libtorrent` in the address: a newer release, announced. */
  browserStatus: {
    helper: { kind: "registered" },
    pipeError: null,
    take: "take",
    browsers: [
      {
        browser: "zen",
        name: "Zen",
        chromium: false,
        extensionsPage: { address: "about:addons", opens: true },
        last: {
          browser: "Zen",
          engine: "Firefox 161.0.1",
          extension: "0.5.5",
          mode: "on",
          opener: null,
          at: Date.now() - 4 * 60_000,
        },
        connected: true,
        outdated: false,
      },
      {
        browser: "dia",
        name: "Dia",
        chromium: true,
        extensionsPage: { address: "dia://extensions", opens: false },
        last: null,
        connected: false,
        outdated: false,
      },
      {
        browser: "edge",
        name: "Edge",
        chromium: true,
        extensionsPage: { address: "edge://extensions", opens: false },
        last: {
          browser: "Edge",
          engine: "Chromium 159",
          extension: "0.5.5",
          mode: "on",
          opener: null,
          at: Date.now() - 3 * 3_600_000,
        },
        connected: false,
        outdated: false,
      },
    ],
    extension: {
      version: "0.5.5",
      file: String.raw`C:\Users\You\AppData\Local\io.github.fuzen777.tsundoku\browser-extension\Tsundoku Extension 0.5.5.xpi`,
      folder: String.raw`C:\Users\You\AppData\Local\io.github.fuzen777.tsundoku\browser-extension\Chromium`,
      error: null,
    },
  } satisfies BrowserStatus,
  /** What the browser showed, as Settings → Browser lists it: each verdict and reason once. */
  browserSeen: (): SeenDownload[] => {
    const now = Date.now()
    const seen = (
      id: string,
      minutesAgo: number,
      fields: Partial<SeenDownload> & Pick<SeenDownload, "name" | "site" | "verdict">,
    ): SeenDownload => ({
      id,
      at: now - minutesAgo * 60_000,
      via: "headers",
      size: 48_200_000,
      kind: "application/zip",
      redirected: false,
      answeredIn: 180,
      browser: { kind: "finished", size: 48_200_000 },
      ...fields,
    })
    return [
      seen("o9", 0, { name: "Build Artifact.zip", site: "github.com", verdict: { kind: "taken" }, browser: { kind: "cancelled" } }),
      seen("o8", 0, { name: "Release 2.5.zip", site: "github.com", via: "downloads", verdict: { kind: "adopted" } }),
      seen("o7", 1, { name: "Release 2.4.zip", site: "github.com", verdict: { kind: "looking" }, answeredIn: null, browser: null }),
      seen("o6", 2, { name: "Photos.7z", site: "drive.google.com", redirected: true, verdict: { kind: "wouldTake" } }),
      seen("o5", 3, { name: "Patch Notes.pdf", site: "example.com", verdict: { kind: "left", reason: { kind: "refused", status: 410 } } }),
      seen("o4", 8, { name: "Setup.exe", site: "example.org", verdict: { kind: "left", reason: { kind: "page" } }, browser: { kind: "cancelled" } }),
      seen("o3", 15, { name: "Archive.rar", site: "files.example.net", verdict: { kind: "left", reason: { kind: "otherSize", browser: 48_200_000, site: 1_024 } } }),
      seen("o2", 32, { name: "Notes.txt", site: "example.com", via: "downloads", size: null, verdict: { kind: "left", reason: { kind: "late", ms: 4200 } } }),
      seen("o1", 40, { name: "Manual Pick.pdf", site: "example.com", via: "downloads", answeredIn: 0, verdict: { kind: "left", reason: { kind: "pickedFolder" } } }),
      seen("n1", 47, { name: "Statement.pdf", site: "bank.example", via: null, size: null, answeredIn: null, browser: null, verdict: { kind: "left", reason: { kind: "form", method: "POST" } } }),
    ]
  },
  libtorrentRelease: {
    linked: "2.1.3",
    newer: { version: "2.1.4", page: "https://github.com/arvidn/libtorrent/releases/tag/v2.1.4" },
    announce: true,
  } satisfies LibtorrentNotice,
  appInfo: {
    version: "browser",
    isDev: false,
    dataFolder: String.raw`C:\Users\You\AppData\Local\io.github.fuzen777.tsundoku`,
    startedInTray: false,
    portable: false,
    installStatus: "installed",
    dataLocation: "appdata",
    otherDataFolder: String.raw`D:\Apps\Tsundoku\data`,
    canUseLocalData: true,
    readOnlyReason: null,
  } satisfies AppInfo,
  getExactBandwidthStatus: (): ExactBandwidthStatus => ({ ...standInExactBandwidth }),
  setExactBandwidth: (on: boolean): ExactBandwidthOutcome => {
    if (exactParameter() === "declined") return { kind: "cancelled" }
    if (exactParameter() === "failed") return { kind: "failed", detail: "Access is denied. (os error 5)" }
    standInExactBandwidth = {
      ...standInExactBandwidth,
      enabled: on,
      offerDismissed: standInExactBandwidth.offerDismissed || !on,
    }
    return { kind: "done" }
  },
  dismissExactBandwidthOffer: (): ExactBandwidthStatus => {
    standInExactBandwidth = { ...standInExactBandwidth, offerDismissed: true }
    return { ...standInExactBandwidth }
  },
  getLongPathsStatus: (): LongPathsStatus => ({ ...standInLongPathsState }),
  enableLongPaths: (): EnableLongPathsOutcome => {
    const mode = typeof window === "undefined" ? null : new URLSearchParams(window.location.search).get("longPaths")
    if (mode === "cancelled") return { kind: "cancelled" }
    if (mode === "failed") return { kind: "failed", detail: "Registry update exited with status 5." }
    standInLongPathsState = { ...standInLongPathsState, enabled: true }
    return { kind: "enabled" }
  },
  dismissLongPathsOffer: (): LongPathsStatus => {
    standInLongPathsState = { ...standInLongPathsState, offerDismissed: true }
    return { ...standInLongPathsState }
  },
  initialLongPathsNotice: (): LongPathsNotice | null => {
    if (typeof window === "undefined") return null
    const notice = new URLSearchParams(window.location.search).get("longPathsNotice")
    if (notice === "truncated") return { kind: "truncated", itemTitle: "Summer Artwork Collection" }
    if (notice === "error") return { kind: "pathTooLongError", itemTitle: "Deep Nested Archive" }
    return null
  },
  /** With `?setup`, every tool sets up at once, so the steps after the tools can be looked at. */
  setUpTool: (id: ToolId): ToolStatus => ({ id, setup: "managed", path: null, version: "2026.12.01", problem: null }),
  firstRunOptions: (portable: boolean): FirstRunOptions => {
    const dataFolder = portable ? String.raw`E:\Tsundoku\data` : String.raw`C:\Users\You\AppData\Local\io.github.fuzen777.tsundoku`
    return {
      needed: true,
      toolsFolder: String.raw`${dataFolder}\tools`,
      cacheFolder: String.raw`${dataFolder}\cache`,
      defaultDownloadFolder: String.raw`C:\Users\You\Downloads\Tsundoku`,
      besideAppFolder: portable ? String.raw`E:\Tsundoku\Downloads` : null,
      installedToolsFolder: portable ? String.raw`C:\Users\You\AppData\Local\io.github.fuzen777.tsundoku\tools` : null,
      installedToolsFound: portable,
      chosen: null,
    }
  },
  toolsOverview: {
    tools: [
      {
        id: "ytDlp",
        setup: "managed",
        path: String.raw`C:\Users\You\AppData\Local\Tsundoku\tools\yt-dlp\yt-dlp.exe`,
        version: "2026.10.26",
        problem: null,
      },
      {
        id: "ffmpeg",
        setup: "external",
        path: String.raw`C:\Program Files\ffmpeg\bin\ffmpeg.exe`,
        version: "9.0.2-full_build-www.gyan.dev",
        problem: null,
      },
      { id: "deno", setup: null, path: null, version: null, problem: null },
      { id: "galleryDl", setup: null, path: null, version: null, problem: null },
    ],
    ytDlpChannel: "stable",
    caches: "dataFolder",
    cacheFolder: String.raw`C:\Users\You\AppData\Local\io.github.fuzen777.tsundoku\cache`,
  } satisfies ToolsOverview,
  detectedTools: [
    {
      id: "ytDlp",
      found: {
        path: String.raw`C:\Users\You\AppData\Local\Microsoft\WinGet\Links\yt-dlp.exe`,
        version: "2026.10.26",
        isManaged: false,
      },
    },
    { id: "ffmpeg", found: null },
    { id: "deno", found: null },
    { id: "galleryDl", found: null },
  ] satisfies DetectedTool[],
  toolDownloads: [
    { id: "ytDlp", size: 23_575_744 },
    { id: "ffmpeg", size: 90_993_957 },
    { id: "deno", size: 42_917_472 },
    { id: "galleryDl", size: 22_649_344 },
  ] satisfies ToolDownload[],
  presetsOverview: {
    presets: presetStandIns,
    defaultId: "best-video",
    builtInIds: presetStandIns.map((preset) => preset.id),
    removedBuiltIns: [],
    defaultFolder: String.raw`C:\Users\You\Downloads\Tsundoku`,
  } satisfies PresetsOverview,
  videoFormats: (_params: VideoFormatsParams): VideoFormats => ({
    videoOptions: [
      {
        id: "401+140-en",
        videoFormatId: "401",
        audioFormatId: "140-en",
        formatSelector: "401+140-en",
        height: 2160,
        width: 3840,
        fps: 60,
        videoCodec: "AV1",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 557_700_000,
        recommended: true,
      },
      {
        id: "313+251-en",
        videoFormatId: "313",
        audioFormatId: "251-en",
        formatSelector: "313+251-en",
        height: 2160,
        width: 3840,
        fps: 60,
        videoCodec: "VP9",
        audioCodec: "Opus",
        container: "mkv",
        estimatedBytes: 1_800_000_000,
        recommended: false,
      },
      {
        id: "400+140-en",
        videoFormatId: "400",
        audioFormatId: "140-en",
        formatSelector: "400+140-en",
        height: 1440,
        width: 2560,
        fps: 60,
        videoCodec: "AV1",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 296_200_000,
        recommended: false,
      },
      {
        id: "271+251-en",
        videoFormatId: "271",
        audioFormatId: "251-en",
        formatSelector: "271+251-en",
        height: 1440,
        width: 2560,
        fps: 60,
        videoCodec: "VP9",
        audioCodec: "Opus",
        container: "mkv",
        estimatedBytes: 542_100_000,
        recommended: false,
      },
      {
        id: "399+140-en",
        videoFormatId: "399",
        audioFormatId: "140-en",
        formatSelector: "399+140-en",
        height: 1080,
        width: 1920,
        fps: 30,
        videoCodec: "AV1",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 170_800_000,
        recommended: false,
      },
      {
        id: "248+251-en",
        videoFormatId: "248",
        audioFormatId: "251-en",
        formatSelector: "248+251-en",
        height: 1080,
        width: 1920,
        fps: 30,
        videoCodec: "VP9",
        audioCodec: "Opus",
        container: "mkv",
        estimatedBytes: 208_100_000,
        recommended: false,
      },
      {
        id: "137+140-en",
        videoFormatId: "137",
        audioFormatId: "140-en",
        formatSelector: "137+140-en",
        height: 1080,
        width: 1920,
        fps: 30,
        videoCodec: "H.264",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 277_600_000,
        recommended: false,
      },
      {
        id: "398+140-en",
        videoFormatId: "398",
        audioFormatId: "140-en",
        formatSelector: "398+140-en",
        height: 720,
        width: 1280,
        fps: 30,
        videoCodec: "AV1",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 168_900_000,
        recommended: false,
      },
      {
        id: "247+251-en",
        videoFormatId: "247",
        audioFormatId: "251-en",
        formatSelector: "247+251-en",
        height: 720,
        width: 1280,
        fps: 30,
        videoCodec: "VP9",
        audioCodec: "Opus",
        container: "mkv",
        estimatedBytes: 144_100_000,
        recommended: false,
      },
      {
        id: "22",
        videoFormatId: "22",
        audioFormatId: null,
        formatSelector: "22",
        height: 720,
        width: 1280,
        fps: 30,
        videoCodec: "H.264",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 115_400_000,
        recommended: false,
      },
      {
        id: "397+140-en",
        videoFormatId: "397",
        audioFormatId: "140-en",
        formatSelector: "397+140-en",
        height: 480,
        width: 854,
        fps: 30,
        videoCodec: "AV1",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 66_300_000,
        recommended: false,
      },
      {
        id: "135+140-en",
        videoFormatId: "135",
        audioFormatId: "140-en",
        formatSelector: "135+140-en",
        height: 480,
        width: 854,
        fps: 30,
        videoCodec: "H.264",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 80_800_000,
        recommended: false,
      },
      {
        id: "18",
        videoFormatId: "18",
        audioFormatId: null,
        formatSelector: "18",
        height: 360,
        width: 640,
        fps: 30,
        videoCodec: "H.264",
        audioCodec: "AAC",
        container: "mp4",
        estimatedBytes: 42_500_000,
        recommended: false,
      },
    ],
    audioOptions: [
      {
        id: "251-en",
        formatId: "251-en",
        formatSelector: "251-en",
        codec: "Opus",
        ext: "webm",
        abrKbps: 118,
        language: "en-US",
        languagePreference: 10,
        isOriginal: true,
        estimatedBytes: 24_100_000,
        recommended: true,
      },
      {
        id: "140-en",
        formatId: "140-en",
        formatSelector: "140-en",
        codec: "AAC",
        ext: "m4a",
        abrKbps: 128,
        language: "en-US",
        languagePreference: 10,
        isOriginal: true,
        estimatedBytes: 26_800_000,
        recommended: false,
      },
      {
        id: "251-ta",
        formatId: "251-ta",
        formatSelector: "251-ta",
        codec: "Opus",
        ext: "webm",
        abrKbps: 119,
        language: "ta",
        languagePreference: -10,
        isOriginal: false,
        estimatedBytes: 24_400_000,
        recommended: false,
      },
      {
        id: "140-ta",
        formatId: "140-ta",
        formatSelector: "140-ta",
        codec: "AAC",
        ext: "m4a",
        abrKbps: 128,
        language: "ta",
        languagePreference: -10,
        isOriginal: false,
        estimatedBytes: 26_900_000,
        recommended: false,
      },
      {
        id: "251-ja",
        formatId: "251-ja",
        formatSelector: "251-ja",
        codec: "Opus",
        ext: "webm",
        abrKbps: 116,
        language: "ja",
        languagePreference: -10,
        isOriginal: false,
        estimatedBytes: 23_800_000,
        recommended: false,
      },
      {
        id: "140-ja",
        formatId: "140-ja",
        formatSelector: "140-ja",
        codec: "AAC",
        ext: "m4a",
        abrKbps: 128,
        language: "ja",
        languagePreference: -10,
        isOriginal: false,
        estimatedBytes: 26_700_000,
        recommended: false,
      },
      {
        id: "251-fr",
        formatId: "251-fr",
        formatSelector: "251-fr",
        codec: "Opus",
        ext: "webm",
        abrKbps: 115,
        language: "fr-FR",
        languagePreference: -10,
        isOriginal: false,
        estimatedBytes: 23_500_000,
        recommended: false,
      },
      {
        id: "140-fr",
        formatId: "140-fr",
        formatSelector: "140-fr",
        codec: "AAC",
        ext: "m4a",
        abrKbps: 128,
        language: "fr-FR",
        languagePreference: -10,
        isOriginal: false,
        estimatedBytes: 26_600_000,
        recommended: false,
      },
    ],
    videoStreams: [
      {
        formatId: "401",
        ext: "mp4",
        width: 3840,
        height: 2160,
        fps: 60,
        vcodec: "AV1",
        acodec: null,
        hasVideo: true,
        hasAudio: false,
        tbrKbps: 18500,
        vbrKbps: 18500,
        abrKbps: null,
        filesize: 530_900_000,
        formatNote: "2160p60",
        language: null,
        isOriginalAudio: false,
      },
      {
        formatId: "313",
        ext: "webm",
        width: 3840,
        height: 2160,
        fps: 60,
        vcodec: "VP9",
        acodec: null,
        hasVideo: true,
        hasAudio: false,
        tbrKbps: 24000,
        vbrKbps: 24000,
        abrKbps: null,
        filesize: 1_767_600_000,
        formatNote: "2160p60",
        language: null,
        isOriginalAudio: false,
      },
      {
        formatId: "137",
        ext: "mp4",
        width: 1920,
        height: 1080,
        fps: 30,
        vcodec: "H.264",
        acodec: null,
        hasVideo: true,
        hasAudio: false,
        tbrKbps: 4200,
        vbrKbps: 4200,
        abrKbps: null,
        filesize: 250_800_000,
        formatNote: "1080p",
        language: null,
        isOriginalAudio: false,
      },
      {
        formatId: "22",
        ext: "mp4",
        width: 1280,
        height: 720,
        fps: 30,
        vcodec: "H.264",
        acodec: "AAC",
        hasVideo: true,
        hasAudio: true,
        tbrKbps: 1800,
        vbrKbps: null,
        abrKbps: null,
        filesize: 115_400_000,
        formatNote: "720p",
        language: null,
        isOriginalAudio: false,
      },
    ],
    audioStreams: [
      {
        formatId: "251-en",
        ext: "webm",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "Opus",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 118,
        vbrKbps: null,
        abrKbps: 118,
        filesize: 24_100_000,
        formatNote: "medium, original (default)",
        language: "en-US",
        languagePreference: 10,
        isOriginalAudio: true,
      },
      {
        formatId: "140-en",
        ext: "m4a",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "AAC",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 128,
        vbrKbps: null,
        abrKbps: 128,
        filesize: 26_800_000,
        formatNote: "medium, original (default)",
        language: "en-US",
        languagePreference: 10,
        isOriginalAudio: true,
      },
      {
        formatId: "251-ta",
        ext: "webm",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "Opus",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 119,
        vbrKbps: null,
        abrKbps: 119,
        filesize: 24_400_000,
        formatNote: "medium, Tamil",
        language: "ta",
        languagePreference: -10,
        isOriginalAudio: false,
      },
      {
        formatId: "140-ta",
        ext: "m4a",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "AAC",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 128,
        vbrKbps: null,
        abrKbps: 128,
        filesize: 26_900_000,
        formatNote: "medium, Tamil",
        language: "ta",
        languagePreference: -10,
        isOriginalAudio: false,
      },
      {
        formatId: "251-ja",
        ext: "webm",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "Opus",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 116,
        vbrKbps: null,
        abrKbps: 116,
        filesize: 23_800_000,
        formatNote: "medium, Japanese",
        language: "ja",
        languagePreference: -10,
        isOriginalAudio: false,
      },
      {
        formatId: "140-ja",
        ext: "m4a",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "AAC",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 128,
        vbrKbps: null,
        abrKbps: 128,
        filesize: 26_700_000,
        formatNote: "medium, Japanese",
        language: "ja",
        languagePreference: -10,
        isOriginalAudio: false,
      },
      {
        formatId: "251-fr",
        ext: "webm",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "Opus",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 115,
        vbrKbps: null,
        abrKbps: 115,
        filesize: 23_500_000,
        formatNote: "medium, French",
        language: "fr-FR",
        languagePreference: -10,
        isOriginalAudio: false,
      },
      {
        formatId: "140-fr",
        ext: "m4a",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "AAC",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 128,
        vbrKbps: null,
        abrKbps: 128,
        filesize: 26_600_000,
        formatNote: "medium, French",
        language: "fr-FR",
        languagePreference: -10,
        isOriginalAudio: false,
      },
      {
        formatId: "140-drc",
        ext: "m4a",
        width: null,
        height: null,
        fps: null,
        vcodec: null,
        acodec: "AAC",
        hasVideo: false,
        hasAudio: true,
        tbrKbps: 129,
        vbrKbps: null,
        abrKbps: 129,
        filesize: 26_920_000,
        formatNote: "medium, DRC",
        language: "en-US",
        languagePreference: 10,
        isOriginalAudio: true,
      },
    ],
    subtitles: [
      { code: "en", name: "English", automatic: false },
      { code: "ja", name: "Japanese", automatic: false },
      { code: "fr", name: "French", automatic: true },
    ],
    cached: true,
    clipPreview: {
      storyboard: {
        width: 320,
        height: 180,
        rows: 2,
        columns: 2,
        totalDurationSeconds: Math.max(19, _params.video.durationSeconds ?? 120),
        fragments: [
          {
            token: `data:image/svg+xml,${encodeURIComponent(
              `<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360" viewBox="0 0 640 360">
                <rect x="0" y="0" width="320" height="180" fill="#0f172a"/>
                <circle cx="84" cy="90" r="34" fill="#165e83"/>
                <text x="160" y="86" fill="#f8fafc" font-family="system-ui,sans-serif" font-size="22" font-weight="700" text-anchor="middle">Scene 1</text>
                <text x="160" y="114" fill="#94a3b8" font-family="system-ui,sans-serif" font-size="14" text-anchor="middle">Intro</text>
                <rect x="320" y="0" width="320" height="180" fill="#1e293b"/>
                <rect x="360" y="54" width="68" height="68" rx="12" fill="#236e98"/>
                <text x="480" y="86" fill="#f8fafc" font-family="system-ui,sans-serif" font-size="22" font-weight="700" text-anchor="middle">Scene 2</text>
                <text x="480" y="114" fill="#94a3b8" font-family="system-ui,sans-serif" font-size="14" text-anchor="middle">Middle</text>
                <rect x="0" y="180" width="320" height="180" fill="#172554"/>
                <polygon points="84,230 118,292 50,292" fill="#38bdf8"/>
                <text x="160" y="266" fill="#f8fafc" font-family="system-ui,sans-serif" font-size="22" font-weight="700" text-anchor="middle">Scene 3</text>
                <text x="160" y="294" fill="#bae6fd" font-family="system-ui,sans-serif" font-size="14" text-anchor="middle">Highlight</text>
                <rect x="320" y="180" width="320" height="180" fill="#1e1b4b"/>
                <circle cx="404" cy="270" r="30" fill="#6366f1"/>
                <text x="480" y="266" fill="#f8fafc" font-family="system-ui,sans-serif" font-size="22" font-weight="700" text-anchor="middle">Scene 4</text>
                <text x="480" y="294" fill="#c7d2fe" font-family="system-ui,sans-serif" font-size="14" text-anchor="middle">Outro</text>
              </svg>`,
            )}`,
            durationSeconds: Math.max(19, _params.video.durationSeconds ?? 120),
          },
        ],
      },
    },
  }),
  createCustomPreset(preset: Preset): Preset {
    const nextNumber =
      standIns.presetsOverview.presets
        .map((existing) => existing.id.match(/^custom-(\d+)$/)?.[1])
        .filter((n): n is string => n !== undefined)
        .reduce((max, n) => Math.max(max, Number(n)), 0) + 1
    const created: Preset = {
      ...preset,
      id: `custom-${nextNumber}`,
      name: preset.name.trim(),
      formatSelector: undefined,
    }
    standIns.presetsOverview = {
      ...standIns.presetsOverview,
      presets: [...standIns.presetsOverview.presets, created],
    }
    return created
  },
  downloadLog: {
    text: [
      "[youtube] Extracting URL: https://www.youtube.com/watch?v=jNQXAC9IVRw",
      "[download] Destination: Me at the zoo [jNQXAC9IVRw].mp4",
      "[download]  42.0% of 1.20MiB at 1.10MiB/s ETA 00:01",
    ].join("\n"),
    cut: false,
  } satisfies DownloadLog,
  presetArguments: ["-f", "bv*+ba/b", "--merge-output-format", "mkv", "-o", "%(title).150B [%(id)s].%(ext)s"],
  /** A page of the history, searched by title, posts or not, and missing files: a few videos, or `count` of them. */
  historyPage: (query: HistoryQuery, offset: number, limit: number, count: number | null): HistoryPage => {
    const found = matchingHistory(query, count)
    return { videos: found.slice(offset, offset + limit), total: found.length }
  },
  renamePendingLink: (id: number, name: string): void => {
    const index = standIns.pendingLinks.findIndex((item) => item.id === id)
    if (index < 0) return
    const current = standIns.pendingLinks[index]
    standIns.pendingLinks[index] = {
      ...current,
      customName: name,
      preview: current.preview
        ? { ...current.preview, video: { ...current.preview.video, title: name } }
        : null,
    }
    notifyStandInPending()
  },
  switchPendingMirror: (id: number, mirrorUrl: string): void => {
    const idx = standIns.pendingLinks.findIndex((item) => item.id === id)
    if (idx < 0) return
    const current = standIns.pendingLinks[idx]
    const target = current.mirrors.find((entry) => entry.url === mirrorUrl)
    if (!target) return
    const hostName = target.hostName
    const fallbackTitle = (() => {
      try {
        return new URL(target.url).pathname.split("/").filter(Boolean).find((part) => /\.[a-z\d]{2,5}$/i.test(part)) ?? target.hostName
      } catch {
        return target.hostName
      }
    })()
    const nextVideo: VideoInfo = current.preview
      ? { ...current.preview.video, url: target.url, siteName: hostName, site: hostName.split(".")[0] ?? hostName }
      : {
          site: hostName.split(".")[0] ?? hostName,
          siteName: hostName,
          videoId: `mirror-${id}`,
          url: target.url,
          title: fallbackTitle,
          uploader: null,
          durationSeconds: null,
          uploadDate: null,
          thumbnailUrl: null,
          bestHeight: null,
          post: null,
          files: { count: 1, bytes: 64_000_000 },
        }
    const nextMirrors = current.mirrors.map((entry) =>
      entry.url === target.url ? { ...entry, status: "ready" as const } : entry,
    )
    const updated: PendingLink = {
      ...current,
      link: target.url,
      state: "ready",
      error: null,
      mirrors: nextMirrors,
      preview: current.preview
        ? { ...current.preview, video: nextVideo, mirrors: nextMirrors }
        : { video: nextVideo, lastDownload: null, inQueue: false, missingJsRuntime: false, mirrors: nextMirrors },
    }
    standIns.pendingLinks = standIns.pendingLinks.map((item) => (item.id === id ? updated : item))
    notifyStandInPending()
  },
  tryNextPendingMirror: (id: number): void => {
    const current = standIns.pendingLinks.find((item) => item.id === id)
    if (!current) return
    const next = current.mirrors.find(
      (entry) => entry.kind === "mirror" && entry.url !== current.link && (entry.status === "ready" || entry.status === "untried"),
    )
    if (next) standIns.switchPendingMirror(id, next.url)
  },
  switchQueueMirror: (id: number, mirrorUrl: string): QueueItem => {
    const current = standIns.queueItems.find((item) => item.id === id)
    if (!current) throw new Error("Queue item not found")
    const target = current.mirrors.find((entry) => entry.url === mirrorUrl)
    if (!target) throw new Error("Mirror not found")
    const hostName = target.hostName
    const updated: QueueItem = {
      ...current,
      state: "waiting",
      error: null,
      video: {
        ...current.video,
        url: target.url,
        siteName: hostName,
        site: hostName.split(".")[0] ?? hostName,
      },
      mirrors: current.mirrors.map((entry) =>
        entry.url === target.url ? { ...entry, status: "ready" } : entry,
      ),
    }
    standIns.queueItems = standIns.queueItems.map((item) => (item.id === id ? updated : item))
    notifyStandInQueue()
    return updated
  },
  tryNextQueueMirror: (id: number): QueueItem => {
    const current = standIns.queueItems.find((item) => item.id === id)
    if (!current) throw new Error("Queue item not found")
    const next = current.mirrors.find(
      (entry) => entry.kind === "mirror" && entry.url !== current.video.url && (entry.status === "ready" || entry.status === "untried"),
    )
    if (!next) throw new Error("No alternate mirror available")
    return standIns.switchQueueMirror(id, next.url)
  },
  relinkDownload: async (id: number, options: RelinkOptions): Promise<QueueItem> => {
    await new Promise((resolve) => window.setTimeout(resolve, 120))
    const current = standIns.queueItems.find((item) => item.id === id)
    if (!current) throw { kind: "notFound" } satisfies DownloadError
    const trimmed = options.url.trim()
    if (!/^https?:\/\//i.test(trimmed)) {
      throw { kind: "relinkInvalidUrl" } satisfies DownloadError
    }
    const expected = current.video.files?.bytes ?? current.progress?.totalBytes ?? 0
    if (trimmed.includes("mismatch")) {
      throw {
        kind: "relinkSizeMismatch",
        expected: expected || 128_000_000,
        actual: 64_000_000,
      } satisfies DownloadError
    }
    if (trimmed.includes("norange")) {
      throw { kind: "relinkRangeUnsupported" } satisfies DownloadError
    }
    if (trimmed.includes("403")) {
      throw { kind: "relinkHttpStatus", status: 403 } satisfies DownloadError
    }
    let hostName: string
    try {
      hostName = new URL(trimmed).hostname.replace(/^www\./i, "")
    } catch {
      throw { kind: "relinkInvalidUrl" } satisfies DownloadError
    }
    const mirrors = current.mirrors.some((entry) => entry.url === current.video.url)
      ? current.mirrors
      : [
          ...current.mirrors,
          {
            url: current.video.url,
            hostName: current.video.siteName,
            status: "failed" as const,
            kind: "mirror" as const,
          },
        ]
    const updated: QueueItem = {
      ...current,
      state: "waiting",
      error: null,
      video: {
        ...current.video,
        url: trimmed,
        siteName: hostName,
        site: hostName,
      },
      mirrors,
    }
    standIns.queueItems = standIns.queueItems.map((item) => (item.id === id ? updated : item))
    notifyStandInQueue()
    return updated
  },
  prefetchPendingLinks: (ids: number[], forceRefresh: boolean): number => {
    const idSet = new Set(ids)
    const toFetch: number[] = []
    standIns.pendingLinks = standIns.pendingLinks.map((item) => {
      if (!idSet.has(item.id) || item.state !== "needsPicking" || item.prefetchState) return item
      if (!forceRefresh && item.savedListing !== null) return item
      toFetch.push(item.id)
      return { ...item, prefetchState: "fetching", prefetchError: undefined }
    })
    if (toFetch.length === 0) return 0
    notifyStandInPending()
    window.setTimeout(() => {
      standIns.pendingLinks = standIns.pendingLinks.map((item) => {
        if (!toFetch.includes(item.id) || item.prefetchState !== "fetching") return item
        const listing = listingStandIn(item.listing === "account" ? "account" : "channel")
        const existingCount = item.savedListing?.itemCount ?? listing.items.length
        return {
          ...item,
          prefetchState: undefined,
          prefetchError: undefined,
          savedListing: {
            kind: item.listing ?? listing.kind,
            title: item.link.includes("soundcloud") ? "An Album" : listing.title,
            siteName: new URL(item.link).hostname.replace(/^www\./, ""),
            thumbnailUrl: listing.thumbnailUrl,
            itemCount: forceRefresh ? existingCount + 2 : listing.items.length,
            newestOnly: listing.newestOnly,
            hasMore: listing.more !== null,
            total: listing.total,
            pickedCount: item.savedListing?.pickedCount ?? null,
          },
        }
      })
      notifyStandInPending()
    }, 120)
    return toFetch.length
  },
  cancelPendingPrefetch: (ids: number[]): void => {
    const idSet = new Set(ids)
    let changed = false
    standIns.pendingLinks = standIns.pendingLinks.map((item) => {
      if (!idSet.has(item.id) || (!item.prefetchState && !item.prefetchError)) return item
      changed = true
      return { ...item, prefetchState: undefined, prefetchError: undefined }
    })
    if (changed) notifyStandInPending()
  },
  /** A name with "lecture" in it moves to the Lectures rule's folder, to try the rename dialog's offer in a browser. */
  renameMove: (name: string): RenameMove | null =>
    /lecture/i.test(name) ? { folder: String.raw`C:\Users\You\Downloads\Tsundoku\Lectures`, ruleName: "Lectures" } : null,
  renameQueueItem: (id: number, name: string): QueueItem => {
    const index = standIns.queueItems.findIndex((item) => item.id === id)
    if (index < 0) throw { kind: "notFound" }
    const current = standIns.queueItems[index]
    const updated: QueueItem = {
      ...current,
      customName: name,
      video: { ...current.video, title: name },
      result: current.result
        ? {
            ...current.result,
            filePath: renameStandInPath(current.result.filePath, name, (current.video.post?.images ?? 0) + (current.video.post?.videos ?? 0) + (current.video.post?.others ?? 0) > 1),
          }
        : null,
    }
    standIns.queueItems[index] = updated
    return updated
  },
  renameHistoryItem: (videoRow: number, name: string): string => {
    const index = historyStandIns.findIndex((item) => item.id === videoRow)
    if (index < 0) throw { kind: "notFound" }
    const current = historyStandIns[index]
    const newPath = renameStandInPath(current.lastDownload.filePath, name, current.lastDownload.fileCount > 1)
    historyStandIns[index] = {
      ...current,
      title: name,
      lastDownload: { ...current.lastDownload, filePath: newPath },
    }
    return newPath
  },
  renameTorrent: (id: number, name: string): void => {
    const index = standIns.torrents.findIndex((item) => item.id === id)
    if (index < 0) throw { kind: "notFound" }
    const current = standIns.torrents[index]
    standIns.torrents[index] = {
      ...current,
      name,
      customName: name,
      video: current.video ? { ...current.video, title: name } : null,
    }
  },
  historyIds: (query: HistoryQuery, count: number | null): number[] =>
    matchingHistory(query, count).map((video) => video.id),
  exportHistoryLinks: (query: HistoryQuery, ids: number[] | null, count: number | null): string[] => {
    const picked = ids ? new Set(ids) : null
    const seen = new Set<string>()
    const urls: string[] = []
    for (const video of matchingHistory(query, count)) {
      if (picked && !picked.has(video.id)) continue
      if (video.url && !seen.has(video.url)) {
        seen.add(video.url)
        urls.push(video.url)
      }
    }
    return urls
  },
  historyGroups: (query: HistoryQuery, count: number | null): HistoryGroupCount[] =>
    query.group === "none" ? [] : historyGroupsOf(query, matchingHistory(query, count)),
  historyData: {
    database: 12_582_912,
    thumbnails: 30_146_560,
    thumbnailCount: 5000,
    logs: 4_194_304,
    logCount: 120,
    archive: 51_200,
  } satisfies HistoryData,
  /** What the matching stand-ins' latest downloads take, their missing files counted apart. */
  historySize: (query: HistoryQuery, count: number | null): HistorySize =>
    matchingHistory(query, count).reduce(
      (size, { lastDownload }) => {
        const recorded = lastDownload.fileSize ?? 0
        return lastDownload.fileExists
          ? {
              ...size,
              bytes: size.bytes + recorded,
              totalBytes: size.totalBytes + recorded,
              files: size.files + lastDownload.fileCount,
            }
          : {
              ...size,
              totalBytes: size.totalBytes + recorded,
              missing: size.missing + lastDownload.fileCount,
            }
      },
      { bytes: 0, totalBytes: 0, files: 0, missing: 0 },
    ),
  historyInsights: (query: HistoryQuery, count: number | null): HistoryInsights => {
    const videos = matchingHistory(query, count)
    const accumulate = (bucketKey: (video: HistoryVideo) => { key: string; label: string } | null): HistoryStorageEntry[] => {
      const buckets = new Map<string, HistoryStorageEntry>()
      for (const video of videos) {
        const bucket = bucketKey(video)
        if (!bucket) continue
        const existing = buckets.get(bucket.key) ?? {
          key: bucket.key,
          label: bucket.label,
          onDiskBytes: 0,
          totalBytes: 0,
          files: 0,
          missing: 0,
          items: 0,
        }
        const recorded = video.lastDownload.fileSize ?? 0
        existing.totalBytes += recorded
        existing.items += 1
        if (video.lastDownload.fileExists) {
          existing.onDiskBytes += recorded
          existing.files += video.lastDownload.fileCount
        } else {
          existing.missing += video.lastDownload.fileCount
        }
        buckets.set(bucket.key, existing)
      }
      return [...buckets.values()].sort(
        (left, right) =>
          right.onDiskBytes - left.onDiskBytes ||
          right.totalBytes - left.totalBytes ||
          left.label.localeCompare(right.label),
      )
    }
    return {
      bySite: accumulate((video) => ({ key: video.site, label: video.site })),
      byFolder: accumulate((video) => {
        const folder = standInFolderPath(video.lastDownload.filePath)
        const key = normalizeHistoryFolderKey(folder)
        return key ? { key, label: folder } : null
      }),
    }
  },
  historyFilters: {
    sites: [
      { site: "youtube", siteName: "youtube.com" },
      { site: "instagram", siteName: "instagram.com" },
      { site: "example.com", siteName: "example.com" },
      { site: "torrent", siteName: "Torrents" },
    ],
    presets: ["1080p MP4", "Audio MP3", "Best Audio", "Best Video"],
  } satisfies HistoryFilters,
  videoDownloads: pastDownloadStandIns,
  downloadFiles: downloadFileStandIns,
  ruleSuggestions: {
    sites: ["YouTube", "Instagram", "Torrent"],
    uploaders: ["jawed", "National Geographic"],
    titles: ["Ubuntu 26.04.1 Live Server"],
    trackers: ["torrent.ubuntu.com"],
  } satisfies RuleSuggestions,
  ruleExamples: {
    examples: [
      {
        title: "Me at the zoo",
        site: "YouTube",
        folder: "C:\\Users\\You\\Downloads\\Tsundoku\\YouTube\\jawed",
        fileName: "Me at the zoo [jNQXAC9IVRw].mp4",
      },
      {
        title: "A morning on the coast",
        site: "Instagram",
        folder: "C:\\Users\\You\\Downloads\\Tsundoku\\Instagram\\natgeo",
        fileName: "natgeo 2026-11-04 DfPQchkG1tg 1.jpg",
      },
      {
        title: "Ubuntu 26.04.1 Live Server",
        site: "Torrent",
        folder: "C:\\Users\\You\\Downloads\\Tsundoku\\Torrent",
        fileName: null,
      },
    ],
    matched: 3,
    lookedAt: 120,
    unchecked: 0,
    uncheckedFields: [],
    unknownPlaceholders: [],
  } satisfies RuleExamples,
  supportedSites: {
    sites: [
      { name: "abc.net.au", signedIn: null },
      { name: "Bilibili", signedIn: [] },
      { name: "danbooru", signedIn: null },
      { name: "Instagram", signedIn: [{ browser: "zen", profile: "Main" }] },
      { name: "SoundCloud", signedIn: null },
      { name: "Vimeo", signedIn: null },
      { name: "X", signedIn: [{ browser: "zen", profile: "Main" }, { browser: "vivaldi", profile: "Work" }] },
      { name: "YouTube", signedIn: [] },
    ],
    imagesSetUp: false,
  } satisfies SupportedSites,
  torrentOptions: {
    seeding: { until: "ratioOrTime", ratioHundredths: 100, minutes: 24 * 60 },
    uploadLimit: null,
    downloadLimit: null,
    downloadsAtOnce: 3,
    peersPerTorrent: null,
    port: 36245,
    portForwarding: true,
    dht: true,
    localDiscovery: true,
    requireEncryption: false,
    proxy: null,
    folder: { on: false, folder: null, recycle: false },
    handlers: { magnet: false, torrentFiles: false },
    unfinished: { on: true, folder: null },
    health: { slowBelow: 50 * 1024, slowForSeconds: 60 },
    afterSeedingArchives: "keep",
    defaultUnfinishedFolder: ["C:", "Users", "You", "Downloads", "Tsundoku", "Unfinished Torrents"].join("\\"),
    root: { kind: "notChosen" },
    downloadFolder: ["C:", "Users", "You", "Downloads", "Tsundoku"].join("\\"),
  } satisfies TorrentOptions,
  /** A page no tool reads, with a file of each kind. */
  pageFiles: {
    url: "https://www.example.com/sketchbook/downloads",
    title: "Spring Sketchbook, Downloads and Extras",
    site: "example.com",
    fromBrowser: false,
    items: [
      ["sketchbook-full.zip", "archives", "example.com"],
      ["brushes.7z", "archives", "cdn.example.com"],
      ["cover.jpg", "images", "example.com", 2400, 1600],
      ["page-01.png", "images", "example.com", 1800, 2400],
      ["page-02.png", "images", "example.com", 1800, 2400],
      ["timelapse.mp4", "videos", "example.com"],
      ["Making of the Sketchbook", "links", "YouTube"],
      ["Extras Part 1", "links", "MEGA"],
      ["Extras Part 2", "links", "MediaFire"],
    ].map(([name, group, site, width, height], index) => ({
      url: `https://www.example.com/${index}`,
      name: String(name),
      group: String(group),
      site: String(site),
      width: width === undefined ? null : Number(width),
      height: height === undefined ? null : Number(height),
    })),
  } satisfies PageFiles,
  /** Who opens magnet links and .torrent files: Windows asks, and qBittorrent. */
  torrentHandlers: {
    registered: false,
    ownedByThisCopy: false,
    defaultAppsUri: "ms-settings:defaultapps?registeredAppUser=Tsundoku",
    effectiveIds: [],
    entries: [
      {
        id: "magnet",
        kind: "urlScheme",
        target: "magnet",
        label: "Magnet Links",
        ownerKind: "windowsAsks",
        ownerLabel: "Windows",
        canDirectClaim: false,
      },
      {
        id: ".torrent",
        kind: "fileExtension",
        target: ".torrent",
        label: ".torrent Files",
        ownerKind: "other",
        ownerLabel: "qBittorrent",
        canDirectClaim: true,
      },
    ],
  } satisfies FileAssociationsStatus,
  /** The folder .torrent files are taken from: Downloads, off. */
  torrentFolder: { folder: ["C:", "Users", "You", "Downloads"].join("\\"), state: "off" } satisfies TorrentFolderStatus,
  torrentNetwork: {
    kind: "running",
    listening: { kind: "listening" },
    forwarding: { kind: "noAnswer" },
    connectedInV4: false,
    connectedInV6: false,
  } satisfies NetworkStatus,
  downloadOptions: {
    folder: null,
    atOnce: 2,
    siteAtOnce: 0,
    rateLimit: null,
    cookiesBrowser: "automatic",
    siteCookieSources: {},
    postFileName: "{account} {date} {post} {number}",
    pacing: {
      instagram: { atOnce: 1, pause: { min: 3, max: 5 } },
      x: { atOnce: 2, pause: { min: 2, max: 5 } },
      pixiv: { atOnce: 1, pause: { min: 0, max: 2 } },
      tumblr: { atOnce: 1, pause: { min: 0, max: 0 } },
      fanbox: { atOnce: 1, pause: { min: 1, max: 2 } },
    },
    hourlyFileLimit: null,
    unpack: { enabled: true, place: "smart", after: "recycleBin", passwords: [], inspectRemoteZip: false },
    savePastPasswords: false,
    doubleClick: {
      global: "inApp",
      images: null,
      videos: null,
      audio: null,
      documents: null,
      textAndCode: null,
      archives: null,
      executables: "system",
      confirmLaunchExecutables: false,
    },
    cleanUpEmptyFolders: false,
    preferredMirrorHosts: [],
    pixivBannedTags: [],
  } as DownloadSettings,
  mirrorHosts: [
    { domain: "drive.google.com", name: "Google Drive" },
    { domain: "mega.nz", name: "MEGA" },
    { domain: "mediafire.com", name: "MediaFire" },
    { domain: "1fichier.com", name: "1fichier" },
    { domain: "gofile.io", name: "Gofile" },
    { domain: "pixeldrain.com", name: "Pixeldrain" },
  ] satisfies MirrorHost[],
  addingOptions: {
    watchClipboard: true,
    downloadRightAway: false,
    clipboardShortcut: "ctrlAltD",
    notify: true,
    notifyFailures: true,
    notifyFinished: true,
    clickNLoad: false,
    pickInFullPage: true,
    customNotifications: true,
    desktopNotificationMode: "custom",
    notificationCorner: "br",
    notificationShowCountdown: true,
    notificationSound: false,
    notificationKeepHistory: true,
    prefetchProfiles: false,
  } as AddingSettings,
  clickNLoadStatus: { state: { kind: "off" }, port: 9666, senders: ["FileCrypt"] } satisfies ClickNLoadStatus,
  pixivAccount: { name: "Some One", account: "someone" } satisfies PixivAccount,
  fanboxSignIn: { signedInAt: Date.now() - 86_400_000 } satisfies FanboxSignIn,
  pixivWarningChecked: {
    warning: null,
    checkedAt: Date.now() - 12 * 60_000,
    problem: null,
    checking: false,
  } satisfies PixivWarningStatus,
  pixivWarned: {
    warning: { sentAt: Date.now() - 3 * 3_600_000 },
    checkedAt: Date.now() - 60_000,
    problem: null,
    checking: false,
  } satisfies PixivWarningStatus,
  backgroundOptions: { keepInTray: true, startWithWindows: false } satisfies BackgroundSettings,
  watchedOptions: {
    newItemsStart: "unticked",
    schedule: { kind: "off" },
    notifyNew: true,
    showNewOnceChecked: true,
    dormantAfterDays: 180,
    disabledSites: [],
  } as WatchedSettings,
  setWatchedSourceDisabled(id: number, disabled: boolean) {
    if (disabled) standInDisabledSources.add(id)
    else standInDisabledSources.delete(id)
    notifyStandInWatched()
  },
  wakeWatchedSource(id: number) {
    standInWokenSources.add(id)
    notifyStandInWatched()
  },
  setWatchedSourcePinned(id: number, pinned: boolean) {
    if (pinned) standInPinnedSources.add(id)
    else standInPinnedSources.delete(id)
    notifyStandInWatched()
  },
  removeWatchedSource(id: number) {
    standInRemovedSources.add(id)
    notifyStandInWatched()
  },
  addWatchedSource(source: NewWatchedSource): AddedWatchedSource {
    const cookieSource = normalizeCookieSource(source.cookieSource)
    if (findWatchedSource(watchedStandIns(), source.url, cookieSource)) {
      throw { kind: "alreadyWatched" }
    }
    const existingQueued = new Set(standIns.queueItems.map((item) => `${item.video.site}\0${item.video.videoId}`))
    const keyOfVideo = (video: VideoInfo) => `${video.site}\0${video.videoId}`
    const picked =
      source.first.kind === "picked"
        ? new Set(source.first.items.map((item) => `${item.site}\0${item.videoId}`))
        : new Set<string>()
    const seen = new Set<string>()
    const queuedVideos: VideoInfo[] = []
    for (const listed of source.items) {
      const uniqueKey = keyOfVideo(listed.video)
      if (seen.has(uniqueKey)) continue
      seen.add(uniqueKey)
      const isQueued = existingQueued.has(uniqueKey)
      const isLocked = listed.video.fanbox?.locked === true
      let shouldQueue = false
      switch (source.first.kind) {
        case "fromNow":
          shouldQueue = false
          break
        case "latest":
          shouldQueue = seen.size <= source.first.count && !isQueued && !isLocked
          break
        case "picked":
          shouldQueue = picked.has(uniqueKey) && !isQueued
          break
        case "all":
          shouldQueue = !isQueued && !isLocked
          break
      }
      if (shouldQueue) queuedVideos.push(listed.video)
    }
    const customName = source.customName?.trim() || null
    const folder = source.folder?.trim() || null
    const presetId = source.presetId?.trim() || null
    const now = Math.floor(Date.now() / 1000)
    const id = nextStandInWatchedId++
    const created: WatchedSource = {
      id,
      url: source.url,
      kind: source.kind,
      name: source.name,
      customName,
      siteName: source.siteName,
      thumbnailUrl: source.thumbnailUrl,
      picture: null,
      folder,
      presetId,
      newItemsStart: null,
      unpack: null,
      addedAt: now,
      lastCheckedAt: now,
      lastError: null,
      checking: false,
      downloadedCount: 0,
      latestPost: null,
      newItems: [],
      lockedItems: [],
      skippedItems: [],
      disabled: false,
      pinned: false,
      dormant: false,
      quietSince: Math.floor(Date.now() / 1000),
      cookieSource,
      resolvedCookies: source.resolvedCookies ?? standInAttribution(cookieSource),
      scheduleOverride: null,
      scheduleInfo: computeStandInScheduleInfo(standIns.watchedOptions.schedule, null, now, false, null, now),
    }
    standInAddedWatched.push(created)
    if (queuedVideos.length > 0) {
      const queueSource: QueueSource = {
        url: created.url,
        kind: created.kind,
        name: created.customName ?? created.name,
        siteName: created.siteName,
        thumbnailUrl: created.thumbnailUrl,
        cookieSource: created.cookieSource,
      }
      standInPackageActions.addManyToQueue(
        queuedVideos.map((video) => {
          const takesPreset = !video.post && !video.files
          const resolvedPresetId = takesPreset ? (presetId ?? standIns.presetsOverview.defaultId) : null
          return { video, presetId: resolvedPresetId, overwrite: false, folder: null }
        }),
        queueSource,
        null,
      )
    }
    notifyStandInWatched()
    return {
      id,
      queued: queuedVideos.map((video): ItemKey => ({ site: video.site, videoId: video.videoId })),
    }
  },
  saveWatchedOptions(options: WatchedSettings): void {
    standIns.watchedOptions = { ...options }
    notifyStandInWatched()
  },
  setWatchedScheduleOverride(id: number, scheduleOverride: SourceScheduleOverride | null): void {
    standInWatchedScheduleOverrides.set(id, scheduleOverride)
    const added = standInAddedWatched.find((source) => source.id === id)
    if (added) added.scheduleOverride = scheduleOverride
    notifyStandInWatched()
  },
  setWatchedSiteDisabled(siteName: string, disabled: boolean): WatchedSettings {
    const key = siteName.trim().toLowerCase()
    const next = new Set(standIns.watchedOptions.disabledSites)
    if (key) {
      if (disabled) next.add(key)
      else next.delete(key)
    }
    standIns.watchedOptions = { ...standIns.watchedOptions, disabledSites: [...next].sort() }
    notifyStandInWatched()
    return standIns.watchedOptions
  },
  debugLog: {
    mode: "advanced",
    firstDay: "2026-12-06",
    lastDay: "2026-12-12",
    hasLog: true,
    verbose: false,
  } as DebugLogStatus,
  saveDebugLogMode: (mode: DebugLogStatus["mode"]): DebugLogStatus => {
    standIns.debugLog = {
      ...standIns.debugLog,
      mode,
      firstDay: mode === "off" ? null : (standIns.debugLog.firstDay ?? "2026-12-06"),
      lastDay: mode === "off" ? null : (standIns.debugLog.lastDay ?? "2026-12-12"),
    }
    return standIns.debugLog
  },
  saveDebugLogVerbose: (verbose: boolean): DebugLogStatus => {
    standIns.debugLog = { ...standIns.debugLog, verbose }
    return standIns.debugLog
  },
  previewDebugLogExport: (options: DebugLogExportOptions): DebugLogExportPreview =>
    previewStandInDebugLogExport(options),
  buildDebugLogExport: (options: DebugLogExportOptions): string => buildStandInDebugLogExport(options),
  appearanceOptions: {
    theme: "auto",
    backdrops: { dark: { backdrop: "solid", strength: 80 }, light: { backdrop: "solid", strength: 80 } },
    accent: "indigo",
    customAccent: "#165e83",
    progressBarHeight: "normal",
    sidebarCollapsed: false,
    virtualizeAbove: 300,
    showSizeTotals: true,
  } as AppearanceSettings,
  defaultDownloadFolder: String.raw`C:\Users\You\Downloads\Tsundoku`,
  folderRules: [
    {
      id: "catch-all",
      name: "",
      enabled: true,
      manual: false,
      conditions: [],
      folder: "{site}",
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
    },
    {
      id: "rule-1",
      name: "Nat Geo",
      enabled: true,
      manual: false,
      conditions: [
        { field: "site", operator: "is", value: "Instagram", caseSensitive: false, join: "all" },
        { field: "uploader", operator: "is", value: "natgeo", caseSensitive: false, join: "all" },
      ],
      folder: String.raw`D:\Hydrus\Import\{site}\{account}`,
      fileName: "{account} {post} {number}",
      missingValues: "leaveOut",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
    },
    {
      id: "rule-2",
      name: "",
      enabled: false,
      manual: false,
      conditions: [
        { field: "kind", operator: "is", value: "audio", caseSensitive: false, join: "all" },
        { field: "title", operator: "contains", value: "podcast", caseSensitive: false, join: "all" },
      ],
      folder: "Podcasts",
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
    },
    {
      id: "rule-3",
      name: "",
      enabled: true,
      manual: false,
      conditions: [{ field: "title", operator: "contains", value: "zoo", caseSensitive: false, join: "all" }],
      folder: "",
      fileName: "",
      missingValues: "standIn",
      presetId: "best-audio",
      downloadRightAway: true,
      unpack: null,
    },
    {
      id: "rule-4",
      name: "MEGA Packs",
      enabled: true,
      manual: false,
      conditions: [{ field: "site", operator: "is", value: "MEGA", caseSensitive: false, join: "all" }],
      folder: "",
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: "inPlace",
    },
    {
      id: "rule-6",
      name: "Linux ISOs",
      enabled: true,
      manual: false,
      conditions: [{ field: "tracker", operator: "contains", value: "ubuntu", caseSensitive: false, join: "all" }],
      folder: String.raw`Torrents\Linux`,
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
      seed: true,
    },
    {
      id: "rule-7",
      name: "Small Browser Downloads",
      enabled: false,
      manual: false,
      conditions: [
        { field: "source", operator: "is", value: "browser", caseSensitive: false, join: "all" },
        { field: "size", operator: "under", value: "5 MB", caseSensitive: false, join: "all" },
      ],
      folder: "",
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
      takeBrowser: "adopt",
    },
    {
      id: "rule-5",
      name: "Voice Works",
      enabled: true,
      manual: true,
      conditions: [{ field: "title", operator: "matches", value: String.raw`(RJ\d+)`, caseSensitive: false, join: "all" }],
      folder: String.raw`D:\Voice\{1}`,
      fileName: "{1}",
      missingValues: "leaveOut",
      presetId: null,
      downloadRightAway: null,
      unpack: "archiveFolder",
    },
  ] as FolderRule[],
  skipRules: {
    skipClipboard: { enabled: true, conditions: [] },
    leaveBrowser: { enabled: true, conditions: [] },
  } as SkipRules,
  saveFolderRules(rules: FolderRule[]): FolderRule[] {
    let nextId =
      rules
        .map((rule) => /^rule-(\d+)$/.exec(rule.id)?.[1])
        .filter(Boolean)
        .reduce((max, digits) => Math.max(max, Number(digits)), 10) + 1
    const saved = rules.map((rule, index): FolderRule => {
      const number = index + 1
      const overrides = (rule.folderOverrides ?? []).map((branch) => ({
        ...branch,
        folder: branch.folder.trim(),
      }))
      if (rule.id === "catch-all" && !rule.folder.trim()) throw { kind: "emptyFolder", rule: number }
      for (const branch of overrides) {
        if (!branch.folder) throw { kind: "emptyOverrideFolder", rule: number }
        if (branch.conditions.length === 0) throw { kind: "emptyValue", rule: number }
      }
      for (const condition of [...rule.conditions, ...overrides.flatMap((b) => b.conditions)]) {
        if (!condition.value.trim()) throw { kind: "emptyValue", rule: number }
      }
      if (
        rule.presetId &&
        [...rule.conditions, ...overrides.flatMap((b) => b.conditions)].some(
          (c) => c.field === "kind" || c.field === "preset" || c.field === "size",
        )
      ) {
        throw { kind: "circularPreset", rule: number }
      }
      return {
        ...rule,
        id: rule.id || `rule-${nextId++}`,
        name: rule.name.trim(),
        folder: rule.folder.trim(),
        fileName: rule.fileName.trim(),
        folderOverrides: overrides.length > 0 ? overrides : undefined,
      }
    })
    standIns.folderRules = saved
    return saved
  },
  getSkipRules(): SkipRules {
    return standIns.skipRules
  },
  saveSkipRules(next: SkipRules): SkipRules {
    const validateRule = (rule: SkipRule): SkipRule => {
      for (const condition of rule.conditions) {
        const trimmed = condition.value.trim()
        if (!trimmed) throw { kind: "emptyValue", rule: 0 }
        if (condition.operator === "matches" || condition.operator === "doesNotMatch") {
          for (const part of trimmed.split("\n")) {
            try {
              new RegExp(part, condition.caseSensitive ? "" : "i")
            } catch (error) {
              throw { kind: "invalidPattern", rule: 0, detail: String(error) }
            }
          }
        }
        if (condition.field === "size" && parseStandInSize(trimmed) === null) {
          throw { kind: "invalidSize", rule: 0 }
        }
      }
      return {
        ...rule,
        conditions: rule.conditions.map((condition) => ({ ...condition, value: condition.value.trim() })),
      }
    }
    const saved: SkipRules = {
      skipClipboard: validateRule(next.skipClipboard),
      leaveBrowser: validateRule(next.leaveBrowser),
    }
    standIns.skipRules = saved
    return saved
  },
  ruleSkipClipboard(link: string): boolean {
    const rule = standIns.skipRules.skipClipboard
    if (!rule.enabled || rule.conditions.length === 0) return false
    let host = ""
    try {
      host = new URL(link).hostname.replace(/^www\./i, "")
    } catch {
      // Malformed URL falls back to previewStandIn's default site below.
    }
    const syntheticVideo: VideoInfo = {
      ...previewStandIn.video,
      site: host || previewStandIn.video.site,
      siteName: host || previewStandIn.video.siteName,
      url: link,
      title: "",
      uploader: null,
      post: null,
      files: null,
      trackers: link.startsWith("magnet:") ? [link] : [],
      direct: undefined,
    }
    return matchesStandInConditions(rule.conditions, syntheticVideo, [link])
  },
  /** The matching or picked rule's folder (including conditional Save In overrides), or the catch-all's folder. */
  destination(video: VideoInfo, ruleId: string | null = null): Destination {
    const expand = (template: string) =>
      template
        .replace("{site}", video.siteName)
        .replace("{account}", "natgeo")
        .replace("{uploader}", video.uploader ?? "Unknown")
        .replace("{1}", /RJ\d+/i.exec(video.title)?.[0] ?? "Unknown")
    const matchesAll = (conditions: FolderRule["conditions"]) => matchesStandInConditions(conditions, video)
    const resolveForRule = (rule: FolderRule) => {
      const baseRaw = expand(rule.folder.trim())
      const base = baseRaw
        ? /^([a-z]:[\\/]|[\\/]{2})/i.test(baseRaw)
          ? baseRaw
          : `${standIns.defaultDownloadFolder}\\${baseRaw}`
        : standIns.defaultDownloadFolder
      const overrides = rule.folderOverrides ?? []
      for (let i = overrides.length - 1; i >= 0; i--) {
        const branch = overrides[i]
        if (branch.folder.trim() && branch.conditions.length > 0 && matchesAll(branch.conditions)) {
          const branchRaw = expand(branch.folder.trim())
          const folder = /^([a-z]:[\\/]|[\\/]{2})/i.test(branchRaw) ? branchRaw : `${base}\\${branchRaw}`
          return { folder, folderOverride: i + 1 }
        }
      }
      if (!rule.folder.trim()) return null
      return { folder: base, folderOverride: undefined }
    }
    const picked = standIns.folderRules.findIndex((rule) => rule.id === ruleId)
    if (picked >= 0) {
      const rule = standIns.folderRules[picked]
      const resolved = resolveForRule(rule)
      if (resolved) {
        const pickedMismatch =
          rule.manual && !/RJ\d+/i.test(video.title) ? { rule: picked + 1, nothingCaptured: true } : undefined
        return {
          folder: resolved.folder,
          source: { kind: "rule", number: picked + 1 },
          folderOverride: resolved.folderOverride,
          pickedMismatch,
        }
      }
    }
    for (let i = standIns.folderRules.length - 1; i >= 1; i--) {
      const rule = standIns.folderRules[i]
      if (!rule.enabled || rule.manual || !matchesAll(rule.conditions)) continue
      const resolved = resolveForRule(rule)
      if (resolved) {
        return { folder: resolved.folder, source: { kind: "rule", number: i + 1 }, folderOverride: resolved.folderOverride }
      }
    }
    const catchAll = standIns.folderRules[0]
    if (catchAll?.enabled) {
      const resolved = resolveForRule(catchAll)
      if (resolved) {
        return { folder: resolved.folder, source: { kind: "rule", number: 1 }, folderOverride: resolved.folderOverride }
      }
    }
    return {
      folder: ["C:", "Users", "You", "Downloads", "Tsundoku", video.siteName].join("\\"),
      source: { kind: "downloadFolder" },
    }
  },
  /** Rule 3's preset for a title with "zoo" in it, as the stand-in rules have it. */
  watchedSources: watchedStandIns,
  /** Resolves a Save In folder preview for a stand-in watched source or listing item. */
  watchedFolderPreview(request: WatchedFolderPreviewRequest): WatchedFolderPreview | null {
    let video: VideoInfo
    let sampleIndex = 0
    let sampleCount: number
    if (request.sourceId !== null) {
      const source = watchedStandIns().find((watched) => watched.id === request.sourceId)
      if (!source) return null
      const videos = orderedSampleVideos([...source.newItems, ...source.skippedItems, ...source.lockedItems])
      if (videos.length === 0) return null
      sampleCount = videos.length
      sampleIndex = request.sampleIndex % sampleCount
      video = videos[sampleIndex]
    } else if (request.sampleVideo) {
      video = request.sampleVideo
      sampleCount = 1
    } else {
      return null
    }
    const template = request.folder?.trim() || ""
    const presetName =
      presetStandIns.find((preset) => preset.id === request.presetId)?.name ??
      presetStandIns[0]?.name ??
      "Best Video"
    const destination: Destination = template
      ? { folder: resolveStandInFolderTemplate(template, video, presetName), source: { kind: "chosen" } }
      : standIns.destination(video)
    return {
      destination,
      sampleTitle: video.title,
      sampleUploader: video.uploader,
      sampleAccount: video.account ?? null,
      sampleCount,
      sampleIndex,
    }
  },
  /** A watched source's pictures, as the core lists them: its listing's, then its items', a post's files one by one. */
  watchedPictureChoices(id: number): string[] {
    const source = watchedStandIns().find((watched) => watched.id === id)
    if (!source) return []
    const items = [...source.newItems, ...source.lockedItems, ...source.skippedItems].flatMap(({ video }) => {
      const files = (video.postFiles ?? []).flatMap((file) => (file.thumbnailUrl ? [file.thumbnailUrl] : []))
      return files.length > 0 ? files : video.thumbnailUrl ? [video.thumbnailUrl] : []
    })
    return [...new Set([source.thumbnailUrl, ...items].filter((url): url is string => url !== null))]
  },
  ruleRightAway(video: VideoInfo): RightAwayRule | null {
    // As the stand-in rules have it: rule 3 downloads videos with "zoo" in their title right away.
    return video.title.toLowerCase().includes("zoo") ? { downloadRightAway: true, rule: 4 } : null
  },
  ruleTakeBrowser(video: VideoInfo): TakeBrowserRule | null {
    const leave = standIns.skipRules.leaveBrowser
    if (
      video.site !== "torrent" &&
      leave.enabled &&
      leave.conditions.length > 0 &&
      matchesStandInConditions(leave.conditions, video)
    ) {
      return { takeBrowser: "leave", rule: 0, name: "Leave to Browser" }
    }
    if (video.direct?.fromBrowser && (video.files?.bytes ?? 0) < 5 * (1 << 20)) {
      return { takeBrowser: "adopt", rule: 7, name: "Small Browser Downloads" }
    }
    return null
  },
  ruleCookiesFrom(video: VideoInfo, ruleId: string | null = null): CookiesFromRule | null {
    const list = standIns.folderRules
    const pickedIndex = ruleId ? list.findIndex((rule) => rule.id === ruleId && rule.cookiesFrom) : -1
    if (pickedIndex >= 0 && list[pickedIndex]?.cookiesFrom) {
      return { cookiesFrom: list[pickedIndex].cookiesFrom, rule: pickedIndex + 1 }
    }
    for (let index = list.length - 1; index >= 0; index -= 1) {
      const rule = list[index]
      if (!rule.enabled || rule.manual || !rule.cookiesFrom) continue
      if (matchesStandInConditions(rule.conditions, video)) {
        return { cookiesFrom: rule.cookiesFrom, rule: index + 1 }
      }
    }
    return null
  },
  ruleUnpacking(video: VideoInfo, ruleId: string | null = null): UnpackingRule | null {
    const picked = standIns.folderRules.findIndex((rule) => rule.id === ruleId && rule.unpack !== null)
    const unpacking = standIns.folderRules[picked]?.unpack
    if (unpacking) return { unpacking, rule: picked + 1 }
    // As the stand-in rules have it: rule 5 unpacks MEGA's archives in place.
    return video.site === "mega" ? { unpacking: "inPlace", rule: 5 } : null
  },
  ruleInspectRemoteZip(video: VideoInfo, ruleId: string | null = null): InspectRemoteZipRule | null {
    const picked = standIns.folderRules.findIndex(
      (rule) => rule.id === ruleId && rule.inspectRemoteZip !== undefined,
    )
    if (picked >= 0) {
      return { inspect: Boolean(standIns.folderRules[picked].inspectRemoteZip), rule: picked + 1 }
    }
    for (let index = standIns.folderRules.length - 1; index >= 0; index -= 1) {
      const rule = standIns.folderRules[index]
      if (!rule.enabled || rule.manual || rule.inspectRemoteZip === undefined) continue
      const matches = rule.conditions.every(
        (cond) =>
          cond.field === "link" &&
          video.url.toLowerCase().includes(cond.value.toLowerCase()),
      )
      if (matches) return { inspect: rule.inspectRemoteZip, rule: index + 1 }
    }
    return null
  },
  inspectRemoteZip(video: VideoInfo): Promise<RemoteZipInspectOutcome> {
    return new Promise((resolve) =>
      setTimeout(() => {
        const lower = video.url.toLowerCase()
        if (lower.includes(".part1.rar") || /\.r\d\d$/.test(lower)) {
          resolve({ kind: "fallback", reason: "multiPart" })
          return
        }
        if (lower.includes("encrypted.")) {
          resolve({ kind: "fallback", reason: "encrypted" })
          return
        }
        const solid = lower.includes("solid")
        const entries = [
          { path: "GameAssets/docs/README.md", size: 4_820, picked: true },
          { path: "GameAssets/textures/hero_albedo.png", size: 18_400_000, picked: true },
          { path: "GameAssets/textures/env_skybox.hdr", size: 42_600_000, picked: true },
          { path: "GameAssets/audio/theme.flac", size: 28_900_000, picked: true },
          { path: "GameAssets/bin/preview.exe", size: 6_120_000, picked: true },
        ]
        const inspected: VideoInfo = {
          ...video,
          files: { count: entries.length, bytes: entries.reduce((sum, entry) => sum + entry.size, 0) },
          sharedFiles: entries,
          direct: {
            fromBrowser: video.direct?.fromBrowser ?? false,
            sizeUnknown: false,
            archiveSize: video.direct?.archiveSize ?? video.files?.bytes ?? 68_400_000,
            remoteZipInspectable: true,
            remoteZipInspected: true,
            remoteArchiveSelectable: !solid,
          },
        }
        resolve({ kind: "inspected", video: inspected })
      }, 250),
    )
  },
  async inspectPendingRemoteZip(id: number): Promise<RemoteZipInspectOutcome> {
    const entry = standIns.pendingLinks.find((link) => link.id === id)
    if (!entry?.preview?.video) return { kind: "fallback", reason: "invalidArchive" }
    const outcome = await standIns.inspectRemoteZip(entry.preview.video)
    if (outcome.kind === "inspected") {
      standIns.pendingLinks = standIns.pendingLinks.map((item) =>
        item.id === id && item.preview ? { ...item, preview: { ...item.preview, video: outcome.video } } : item,
      )
      notifyStandInPending()
    } else if (outcome.reason !== "network") {
      standIns.pendingLinks = standIns.pendingLinks.map((item) =>
        item.id === id && item.preview?.video.direct
          ? {
              ...item,
              preview: {
                ...item.preview,
                video: {
                  ...item.preview.video,
                  direct: { ...item.preview.video.direct, remoteZipInspectable: false },
                },
              },
            }
          : item,
      )
      notifyStandInPending()
    }
    return outcome
  },
  setPendingSharedFiles(id: number, picked: number[]): void {
    const pickedSet = new Set(picked)
    standIns.pendingLinks = standIns.pendingLinks.map((item) => {
      if (item.id !== id || !item.preview?.video.sharedFiles?.length) return item
      return {
        ...item,
        preview: {
          ...item.preview,
          video: {
            ...item.preview.video,
            sharedFiles: item.preview.video.sharedFiles.map((file, index) => ({
              ...file,
              picked: pickedSet.has(index),
            })),
          },
        },
      }
    })
    notifyStandInPending()
  },
  explainRuleMatch(target: ExplainTarget): RuleExplanation {
    const catchAllTrace: RuleExplanation["matchedRules"][number] = {
      kind: "catchAll",
      ruleNumber: 1,
      ruleId: "catch-all",
      name: null,
      manual: false,
      matched: true,
      decidedAspects: [],
      conditions: [],
      folderOverrides: [],
    }
    switch (target.kind) {
      case "browserSeen": {
        const seen = standIns.browserSeen().find((entry) => entry.id === target.id)
        const name = seen?.name ?? "Hotbars 0.9.5-fix2 (Vortex).zip"
        const site = seen?.site ?? "mediafire.com"
        const isLeft = seen?.verdict.kind === "left"
        const fileUrl = `https://download1350.mediafire.com/xcy0xs8wpuoha9r/${encodeURIComponent(name)}`
        const extraLink = "https://misskon.com/redirect/hotbars-vortex"
        const pageUrl = "https://example.org/gallery/hotbars-095"
        const matchedRules: RuleExplanation["matchedRules"] = [
          { ...catchAllTrace, decidedAspects: ["fileName"] },
          {
            kind: "automatic",
            ruleNumber: 7,
            ruleId: "rule-7",
            name: "Small Browser Downloads",
            manual: false,
            matched: true,
            decidedAspects: ["folder", "takeBrowser"],
            conditions: [
              {
                field: "link",
                operator: "contains",
                value: "misskon.com",
                caseSensitive: false,
                join: "all",
                matched: true,
                matchedValue: extraLink,
                matchedVia: "extraLink",
                missingData: false,
              },
              {
                field: "page",
                operator: "contains",
                value: "gallery",
                caseSensitive: false,
                join: "any",
                matched: true,
                matchedValue: pageUrl,
                matchedVia: "page",
                missingData: false,
              },
            ],
            folderOverrides: [
              {
                number: 1,
                folder: "Mods",
                matched: true,
                won: true,
                conditions: [
                  {
                    field: "title",
                    operator: "contains",
                    value: name.split(".")[0] || "Hotbars",
                    caseSensitive: false,
                    join: "all",
                    matched: true,
                    matchedValue: name,
                    matchedVia: "primary",
                    missingData: false,
                  },
                ],
              },
              {
                number: 2,
                folder: "Patches",
                matched: false,
                won: false,
                conditions: [
                  {
                    field: "title",
                    operator: "contains",
                    value: "hotfix-only",
                    caseSensitive: false,
                    join: "all",
                    matched: false,
                    matchedValue: null,
                    matchedVia: null,
                    missingData: false,
                  },
                ],
              },
            ],
          },
        ]
        if (isLeft) {
          matchedRules.push({
            kind: "leaveBrowser",
            ruleNumber: null,
            ruleId: null,
            name: "Leave to Browser",
            manual: false,
            matched: true,
            decidedAspects: ["takeBrowser"],
            conditions: [
              {
                field: "size",
                operator: "under",
                value: "50 MB",
                caseSensitive: false,
                join: "all",
                matched: true,
                matchedValue: String(seen?.size ?? 48_200_000),
                matchedVia: "size",
                missingData: false,
              },
            ],
            folderOverrides: [],
          })
        }
        return {
          title: name,
          subtitle: site,
          link: extraLink,
          outcomes: [
            {
              aspect: "folder",
              value: String.raw`D:\Downloads\Browser\Mods`,
              source: { kind: "rule", number: 7, name: "Small Browser Downloads", picked: false, folder_override: 1 },
            },
            { aspect: "fileName", value: name, source: { kind: "ownName" } },
            {
              aspect: "takeBrowser",
              value: isLeft ? "Leave in browser" : "Adopt browser download",
              source: isLeft
                ? { kind: "leaveBrowser" }
                : { kind: "rule", number: 7, name: "Small Browser Downloads", picked: false, folder_override: null },
            },
            { aspect: "unpack", value: "Off", source: { kind: "setting" } },
          ],
          matchedRules,
          values: [
            { field: "site", values: [site] },
            { field: "title", values: [name] },
            { field: "link", values: [fileUrl] },
            { field: "page", values: [pageUrl] },
            { field: "source", values: ["browser"] },
          ],
          extraLinks: [extraLink],
          size: seen?.size ?? 48_200_000,
          missingFields: [],
        }
      }
      case "history": {
        const videoUrl = `https://www.instagram.com/p/stand-in-${target.videoId}/`
        return {
          title: `History Item #${target.videoId}`,
          subtitle: "Instagram",
          link: videoUrl,
          outcomes: [
            {
              aspect: "folder",
              value: String.raw`D:\Hydrus\Import\Instagram\natgeo`,
              source: { kind: "rule", number: 2, name: "Nat Geo", picked: false, folder_override: null },
            },
            {
              aspect: "fileName",
              value: "natgeo post 1",
              source: { kind: "rule", number: 2, name: "Nat Geo", picked: false, folder_override: null },
            },
            { aspect: "preset", value: "Not applicable", source: { kind: "notApplicable" } },
            { aspect: "unpack", value: "Off", source: { kind: "setting" } },
          ],
          matchedRules: [
            catchAllTrace,
            {
              kind: "automatic",
              ruleNumber: 2,
              ruleId: "rule-1",
              name: "Nat Geo",
              manual: false,
              matched: true,
              decidedAspects: ["folder", "fileName"],
              conditions: [
                {
                  field: "site",
                  operator: "is",
                  value: "Instagram",
                  caseSensitive: false,
                  join: "all",
                  matched: true,
                  matchedValue: "Instagram",
                  matchedVia: "primary",
                  missingData: false,
                },
                {
                  field: "tags",
                  operator: "doesNotMatch",
                  value: "^spoiler",
                  caseSensitive: false,
                  join: "all",
                  matched: true,
                  matchedValue: null,
                  matchedVia: null,
                  missingData: true,
                },
              ],
              folderOverrides: [],
            },
          ],
          values: [
            { field: "site", values: ["instagram", "Instagram"] },
            { field: "uploader", values: ["natgeo"] },
            { field: "link", values: [videoUrl] },
            { field: "kind", values: ["images"] },
            { field: "source", values: ["post"] },
          ],
          extraLinks: [],
          size: null,
          missingFields: ["page", "tags"],
        }
      }
      case "pending": {
        const pending = standIns.pendingLinks.find((entry) => entry.id === target.id)
        const title = pending?.preview?.video.title ?? pending?.link ?? `Pending Link #${target.id}`
        const url = pending?.link ?? "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        const site = pending?.preview?.video.siteName ?? "YouTube"
        return {
          title,
          subtitle: site,
          link: url,
          outcomes: [
            {
              aspect: "folder",
              value: `D:\\Downloads\\${site}`,
              source: { kind: "rule", number: 1, name: null, picked: false, folder_override: null },
            },
            {
              aspect: "preset",
              value: "Best Audio",
              source: { kind: "rule", number: 4, name: null, picked: false, folder_override: null },
            },
            {
              aspect: "rightAway",
              value: "Download right away",
              source: { kind: "rule", number: 4, name: null, picked: false, folder_override: null },
            },
          ],
          matchedRules: [
            { ...catchAllTrace, decidedAspects: ["folder"] },
            {
              kind: "automatic",
              ruleNumber: 4,
              ruleId: "rule-3",
              name: null,
              manual: false,
              matched: true,
              decidedAspects: ["preset", "rightAway"],
              conditions: [
                {
                  field: "title",
                  operator: "contains",
                  value: "zoo",
                  caseSensitive: false,
                  join: "all",
                  matched: true,
                  matchedValue: title,
                  matchedVia: "primary",
                  missingData: false,
                },
              ],
              folderOverrides: [],
            },
          ],
          values: [
            { field: "site", values: [site] },
            { field: "title", values: [title] },
            { field: "link", values: [url] },
            { field: "source", values: ["media"] },
          ],
          extraLinks: [],
          size: 52_428_800,
          missingFields: [],
        }
      }
      case "queue": {
        const item = standIns.queueItems.find((entry) => entry.id === target.id)
        const title = item?.video.title ?? `Download #${target.id}`
        const url = item?.video.url ?? "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        const site = item?.video.siteName ?? "YouTube"
        return {
          title,
          subtitle: site,
          link: url,
          outcomes: [
            {
              aspect: "folder",
              value: item?.folder ?? `D:\\Downloads\\${site}`,
              source: item?.folderChosen
                ? { kind: "chosen" }
                : { kind: "rule", number: 1, name: null, picked: false, folder_override: null },
            },
            {
              aspect: "preset",
              value: item?.preset?.name ?? "Best Audio",
              source: { kind: "rule", number: 4, name: null, picked: false, folder_override: null },
            },
            { aspect: "fileName", value: `${title}.mkv`, source: { kind: "preset", name: item?.preset?.name ?? "Best Audio" } },
          ],
          matchedRules: [
            { ...catchAllTrace, decidedAspects: item?.folderChosen ? [] : ["folder"] },
            {
              kind: "automatic",
              ruleNumber: 4,
              ruleId: "rule-3",
              name: null,
              manual: false,
              matched: true,
              decidedAspects: ["preset"],
              conditions: [
                {
                  field: "title",
                  operator: "contains",
                  value: "zoo",
                  caseSensitive: false,
                  join: "all",
                  matched: true,
                  matchedValue: title,
                  matchedVia: "primary",
                  missingData: false,
                },
              ],
              folderOverrides: [],
            },
          ],
          values: [
            { field: "site", values: [site] },
            { field: "title", values: [title] },
            { field: "link", values: [url] },
            { field: "kind", values: ["videos"] },
            { field: "source", values: ["media"] },
          ],
          extraLinks: [],
          size: item?.progress?.totalBytes ?? 223_779_000,
          missingFields: [],
        }
      }
      case "torrent": {
        const torrent = standIns.torrents.find((entry) => entry.id === target.id)
        const title = torrent?.customName ?? torrent?.name ?? `Torrent #${target.id}`
        const trackerUrl = torrent?.trackers[0]?.url ?? "https://torrent.ubuntu.com/announce"
        const link = torrent?.link ?? torrent?.magnetLink ?? "magnet:?xt=urn:btih:0123456789abcdef"
        return {
          title,
          subtitle: "Torrents",
          link,
          outcomes: [
            {
              aspect: "torrentFolder",
              value: String.raw`Torrents\Linux`,
              source: { kind: "rule", number: 6, name: "Linux ISOs", picked: false, folder_override: null },
            },
            {
              aspect: "seed",
              value: "Keep seeding",
              source: { kind: "rule", number: 6, name: "Linux ISOs", picked: false, folder_override: null },
            },
            { aspect: "unpack", value: "Off", source: { kind: "setting" } },
          ],
          matchedRules: [
            catchAllTrace,
            {
              kind: "automatic",
              ruleNumber: 6,
              ruleId: "rule-6",
              name: "Linux ISOs",
              manual: false,
              matched: true,
              decidedAspects: ["torrentFolder", "seed"],
              conditions: [
                {
                  field: "tracker",
                  operator: "contains",
                  value: "ubuntu",
                  caseSensitive: false,
                  join: "all",
                  matched: true,
                  matchedValue: trackerUrl,
                  matchedVia: "primary",
                  missingData: false,
                },
              ],
              folderOverrides: [],
            },
          ],
          values: [
            { field: "site", values: ["torrent", "Torrents"] },
            { field: "title", values: [title] },
            { field: "tracker", values: [trackerUrl] },
            { field: "source", values: ["torrent"] },
          ],
          extraLinks: [],
          size: torrent?.progress?.wanted ?? 4_700_000_000,
          missingFields: [],
        }
      }
    }
  },
  ruleTrial(video: VideoInfo, presetId: string | null): RuleTrial {
    const values: RuleTrial["values"] = [
      { field: "site", values: [video.site, video.siteName] },
      { field: "uploader", values: video.uploader ? [video.uploader] : [] },
      { field: "title", values: [video.title] },
      { field: "link", values: [video.url] },
      { field: "kind", values: [video.post ? "images" : "videos"] },
      { field: "source", values: [video.post ? "post" : video.files ? "fileHost" : "media"] },
      { field: "preset", values: presetId ? [presetId] : [] },
      { field: "tags", values: (video.tags ?? []).map((tag) => tag.name) },
    ]
    return {
      values: values.filter((field) => field.values.length > 0),
      size: video.post ? null : 52_428_800,
      site: video.siteName,
      matching: video.site === "youtube" ? [2, 4] : [],
      name: video.files
        ? null
        : {
            fileName: `${video.title} [${video.videoId}].mkv`,
            from: video.post ? { kind: "postsSetting" } : { kind: "preset" },
          },
    }
  },
  rulePreset(video: VideoInfo, ruleId: string | null = null): RulePreset | null {
    if (video.post || video.files) return null
    const picked = standIns.folderRules.findIndex((rule) => rule.id === ruleId && rule.presetId !== null)
    const presetId = standIns.folderRules[picked]?.presetId
    if (presetId) return { presetId, rule: picked + 1 }
    if (!video.title.toLowerCase().includes("zoo")) return null
    return { presetId: "best-audio", rule: 4 }
  },
  queueItems: [
    queueStandIn(1, "running", "Me at the zoo", {
      progress: {
        stage: "downloadingVideo",
        fraction: 0.42,
        downloadedBytes: 94_000_000,
        totalBytes: 223_779_000,
        speed: 5_400_000,
        eta: 24,
      },
    }),
    queueStandIn(2, "running", "A Merging Example", {
      progress: { stage: "merging", fraction: null, downloadedBytes: null, totalBytes: null, speed: null, eta: null },
    }),
    queueStandIn(3, "waiting", "Next in Line", {
      hold: { kind: "slowDown", site: "YouTube", until: Date.now() + 12 * 60_000 },
    }),
    queueStandIn(7, "waiting", "Lost Its Connection", {
      hold: { kind: "retry", attempt: 2, attempts: 3, until: Date.now() + 90_000 },
    }),
    queueStandIn(8, "waiting", "Too Big for the Drive", {
      hold: {
        kind: "notEnoughRoom",
        drive: "D:",
        free: 3_328_599_654,
        needed: 15_032_385_536,
        others: 0,
        until: Date.now() + 30_000,
      },
    }),
    queueStandIn(9, "waiting", "Behind a Check", {
      hold: { kind: "browserCheck", site: "MediaFire", files: 1 },
    }),
    queueStandIn(10, "running", "An Album Being Unpacked", {
      progress: {
        stage: "unpacking",
        fraction: 0.63,
        downloadedBytes: 1_352_663_040,
        totalBytes: 2_147_483_648,
        speed: null,
        eta: null,
      },
    }),
    queueStandIn(12, "waiting", "Behind a Password", {
      hold: { kind: "needsPassword", wrong: false, tried: 2 },
    }),
    queueStandIn(13, "waiting", "Wallpapers 2026", {
      video: withSharedFilesPicked(sharedFolderStandIn.video, [0, 3, 4, 5, 9, 22]),
      preset: null,
    }),
    queueStandIn(4, "stopped", "Paused Halfway", {
      progress: {
        stage: "downloadingVideo",
        fraction: 0.48,
        downloadedBytes: 50_331_648,
        totalBytes: 104_857_600,
        speed: null,
        eta: null,
      },
    }),
    queueStandIn(14, "stopped", "Paused Before Starting"),
    queueStandIn(5, "failed", "A Video That Failed", {
      error: { kind: "ytDlp", error: { kind: "unavailable", detail: "[youtube] video5: This video is unavailable" } },
    }),
    queueStandIn(11, "failed", "An Archive With a Password", {
      error: { kind: "unpack", archive: "Album.part1.rar", problem: { kind: "wrongPassword", tried: 2 } },
    }),
    queueStandIn(15, "failed", "MirrorPack_v4.zip", {
      preset: null,
      video: {
        site: "mega",
        siteName: "mega.nz",
        videoId: "mirrorpack4",
        url: "https://mega.nz/file/mirrorpack4#Key",
        title: "MirrorPack_v4.zip",
        uploader: null,
        durationSeconds: null,
        uploadDate: null,
        thumbnailUrl: null,
        bestHeight: null,
        post: null,
        files: { count: 1, bytes: 128_000_000 },
      },
      error: { kind: "ytDlp", error: { kind: "unavailable", detail: "[mega] mirrorpack4: File removed" } },
      mirrors: [
        { url: "https://mega.nz/file/mirrorpack4#Key", hostName: "mega.nz", status: "failed", kind: "mirror" },
        { url: "https://www.mediafire.com/file/mp4/MirrorPack_v4.zip/file", hostName: "mediafire.com", status: "untried", kind: "mirror" },
        { url: "https://1fichier.com/?mp4acc", hostName: "1fichier.com", status: "needsAccount", kind: "mirror" },
        { url: "https://gofile.io/d/mp4dead", hostName: "gofile.io", status: "dead", kind: "mirror" },
      ],
    }),
    queueStandIn(16, "failed", "DirectArchive_2026.zip", {
      preset: null,
      video: {
        site: "cdn.example.org",
        siteName: "cdn.example.org",
        videoId: "directarchive2026",
        url: "https://cdn.example.org/DirectArchive_2026.zip",
        title: "DirectArchive_2026.zip",
        uploader: null,
        durationSeconds: null,
        uploadDate: null,
        thumbnailUrl: null,
        bestHeight: null,
        post: null,
        files: { count: 1, bytes: 128_000_000 },
        postFiles: [],
        sharedFiles: [],
        tags: [],
        links: [],
        trackers: [],
        direct: {
          fromBrowser: true,
          page: "https://files.example.org/releases",
          sizeUnknown: false,
          remoteZipInspectable: false,
          remoteZipInspected: false,
        },
      },
      error: {
        kind: "directLinkExpired",
        site: "cdn.example.org",
        page: "https://files.example.org/releases",
      },
    }),
    queueStandIn(17, "stopped", "LinuxISO_2026.iso", {
      preset: null,
      video: {
        site: "mirrors.example.org",
        siteName: "mirrors.example.org",
        videoId: "linuxiso2026",
        url: "https://mirrors.example.org/LinuxISO_2026.iso",
        title: "LinuxISO_2026.iso",
        uploader: null,
        durationSeconds: null,
        uploadDate: null,
        thumbnailUrl: null,
        bestHeight: null,
        post: null,
        files: { count: 1, bytes: 640_000_000 },
        postFiles: [],
        sharedFiles: [],
        tags: [],
        links: [],
        trackers: [],
        direct: { fromBrowser: true, sizeUnknown: false, remoteZipInspectable: false, remoteZipInspected: false },
      },
      progress: {
        stage: "downloading",
        fraction: 0.42,
        downloadedBytes: 268_800_000,
        totalBytes: 640_000_000,
        speed: null,
        eta: null,
      },
    }),
    queueStandIn(6, "done", "Finished Already", {
      result: {
        filePath: String.raw`C:\Users\You\Videos\Finished Already [video6].mkv`,
        fileSize: 52_428_800,
        downloadId: 1,
      },
    }),
    // Picked together from a channel, and from an account, among the others: each shows under its source's heading.
    queueStandIn(20, "done", "Video number 1", { source: channelSourceStandIn, result: finishedStandIn(20) }),
    queueStandIn(21, "running", "Video number 2", {
      source: channelSourceStandIn,
      progress: {
        stage: "downloadingVideo",
        fraction: 0.6,
        downloadedBytes: 60_000_000,
        totalBytes: 100_000_000,
        speed: 3_100_000,
        eta: 13,
      },
    }),
    queueStandIn(22, "waiting", "Video number 4", { source: channelSourceStandIn }),
    queueStandIn(23, "waiting", "Video number 5", { source: channelSourceStandIn }),
    queueStandIn(24, "done", "Post number 1", {
      ...postQueueStandIn(24, "Post number 1"),
      source: accountSourceStandIn,
      result: finishedStandIn(24),
    }),
    queueStandIn(25, "failed", "Post number 2", {
      ...postQueueStandIn(25, "Post number 2"),
      source: accountSourceStandIn,
      error: { kind: "ytDlp", error: { kind: "network", detail: "Connection reset by peer" } },
    }),
    queueStandIn(26, "done", "Post number 3", {
      ...postQueueStandIn(26, "Post number 3"),
      source: accountSourceStandIn,
      result: finishedStandIn(26),
    }),
  ] satisfies QueueItem[],
  /** The carousel downloaded before (`postAgainStandIn`) left its second and fifth files out, the Gofile folder
   * (`filePostAgainStandIn`) its second and sixth. */
  leftOutFiles(video: VideoInfo): number[] | null {
    if (video.videoId === postAgainStandIn.video.videoId) return [2, 5]
    return video.url === filePostAgainStandIn.video.url ? [2, 6] : null
  },
  /** The folder downloaded before (`sharedFolderAgainStandIn`) didn't take five of its files. */
  leftOutSharedFiles(video: VideoInfo): number[] | null {
    return video.videoId === sharedFolderAgainStandIn.video.videoId ? sharedFolderLeftOut : null
  },
  /** A few torrents in each state: one a magnet link still asks its peers for (named by its link, and one not), one
   * waiting its turn, one of a single file, a course of several with files unticked (a hybrid torrent), one whose
   * peers didn't answer, a v2-only torrent read, a dropped file that isn't a torrent; then started ones: downloading,
   * stalled, checking its files, waiting for room, stopped, finished, and refused by its tracker. */
  torrents: [
    torrentStandIn(1, "e4f19cf636409b72571766c2ae89c98fc21a109d", {
      link: magnetStandIn("e4f19cf636409b72571766c2ae89c98fc21a109d", "ubuntu-26.04.1-live-server-amd64.iso"),
      name: "ubuntu-26.04.1-live-server-amd64.iso",
      state: "gettingFileList",
      readingSince: Date.now() - 12_000,
    }),
    torrentStandIn(2, "dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c", {
      link: "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c",
      state: "gettingFileList",
      readingSince: Date.now() - 95_000,
    }),
    torrentStandIn(3, "08ada5a7a6183aae1e09d831df6748d566095a10", {
      link: magnetStandIn("08ada5a7a6183aae1e09d831df6748d566095a10", "Sintel"),
      name: "Sintel",
      state: "gettingFileList",
      copied: true,
    }),
    torrentStandIn(4, "a88fda5954e89178c372716a6a78b8180ed4dad3", {
      link: magnetStandIn("a88fda5954e89178c372716a6a78b8180ed4dad3", "debian-13.2.0-amd64-netinst.iso"),
      name: "debian-13.2.0-amd64-netinst.iso",
      video: torrentVideoStandIn("a88fda5954e89178c372716a6a78b8180ed4dad3", "debian-13.2.0-amd64-netinst.iso", [
        ["debian-13.2.0-amd64-netinst.iso", 792_723_456],
      ]),
      destination: { folder: TORRENTS_FOLDER, source: { kind: "rule", number: 1 } },
      lastDownload: {
        id: 41,
        preset: "",
        filePath: String.raw`C:\Users\You\Downloads\Tsundoku\Torrent\debian-13.2.0-amd64-netinst.iso`,
        fileSize: 792_723_456,
        format: null,
        downloadedAt: Math.floor(Date.now() / 1000) - 40 * 86_400,
        fileExists: true,
        fileCount: 1,
      },
    }),
    torrentStandIn(5, "c9e15763f722f23e98a29decdfae341b98d53056", {
      v2Hash: "5d0f2b3c4a69788e1f2a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f80",
      name: "Open Course - Rust in Practice",
      video: torrentVideoStandIn(
        "c9e15763f722f23e98a29decdfae341b98d53056",
        "Open Course - Rust in Practice",
        [
          ["Week 1/01 Ownership.mp4", 412_000_000],
          ["Week 1/02 Borrowing.mp4", 388_500_000],
          ["Week 1/Slides.pdf", 4_200_000],
          ["Week 2/03 Traits.mp4", 455_900_000],
          ["Week 2/04 Errors.mp4", 301_000_000],
          ["Week 2/Slides.pdf", 3_800_000],
          ["Read Me.txt", 2_048],
        ],
        [2, 5],
      ),
      destination: { folder: String.raw`D:\Courses\Open Course - Rust in Practice`, source: { kind: "rule", number: 2 } },
      ruleId: "rule-1",
    }),
    torrentStandIn(6, "4b6f0c8f5e4f2d9c1a3b7e6d5c4b3a2918f7e6d5", {
      link: magnetStandIn("4b6f0c8f5e4f2d9c1a3b7e6d5c4b3a2918f7e6d5", "Old Mixtape (2009)"),
      name: "Old Mixtape (2009)",
      state: "needsAttention",
      problem: { kind: "noPeers", seconds: 180, withoutDht: false },
    }),
    torrentStandIn(7, "caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e", {
      link: "magnet:?xt=urn:btmh:1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e&dn=New+Format",
      name: "New Format",
      video: torrentVideoStandIn("caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e", "New Format", [
        ["Track 01.flac", 31_457_280],
        ["Track 02.flac", 28_311_552],
      ]),
      destination: { folder: TORRENTS_FOLDER, source: { kind: "rule", number: 1 } },
    }),
    torrentStandIn(8, "", {
      infoHash: null,
      name: "download.torrent",
      state: "needsAttention",
      problem: { kind: "notATorrentFile", detail: "expected a dictionary" },
    }),
    startedTorrentStandIn(9, "6a9759bffd5c0af65319979fb7832189f4f3c35d", "Sintel (2010) 4K.mkv", 4_312_000_000, {
      state: "downloading",
      progress: torrentProgressStandIn(9, 1_820_000_000, 4_312_000_000, {
        downloadSpeed: 11_200_000,
        uploadSpeed: 640_000,
        peers: 38,
        seeds: 31,
        downloaded: 1_830_000_000,
        uploaded: 210_000_000,
        secondsLeft: 222,
      }),
    }),
    startedTorrentStandIn(10, "0b1e8a3a2c4d5e6f708192a3b4c5d6e7f8091a2b", "Old Lecture Notes.zip", 48_000_000, {
      state: "downloading",
      progress: torrentProgressStandIn(10, 12_582_912, 48_000_000, { stalled: true }),
    }),
    startedTorrentStandIn(11, "1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d", "fedora-43-x86_64.iso", 2_400_000_000, {
      state: "checking",
      progress: torrentProgressStandIn(11, 600_000_000, 2_400_000_000, { checked: 0.42 }),
    }),
    startedTorrentStandIn(12, "2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e", "Archive Footage 1080p.mkv", 61_000_000_000, {
      state: "waiting",
      progress: torrentProgressStandIn(12, 0, 61_000_000_000),
      hold: {
        kind: "notEnoughRoom",
        drive: "C:",
        free: 41_000_000_000,
        needed: 64_155_000_000,
        others: 2_500_000_000,
        until: Date.now() + 30_000,
      },
    }),
    startedTorrentStandIn(13, "3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f", "Big Buck Bunny 4K.mp4", 935_000_000, {
      state: "stopped",
      progress: torrentProgressStandIn(13, 402_000_000, 935_000_000, { uploaded: 51_000_000 }),
    }),
    startedTorrentStandIn(14, "4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a", "debian-13.2.0-arm64-netinst.iso", 701_000_000, {
      state: "finished",
      progress: torrentProgressStandIn(14, 701_000_000, 701_000_000, { uploaded: 96_000_000 }),
      finishedAt: Math.floor(Date.now() / 1000) - 3_600,
    }),
    torrentStandIn(18, "8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e", {
      name: "Docs & Comics Pack",
      state: "finished",
      video: torrentVideoStandIn(
        "8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e",
        "Docs & Comics Pack",
        [
          ["Guide.md", 1_400],
          ["Bonus.zip", 12_800],
          ["Cover.svg", 4_096],
        ],
      ),
      destination: { folder: TORRENTS_FOLDER, source: { kind: "rule", number: 1 } },
      downloadFolder: TORRENTS_FOLDER,
      progress: torrentProgressStandIn(18, 18_296, 18_296, { uploaded: 4_096 }),
      finishedAt: Math.floor(Date.now() / 1000) - 1_800,
    }),
    torrentStandIn(16, "6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c", {
      link: magnetStandIn("6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c", "Coastlines S01 1080p"),
      name: "Coastlines S01 1080p",
      state: "downloading",
      video: torrentVideoStandIn(
        "6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c",
        "Coastlines S01 1080p",
        [
          ["Coastlines.S01E01.Cliffs.1080p.WEB-DL.mkv", 1_610_000_000],
          ["Coastlines.S01E01.Cliffs.1080p.WEB-DL.en.srt", 61_000],
          ["Coastlines.S01E02.Estuaries.1080p.WEB-DL.mkv", 1_540_000_000],
          ["Coastlines.S01E02.Estuaries.1080p.WEB-DL.en.srt", 58_000],
          ["Coastlines.S01E03.Reefs.1080p.WEB-DL.mkv", 1_720_000_000],
          ["Coastlines.S01E03.Reefs.1080p.WEB-DL.en.srt", 64_000],
          ["Extras/Behind the Scenes.mkv", 410_000_000],
          ["Extras/Poster.jpg", 2_400_000],
          ["Coastlines.nfo", 3_100],
        ],
        [6],
      ),
      destination: { folder: TORRENTS_FOLDER, source: { kind: "rule", number: 1 } },
      downloadFolder: TORRENTS_FOLDER,
      trackers: [{ url: "https://torrent.example.org/announce", name: "torrent.example.org" }],
      progress: torrentProgressStandIn(16, 2_030_000_000, 4_872_586_100, {
        downloadSpeed: 5_400_000,
        uploadSpeed: 220_000,
        peers: 24,
        seeds: 19,
        secondsLeft: 526,
        health: "good",
      }),
    }),
    startedTorrentStandIn(15, "5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b", "Members Only Pack.rar", 3_200_000_000, {
      state: "downloading",
      progress: torrentProgressStandIn(15, 0, 3_200_000_000, {
        stalled: true,
        refused: {
          kind: "trackerRefused",
          tracker: "https://torrent.example.org/announce",
          message: "Unregistered torrent",
        },
      }),
    }),
  ] satisfies Torrent[],
  /** A stand-in torrent's details: its files as far as its progress goes, two peers while it runs, its trackers
   * working, or refusing it for the one refused. */
  torrentDetails(id: number): TorrentDetails {
    const torrent = standIns.torrents.find((each) => each.id === id)
    const progress = torrent?.progress ?? null
    const share = progress && progress.wanted > 0 ? progress.done / progress.wanted : 0
    const video = torrent?.video
    const files = video
      ? (video.sharedFiles?.length ? video.sharedFiles : [{ path: video.title, size: video.files?.bytes ?? 0, picked: true }])
      : []
    const running = torrent?.state === "downloading" || torrent?.state === "checking"
    return {
      id,
      files: files.map((file) => ({
        path: file.path,
        size: file.size,
        picked: file.picked,
        done: !file.picked || !progress ? null : Math.floor(file.size * share),
      })),
      peers: running
        ? [
            { address: "203.0.113.24:51413", client: "qBittorrent 5.1.2", downloadSpeed: 6_200_000, uploadSpeed: 0, progress: 1 },
            { address: "[2001:db8::7]:6881", client: "Transmission 4.1.0", downloadSpeed: 1_100_000, uploadSpeed: 640_000, progress: 0.37 },
          ]
        : [],
      trackers: (torrent?.trackers ?? []).map(({ url }) => ({
        url,
        answer:
          progress?.refused?.kind === "trackerRefused"
            ? { kind: "refused", message: progress.refused.message }
            : running
              ? { kind: "working", peers: 50 }
              : { kind: "notYet" },
      })),
    }
  },
  pendingLinks: [
    pendingStandIn(1, "https://www.instagram.com/p/DfPQchkG1tg/", {
      ruleId: "rule-1",
      preview: {
        ...postStandIn,
        video: {
          ...postStandIn.video,
          postFiles: postStandIn.video.postFiles?.map((file) => ({ ...file, picked: file.number !== 3 })),
        },
      },
    }),
    pendingStandIn(8, "https://www.instagram.com/p/DfPQchkAgain/", {
      preview: {
        ...postAgainStandIn,
        video: {
          ...postAgainStandIn.video,
          postFiles: postAgainStandIn.video.postFiles?.map((file) => ({ ...file, picked: [2, 5].includes(file.number) })),
        },
      },
    }),
    pendingStandIn(2, "https://www.youtube.com/watch?v=dQw4w9WgXcQ", {
      preview: {
        ...previewStandIn,
        video: { ...previewStandIn.video, videoId: "dQw4w9WgXcQ", title: "A Video Not Downloaded Yet" },
        lastDownload: null,
        missingJsRuntime: false,
        mirrors: [],
      },
      presetId: "audio-mp3",
    }),
    pendingStandIn(141, "https://www.mediafire.com/file/modpack7/ModPack_v7.7z/file", {
      preview: {
        video: {
          site: "mediafire",
          siteName: "mediafire.com",
          videoId: "modpack7",
          url: "https://www.mediafire.com/file/modpack7/ModPack_v7.7z/file",
          title: "ModPack_v7.7z",
          uploader: null,
          durationSeconds: null,
          uploadDate: "2026-12-18",
          thumbnailUrl: null,
          bestHeight: null,
          post: null,
          files: { count: 1, bytes: 256_000_000 },
        },
        lastDownload: null,
        inQueue: false,
        missingJsRuntime: false,
        mirrors: [],
      },
      mirrors: [
        { url: "https://www.mediafire.com/file/modpack7/ModPack_v7.7z/file", hostName: "mediafire.com", status: "ready", kind: "mirror" },
        { url: "https://mega.nz/file/modpack7#Key", hostName: "mega.nz", status: "untried", kind: "mirror" },
        { url: "https://gofile.io/d/modpack7", hostName: "gofile.io", status: "dead", kind: "mirror" },
        { url: "https://multiup.io/en/mirror/modpack7", hostName: "MultiUp", status: "untried", kind: "aggregator" },
      ],
    }),
    pendingStandIn(142, "https://1fichier.com/?shaderfail", {
      state: "failed",
      error: { kind: "unavailable", detail: "File expired or removed" },
      mirrors: [
        { url: "https://1fichier.com/?shaderfail", hostName: "1fichier.com", status: "failed", kind: "mirror" },
        { url: "https://www.mediafire.com/file/shaderok/ShaderPack_v2.zip/file", hostName: "mediafire.com", status: "untried", kind: "mirror" },
      ],
    }),
    pendingStandIn(3, "https://www.youtube.com/watch?v=jNQXAC9IVRw", { preview: previewStandIn }),
    pendingStandIn(7, "https://mega.nz/folder/AbCdEfGh#key", {
      preview: { ...sharedFolderStandIn, video: withSharedFilesPicked(sharedFolderStandIn.video, [0, 2, 3, 4, 5, 6]) },
    }),
    pendingStandIn(13, "https://mega.nz/folder/AgainAgain#key", {
      preview: {
        ...sharedFolderAgainStandIn,
        video: withSharedFilesPicked(sharedFolderAgainStandIn.video, sharedFolderLeftOut),
      },
    }),
    // Read before its first download, so every file is still ticked: the sentence over them doesn't claim they're the
    // ones not picked.
    pendingStandIn(14, "https://gofile.io/d/AgainAgain", { preview: filePostAgainStandIn }),
    pendingStandIn(143, "https://cdn.example.org/sdk/SDK_Bundle_v3.zip", {
      preview: {
        video: {
          site: "cdn.example.org",
          siteName: "cdn.example.org",
          videoId: "sdk-bundle-v3",
          url: "https://cdn.example.org/sdk/SDK_Bundle_v3.zip",
          title: "SDK_Bundle_v3.zip",
          uploader: null,
          durationSeconds: null,
          uploadDate: null,
          thumbnailUrl: null,
          bestHeight: null,
          post: null,
          files: { count: 1, bytes: 96_024_820 },
          postFiles: [],
          sharedFiles: [],
          tags: [],
          links: [],
          trackers: [],
          direct: {
            fromBrowser: false,
            sizeUnknown: false,
            archiveSize: 96_024_820,
            remoteZipInspectable: true,
            remoteZipInspected: false,
          },
        },
        lastDownload: null,
        inQueue: false,
        missingJsRuntime: false,
        mirrors: [],
      },
    }),
    pendingStandIn(4, "https://www.instagram.com/p/Another1/", { state: "reading" }),
    pendingStandIn(5, "https://www.instagram.com/p/Another2/", {
      state: "waiting",
      startWhenRead: true,
      hold: { site: "Instagram", until: Date.now() + 8 * 60_000 },
    }),
    pendingStandIn(6, "https://www.instagram.com/p/Private1/", {
      state: "failed",
      error: { kind: "signInRequired", detail: "login required", site: "Instagram", cookies: "notSignedIn" },
    }),
    pendingStandIn(40, "https://someone.fanbox.cc/posts/12926792", {
      state: "failed",
      error: { kind: "fanboxSignInNeeded", refused: false },
    }),
    // Couldn't Be Read, two of them, for its heading's Try Again and Remove.
    pendingStandIn(41, "https://www.youtube.com/watch?v=aaaaaaaaaaa", {
      state: "failed",
      error: { kind: "unavailable", detail: "[youtube] aaaaaaaaaaa: This video is unavailable" },
    }),
    pendingStandIn(42, "https://www.example.com/a-page", { state: "failed", error: { kind: "unsupportedSite" } }),
    pendingStandIn(12, "https://mega.nz/#P!AgESNFZ4mrwAAQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eH9VsEHziCLjOu1HNUk6o", {
      state: "needsPassword",
      error: { kind: "passwordNeeded", wrong: true, tried: 0 },
    }),
    pendingStandIn(16, "https://www.youtube.com/@NASA", { state: "needsPicking", caught: true, listing: "channel" }),
    pendingStandIn(17, "https://x.com/i/history/likes", {
      state: "needsPicking",
      caught: true,
      listing: "account",
      cookieSource: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
    }),
    pendingStandIn(18, "https://soundcloud.com/someone/sets/an-album", { state: "needsPicking" }),
    pendingStandIn(15, "https://www.instagram.com/p/Copied1/", { state: "reading", caught: true }),
    pendingStandIn(9, "https://github.com/Fuzen777/Tsundoku", { state: "waiting", caught: true }),
    pendingStandIn(10, "https://www.bbc.com/news/an-article", { state: "waiting", fromFile: true }),
    pendingStandIn(11, "https://vimeo.com/76979871", { state: "reading", fromFile: true }),
    pendingStandIn(43, "https://www.youtube.com/watch?v=removed01", { removedBefore: true, preview: previewStandIn }),
  ] satisfies PendingLink[],
  removedLinksCount: (): number => standInRemovedLinksCount,
  addPendingLinks: (links: string[], packageId: number | null = null): AddedLinks => {
    const existing = new Set(standIns.pendingLinks.map((item) => item.link))
    let added = 0
    let alreadyPending = 0
    const nextLinks: PendingLink[] = []
    for (const raw of links) {
      const link = raw.trim()
      if (!/^https?:\/\//i.test(link)) continue
      if (existing.has(link)) {
        alreadyPending += 1
        continue
      }
      existing.add(link)
      nextStandInPendingId += 1
      nextLinks.push(
        pendingStandIn(nextStandInPendingId, link, {
          state: "waiting",
          packageId,
        }),
      )
      added += 1
    }
    if (nextLinks.length > 0) {
      standIns.pendingLinks = [...standIns.pendingLinks, ...nextLinks]
      notifyStandInPending()
    }
    return { added, alreadyPending }
  },
  clearRemovedLinks: (): number => {
    const cleared = standInRemovedLinksCount
    standInRemovedLinksCount = 0
    for (const item of standIns.pendingLinks) item.removedBefore = false
    return cleared
  },
  listArrangements: {
    pending: { group: "none", byStatus: true, sort: "added", descending: false },
    queue: { group: "none", byStatus: false, sort: "added", descending: false },
    watched: {
      show: "sources",
      group: "site",
      sort: "mostNew",
      descending: true,
      layout: "cards",
      showLatestDownloads: true,
      showDetails: true,
      showExtraActions: true,
      onlyWithNew: false,
    },
    history: { group: "none", sort: "downloaded", descending: true },
    torrents: { group: "none", byStatus: false, sort: "added", descending: false, layout: "slots" },
  } satisfies ListArrangements,
  pickerLayouts: {
    items: { view: "gallery", size: 2, hideDownloaded: false, groupByType: false },
    watched: { view: "gallery", size: 2, hideDownloaded: false, groupByType: false },
    postFiles: { view: "gallery", size: 1, hideDownloaded: false, groupByType: false },
    queueSources: { view: "gallery", size: 2, hideDownloaded: false, groupByType: false },
    pending: { view: "list", size: 2, hideDownloaded: false, groupByType: false },
    history: { view: "list", size: 2, hideDownloaded: false, groupByType: false },
    torrentFiles: { view: "gallery", size: 3, hideDownloaded: false, groupByType: false },
  } satisfies PickerLayouts,
  foldedHeaders: {
    pending: ["/removedBefore"],
    queue: [],
    watched: ["/dormant"],
    history: [],
    torrents: [],
  } satisfies FoldedHeaders,
  /** Words that start with http:// or https://, each once (the core also takes links without them), with those whose
   * path ends in .torrent apart, and words that start with magnet:?. */
  linksInText(text: string): FoundLinks {
    const words = text.split(/\s+/)
    const links = words.filter((word) => /^https?:\/\//i.test(word))
    const magnets = words.filter((word) => /^magnet:\?/i.test(word))
    return sortedLinks([...new Set(links)], [...new Set(magnets)])
  },
  /** The same words, or the text's one word when it has a dot in it, as the core takes "youtu.be/…". */
  linksInCopy(text: string): FoundLinks {
    const words = text.split(/\s+/).filter(Boolean)
    const [only] = words
    if (words.length === 1 && only.includes(".") && !only.includes("://") && !/^magnet:/i.test(only)) {
      return sortedLinks([`https://${only}`], [])
    }
    return standIns.linksInText(text)
  },
  /** As the core checks a dropped file: by its extension, and at most 10 MB. */
  checkLinkFile(name: string, size: number): LinkFileKind {
    const extension = /\.(txt|html?|url|torrent)$/i.exec(name)?.[1].toLowerCase()
    if (!extension) throw { kind: "unsupportedType", name } satisfies LinkFileError
    const maxBytes = 10 * 1024 * 1024
    if (size > maxBytes) throw { kind: "tooLarge", name, maxBytes } satisfies LinkFileError
    if (extension === "txt") return "text"
    return extension === "url" ? "shortcut" : extension === "torrent" ? "torrent" : "bookmarks"
  },
  /** Every http or https link and magnet link in the file's text, each once, or noLinks. */
  linksInLinkFile(name: string, bytes: Uint8Array): FoundLinks {
    const text = new TextDecoder().decode(bytes)
    const links = text.match(/https?:\/\/[^\s"'<>]+/gi) ?? []
    const magnets = text.match(/magnet:\?[^\s"'<>]+/gi) ?? []
    if (links.length === 0 && magnets.length === 0) throw { kind: "noLinks", name } satisfies LinkFileError
    return sortedLinks([...new Set(links)], [...new Set(magnets)])
  },
  /** A browser can't fetch the files, so every link goes on as a web link. */
  addTorrentWebLinks(links: string[]): FetchedTorrentLinks {
    return { torrents: { added: 0, alreadyHere: 0 }, links }
  },
  inspectFilePreview(source: PreviewSource, password: string | null = null): PreviewDescriptor {
    const svgData = (label: string, accent: string) =>
      `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="800" height="500" viewBox="0 0 800 500"><rect width="800" height="500" fill="${accent}"/><text x="50%" y="50%" dominant-baseline="middle" text-anchor="middle" fill="#ffffff" font-family="sans-serif" font-size="36">${label}</text></svg>`)}`
    if (source.kind === "download") {
      if (source.downloadId === 4 && (source.position ?? 0) === 0) {
        return {
          source,
          fileName: "3780_1.svg",
          extension: "svg",
          size: 4_096,
          modifiedAt: 1_793_400_000,
          kind: "image",
          content: { kind: "image", token: svgData("Carousel Photo 1", "#165e83"), mime: "image/svg+xml", needsPrepare: false },
          items: [
            { source: { kind: "download", downloadId: 4, position: 0 }, name: "3780_1.svg", size: 4_096 },
            { source: { kind: "download", downloadId: 4, position: 1 }, name: "notes.md", size: 1_420 },
          ],
          currentItem: 0,
          cacheKey: null,
        }
      }
      if (source.downloadId === 4 && source.position === 1) {
        return {
          source,
          fileName: "notes.md",
          extension: "md",
          size: 1_420,
          modifiedAt: 1_793_400_000,
          kind: "markdown",
          content: {
            kind: "text",
            format: "markdown",
            text: "# Post Release Notes\n\n- Built-in markdown previewer\n- Supports `inline code` and **bold text**.",
            sanitizedHtml: null,
            truncated: false,
          },
          items: [
            { source: { kind: "download", downloadId: 4, position: 0 }, name: "3780_1.svg", size: 4_096 },
            { source: { kind: "download", downloadId: 4, position: 1 }, name: "notes.md", size: 1_420 },
          ],
          currentItem: 1,
          cacheKey: null,
        }
      }
      if (source.downloadId === 3) {
        return {
          source,
          fileName: "Big Buck Bunny Comic.cbz",
          extension: "cbz",
          size: 14_500_000,
          modifiedAt: 1_793_259_200,
          kind: "comic",
          content: {
            kind: "comic",
            format: "cbz",
            pageTokens: [svgData("Comic Page 1", "#165e83"), svgData("Comic Page 2", "#2b6b4f"), svgData("Comic Page 3", "#6b3b75")],
            pageNames: ["01.svg", "02.svg", "03.svg"],
            sessionToken: null,
          },
          items: [],
          currentItem: 0,
          cacheKey: null,
        }
      }
      if (source.downloadId === 2) {
        return {
          source,
          fileName: "Me at the zoo.epub",
          extension: "epub",
          size: 512_000,
          modifiedAt: 1_793_172_800,
          kind: "epub",
          content: {
            kind: "epub",
            title: "Me at the Zoo",
            author: "jawed",
            chapters: [
              { index: 0, title: "Chapter 1: Elephants", href: "ch1.xhtml" },
              { index: 1, title: "Chapter 2: Reflections", href: "ch2.xhtml" },
            ],
          },
          items: [],
          currentItem: 0,
          cacheKey: null,
        }
      }
      return {
        source,
        fileName: "Finished Preview.svg",
        extension: "svg",
        size: 791_201,
        modifiedAt: 1_793_876_473,
        kind: "image",
        content: { kind: "image", token: svgData("Stand-In Image Preview", "#165e83"), mime: "image/svg+xml", needsPrepare: false },
        items: [],
        currentItem: 0,
        cacheKey: null,
      }
    }
    if (source.torrentId === 18 && source.fileIndex === 0) {
      return {
        source,
        fileName: "Guide.md",
        extension: "md",
        size: 1_400,
        modifiedAt: 1_793_876_473,
        kind: "markdown",
        content: {
          kind: "text",
          format: "markdown",
          text: "# Torrent Guide\n\nPreviewed directly from a completed torrent file.",
          sanitizedHtml: null,
          truncated: false,
        },
        items: [
          { source: { kind: "torrent", torrentId: 18, fileIndex: 0 }, name: "Guide.md", size: 1_400 },
          { source: { kind: "torrent", torrentId: 18, fileIndex: 1 }, name: "Bonus.zip", size: 12_800 },
          { source: { kind: "torrent", torrentId: 18, fileIndex: 2 }, name: "Cover.svg", size: 4_096 },
        ],
        currentItem: 0,
        cacheKey: null,
      }
    }
    if (source.torrentId === 18 && (source.fileIndex === 1 || source.fileIndex === null)) {
      if (password === "wrong") {
        throw { kind: "archivePasswordNeeded", wrong: true }
      }
      return {
        source,
        fileName: "Bonus.zip",
        extension: "zip",
        size: 12_800,
        modifiedAt: 1_793_876_473,
        kind: "archive",
        content: {
          kind: "archive",
          format: "zip",
          readOnly: false,
          entries: [
            { index: 0, path: "notes.txt", size: 512, isDir: false, isSymlink: false, kind: "text", extractable: true },
            { index: 1, path: "artwork/poster.svg", size: 4_096, isDir: false, isSymlink: false, kind: "image", extractable: true },
          ],
          sessionToken: null,
        },
        items: [
          { source: { kind: "torrent", torrentId: 18, fileIndex: 0 }, name: "Guide.md", size: 1_400 },
          { source: { kind: "torrent", torrentId: 18, fileIndex: 1 }, name: "Bonus.zip", size: 12_800 },
          { source: { kind: "torrent", torrentId: 18, fileIndex: 2 }, name: "Cover.svg", size: 4_096 },
        ],
        currentItem: 1,
        cacheKey: null,
      }
    }
    if (source.torrentId === 18 && source.fileIndex === 2) {
      return {
        source,
        fileName: "Cover.svg",
        extension: "svg",
        size: 4_096,
        modifiedAt: 1_793_876_473,
        kind: "image",
        content: { kind: "image", token: svgData("Torrent Cover", "#2b6b4f"), mime: "image/svg+xml", needsPrepare: false },
        items: [
          { source: { kind: "torrent", torrentId: 18, fileIndex: 0 }, name: "Guide.md", size: 1_400 },
          { source: { kind: "torrent", torrentId: 18, fileIndex: 1 }, name: "Bonus.zip", size: 12_800 },
          { source: { kind: "torrent", torrentId: 18, fileIndex: 2 }, name: "Cover.svg", size: 4_096 },
        ],
        currentItem: 2,
        cacheKey: null,
      }
    }
    return {
      source,
      fileName: "debian-13.2.0-arm64-netinst.iso",
      extension: "iso",
      size: 701_000_000,
      modifiedAt: 1_793_876_473,
      kind: "unsupported",
      content: { kind: "unsupported", reason: "Built-in preview isn't available for this file type." },
      items: [],
      currentItem: 0,
      cacheKey: null,
    }
  },
  inspectArchiveEntryPreview(source: PreviewSource, entryIndex: number): PreviewDescriptor {
    if (entryIndex === 1) {
      const svg = `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400"><rect width="600" height="400" fill="#2b6b4f"/><text x="50%" y="50%" dominant-baseline="middle" text-anchor="middle" fill="#fff" font-family="sans-serif" font-size="30">Poster Inside ZIP</text></svg>`)}`
      return {
        source,
        fileName: "poster.svg",
        extension: "svg",
        size: 4_096,
        modifiedAt: null,
        kind: "image",
        content: { kind: "image", token: svg, mime: "image/svg+xml", needsPrepare: false },
        items: [],
        currentItem: 0,
        cacheKey: "00000001.svg",
      }
    }
    return {
      source,
      fileName: "notes.txt",
      extension: "txt",
      size: 512,
      modifiedAt: null,
      kind: "text",
      content: {
        kind: "text",
        format: "plain",
        text: "Contents of notes.txt extracted on demand from Bonus.zip.",
        sanitizedHtml: null,
        truncated: false,
      },
      items: [],
      currentItem: 0,
      cacheKey: "00000000.txt",
    }
  },
  prepareMediaPreview(_source: PreviewSource, _cacheKey: string | null): PreparedPreview {
    return { token: "", mime: "video/mp4", reason: "native" }
  },
  readEpubChapter(_source: PreviewSource, chapterIndex: number): EpubChapterContent {
    const body =
      chapterIndex === 0
        ? "<p>Here we are in front of the elephants.</p>"
        : "<p>Second chapter of the built-in EPUB reader.</p>"
    return {
      index: chapterIndex,
      title: chapterIndex === 0 ? "Chapter 1: Elephants" : "Chapter 2: Reflections",
      html: `<!DOCTYPE html><html><body style="font-family:sans-serif;padding:24px">${body}</body></html>`,
    }
  },
  downloadPreviewImages(downloadId: number): PostPreviewImage[] {
    const svgData = (label: string, accent: string) =>
      `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="800" height="500" viewBox="0 0 800 500"><rect width="800" height="500" fill="${accent}"/><text x="50%" y="50%" dominant-baseline="middle" text-anchor="middle" fill="#ffffff" font-family="sans-serif" font-size="36">${label}</text></svg>`)}`
    return [
      {
        name: "3780_1.svg",
        localToken: svgData(`Local Post ${downloadId} · Image 1`, "#165e83"),
        video: false,
        position: 0,
      },
      {
        name: "3780_2.svg",
        localToken: svgData(`Local Post ${downloadId} · Image 2`, "#2b6b4f"),
        video: false,
        position: 1,
      },
      {
        name: "3780_3.svg",
        localToken: svgData(`Local Post ${downloadId} · Image 3`, "#6b3b75"),
        video: false,
        position: 2,
      },
    ]
  },
  fetchFanboxPostImages(_url: string): PostPreviewImage[] {
    const svgData = (label: string, accent: string) =>
      `data:image/svg+xml;utf8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="800" height="500" viewBox="0 0 800 500"><rect width="800" height="500" fill="${accent}"/><text x="50%" y="50%" dominant-baseline="middle" text-anchor="middle" fill="#ffffff" font-family="sans-serif" font-size="36">${label}</text></svg>`)}`
    return [
      { name: "9000 01.svg", remoteUrl: svgData("Fanbox Post Image 1", "#165e83"), video: false },
      { name: "9000 02.svg", remoteUrl: svgData("Fanbox Post Image 2", "#2b6b4f"), video: false },
      { name: "9000 03.svg", remoteUrl: svgData("Fanbox Post Image 3", "#6b3b75"), video: false },
    ]
  },
  /**
   * A downloaded video after a short wait; a post of images for an Instagram link; a post of files for a Gofile link
   * (downloaded before when the link has "again"); a shared folder for a MEGA link (of
   * `folderSize` files, else 25; downloaded before when the link has "again"); a listing for a channel, playlist or
   * account (`listingKind`); or a failure for a link containing "fail", or "images" (gallery-dl not set up). A link
   * with "#P!" needs a password, "secret".
   */
  fetchPreview(
    link: string,
    password: string | null = null,
    folderSize: number | null = null,
    listingSize: number | null = null,
    cookieSource: CookieSource | null = null,
  ): Promise<LinkPreview> {
    const kind = standIns.listingKind(link)
    return new Promise((resolve, reject) =>
      setTimeout(() => {
        if (link.includes("#P!") && password !== "secret") {
          reject({ kind: "passwordNeeded", wrong: password !== null, tried: 0 })
        } else if (link.includes("fail")) {
          reject({ kind: "unavailable", detail: "[youtube] aaaaaaaaaaa: This video is unavailable" })
        } else if (link.includes("images")) {
          reject({ kind: "imagesNotSetUp" })
        } else if (kind) {
          resolve({
            kind: "listing",
            listing: listingStandIn(kind, isOnX(link), isBig(link), listingSize, cookieSource),
            skipped: [],
          })
        } else if (link.includes("instagram")) {
          resolve({ kind: "video", ...postStandIn })
        } else if (link.includes("gofile.io")) {
          resolve({ kind: "video", ...(link.toLowerCase().includes("again") ? filePostAgainStandIn : filePostStandIn) })
        } else if (/\.(zip|7z|rar)(\?|#|$)/i.test(link) && !/\.part\d+\.rar(\?|#|$)/i.test(link)) {
          const cleanPath = link.split("?")[0].split("#")[0]
          const fileName = cleanPath.split("/").pop() || "GameAssets_v2.zip"
          const isAgain = link.toLowerCase().includes("again")
          const zipVideo: VideoInfo = {
            site: "cdn.example.org",
            siteName: "cdn.example.org",
            videoId: fileName.toLowerCase(),
            url: link,
            title: fileName,
            uploader: null,
            durationSeconds: null,
            uploadDate: null,
            thumbnailUrl: null,
            bestHeight: null,
            post: null,
            files: { count: 1, bytes: 68_400_000 },
            postFiles: [],
            sharedFiles: [],
            tags: [],
            links: [],
            trackers: [],
            direct: {
              fromBrowser: false,
              sizeUnknown: false,
              archiveSize: 68_400_000,
              remoteZipInspectable: true,
              remoteZipInspected: false,
            },
          }
          const lastDownload = isAgain
            ? {
                id: 901,
                downloadedAt: Math.floor(Date.now() / 1000) - 86_400 * 3,
                preset: "Original",
                filePath: `C:\\Downloads\\Archives\\${fileName}`,
                fileSize: 68_400_000,
                format: null,
                fileExists: true,
                fileCount: 5,
              }
            : null
          const ruleDecision = standIns.ruleInspectRemoteZip(zipVideo)
          const autoInspect = ruleDecision ? ruleDecision.inspect : standIns.downloadOptions.unpack.inspectRemoteZip
          if (autoInspect) {
            void standIns.inspectRemoteZip(zipVideo).then((outcome) => {
              resolve({
                kind: "video",
                video: outcome.kind === "inspected" ? outcome.video : zipVideo,
                lastDownload,
                inQueue: false,
                missingJsRuntime: false,
                mirrors: [],
              })
            })
            return
          }
          resolve({
            kind: "video",
            video: zipVideo,
            lastDownload,
            inQueue: false,
            missingJsRuntime: false,
            mirrors: [],
          })
        } else if (link.includes("mega.nz")) {
          const folder = link.toLowerCase().includes("again")
            ? sharedFolderAgainStandIn
            : folderSize
              ? sharedFolderStandInOf(folderSize)
              : sharedFolderStandIn
          resolve({ kind: "video", ...folder })
        } else {
          resolve({ kind: "video", ...previewStandIn })
        }
      }, kind ? 1600 : 800),
    )
  },
  /**
   * The items after a stand-in listing's first ones, a batch every 600 ms: 50 for Load More (48 on the account), and
   * for Load New and Load All batches of 100 (96 on the account) up to 1,000 videos on the channel or the account's
   * 8,634 posts, Load New until it has as many new ones as asked. The X account has 369 posts, which no batch says: its
   * 372 photos and videos are all the site counts; the big one (a link containing "big") has 2,400, and X makes its
   * read wait 20 seconds after each 400. A link containing "fail" fails after the first batch; `cancelLoadingMore`
   * stops it.
   */
  loadMoreOfListing(
    more: ListingMore,
    read: MoreRead,
    onItems: (batch: MoreItems) => void,
    onPause: (pause: { site: string; until: number } | null) => void = () => {},
    onProgress: (progress: ListingProgress) => void = () => {},
  ): Promise<void> {
    const onX = isOnX(more.link)
    const big = onX && isBig(more.link)
    const account = onX || more.link.includes("instagram.com")
    const total = big ? 2400 : onX ? 369 : account ? 8634 : 1000
    const all = read.kind !== "next"
    const step = onX ? (all ? 100 : 25) : account ? (all ? 96 : 24) : all ? 100 : 25
    const nextGoal = read.kind === "next" ? Math.min(total - more.read, onX ? 50 : account ? 48 : 50) : null
    loadingMore.stopped = false
    onProgress({ kind: "connecting" })
    return new Promise((resolve, reject) => {
      let index = more.read
      let found = 0
      let loaded = 0
      let sinceWait = 0
      let page = 1
      const next = () => {
        if (loadingMore.stopped) {
          reject({ kind: "cancelled" })
          return
        }
        if (big && sinceWait >= 400) {
          sinceWait = 0
          const until = Date.now() + 20_000
          onPause({ site: "X", until })
          onProgress({ kind: "waiting", site: "X", seconds: null, until, fractionNum: index - more.read, fractionDen: total - more.read })
          loadingMore.timer = setTimeout(() => {
            if (!loadingMore.stopped) onPause(null)
            next()
          }, 20_000)
          return
        }
        if (more.link.includes("fail") && index > more.read) {
          reject({ kind: "tooManyRequests", detail: "429", site: "Instagram", until: Date.now() + 5 * 60_000 })
          return
        }
        const targetItems = nextGoal ?? (read.kind === "new" ? read.count : total - more.read)
        const totalPages = targetItems > 0 ? Math.max(page, Math.ceil(targetItems / step)) : null
        onProgress({
          kind: "readingPage",
          page,
          totalPages,
          approximate: read.kind !== "next",
          items: loaded,
          totalItems: targetItems > 0 ? targetItems : null,
        })
        const count = Math.min(step, total - index)
        const items = Array.from({ length: count }, (_, at) => listedStandIn(account ? "account" : "channel", index + at))
        index += count
        loaded += count
        sinceWait += count
        page += 1
        found += items.filter((item) => item.lastDownload === null && !item.inQueue).length
        const ended = index >= total
        const said = onX ? null : account || ended ? total : null
        onItems({ items, more: ended ? null : { ...more, read: index }, total: said })
        if (ended || (nextGoal !== null && loaded >= nextGoal) || (read.kind === "new" && found >= read.count)) resolve()
        else loadingMore.timer = setTimeout(next, 450)
      }
      loadingMore.timer = setTimeout(next, 450)
    })
  },
  cancelLoadingMore(): Promise<void> {
    loadingMore.stopped = true
    return Promise.resolve()
  },
  /** A channel's 1,000 videos, after a moment; `?count=fail` fails it. */
  countListing(more: ListingMore): Promise<number | null> {
    if (!more.channelId) return Promise.resolve(null)
    return new Promise((resolve, reject) =>
      setTimeout(() => {
        if (window.location.search.includes("count=fail")) {
          reject({ kind: "failed", detail: "yt-dlp stopped" })
        } else {
          resolve(1000)
        }
      }, 1500),
    )
  },
  /** As the core tells them: a YouTube channel (`/@name`) or playlist (`/playlist?list=`), an Instagram account or saved collection, an X account/bookmarks/likes, or a Pixiv artist/feed/bookmarks. */
  listingKind(link: string): ListingKind | null {
    if (/youtube\.com\/(@[^/?#]+|channel\/|c\/|user\/)/.test(link)) return "channel"
    if (/youtube\.com\/playlist\?list=/.test(link)) return "playlist"
    if (/instagram\.com\/(?!p\/|reels?\/|stories\/|explore\/)[\w.]+\/?(posts\/?|reels\/?|saved\/?(all-posts\/?|[^/?#]+\/\d+\/?)?)?$/.test(link))
      return "account"
    if (
      isOnX(link) &&
      (/\.com\/i\/(bookmarks(\/[\w-]+)?|history(\/(likes|bookmarks(\/[\w-]+)?))?)\/?([?#]|$)/i.test(link) ||
        /\.com\/(?!i\/|home\b|explore\b|search\b)\w{1,15}\/(likes|media|with_replies|highlights)\/?([?#]|$)/i.test(link) ||
        /\.com\/(?!i\/|home\b|explore\b|search\b)\w{1,15}\/?([?#]|$)/.test(link))
    )
      return "account"
    if (/pixiv\.net\/(?:[a-z]{2}\/)?(users\/\d+(?:\/(?:artworks|illustrations|manga|bookmarks\/artworks(?:\/[^/?#]+)?))?|bookmark_new_illust\.php|bookmark\.php|tags\/[^/?#]+)/i.test(link))
      return /pixiv\.net\/.*type=novel/i.test(link) ? null : "account"
    return null
  },
  browserCookieSources(): DiscoveredCookieSource[] {
    const builtIn: DiscoveredCookieSource[] = standInSiteSignIns.map((entry) => ({
      source: { browser: "tsundoku", profile: entry.id },
      profileName:
        entry.label.toLowerCase() === entry.site.toLowerCase() ? entry.site : `${entry.label} (${entry.site})`,
      containerName: null,
      containerColor: null,
      isDefaultProfile: false,
    }))
    return [...builtIn, ...STAND_IN_COOKIE_SOURCES]
  },
  listSiteSignIns(): SiteSignIn[] {
    return [...standInSiteSignIns]
  },
  getActiveSiteSignIn(): SiteSignInSessionState | null {
    return standInActiveSiteSession
  },
  startSiteSignIn(params: {
    url: string
    site?: string | null
    label?: string | null
    existingId?: string | null
  }): SiteSignInSessionState {
    const normalizedSite = normalizeStandInSite(params.site ?? params.url) ?? "example.com"
    const cleanUrl = params.url.includes("://") ? params.url.trim() : `https://${normalizedSite}/`
    const label = params.label?.trim() || normalizedSite
    standInActiveSiteSession = {
      sessionId: `standin-session-${Date.now()}`,
      site: normalizedSite,
      label,
      url: cleanUrl,
      windowOpen: true,
      capturedCount: 0,
      existingId: params.existingId ?? null,
    }
    notifyStandInSiteSession()
    return standInActiveSiteSession
  },
  navigateSiteSignIn(url: string): SiteSignInSessionState {
    if (!standInActiveSiteSession) throw new Error("No active sign-in session.")
    const cleanUrl = url.includes("://") ? url.trim() : `https://${url.trim()}`
    standInActiveSiteSession = { ...standInActiveSiteSession, url: cleanUrl }
    notifyStandInSiteSession()
    return standInActiveSiteSession
  },
  finishSiteSignIn(label: string | null): SiteSignIn {
    if (!standInActiveSiteSession) throw new Error("No active sign-in session.")
    const active = standInActiveSiteSession
    const existingIndex = active.existingId
      ? standInSiteSignIns.findIndex((item) => item.id === active.existingId)
      : -1
    const id =
      existingIndex >= 0
        ? standInSiteSignIns[existingIndex].id
        : allocateStandInSiteId(active.site)
    const entry: SiteSignIn = {
      id,
      site: active.site,
      label: label?.trim() || active.label || active.site,
      kind: "builtIn",
      cookieCount: 6,
      domains: [active.site],
      updatedAt: Date.now(),
    }
    if (existingIndex >= 0) standInSiteSignIns[existingIndex] = entry
    else standInSiteSignIns.push(entry)
    standInActiveSiteSession = null
    notifyStandInSiteSession()
    notifyStandInSiteSignIns()
    return entry
  },
  cancelSiteSignIn(): void {
    standInActiveSiteSession = null
    notifyStandInSiteSession()
  },
  importSiteCookies(params: {
    path: string
    site?: string | null
    label?: string | null
    existingId?: string | null
  }): SiteSignIn {
    const inferred =
      normalizeStandInSite(params.site ?? "") ??
      (params.path.toLowerCase().includes("exhentai") ? "exhentai.org" : "imported-site.org")
    const existingIndex = params.existingId
      ? standInSiteSignIns.findIndex((item) => item.id === params.existingId)
      : -1
    const id =
      existingIndex >= 0
        ? standInSiteSignIns[existingIndex].id
        : allocateStandInSiteId(inferred)
    const entry: SiteSignIn = {
      id,
      site: inferred,
      label: params.label?.trim() || (existingIndex >= 0 ? standInSiteSignIns[existingIndex].label : inferred),
      kind: "imported",
      cookieCount: 4,
      domains: [inferred],
      updatedAt: Date.now(),
    }
    if (existingIndex >= 0) standInSiteSignIns[existingIndex] = entry
    else standInSiteSignIns.push(entry)
    notifyStandInSiteSignIns()
    return entry
  },
  renameSiteSignIn(id: string, label: string): SiteSignIn {
    const index = standInSiteSignIns.findIndex((item) => item.id === id)
    if (index < 0) throw new Error("Not found")
    const updated: SiteSignIn = { ...standInSiteSignIns[index], label: label.trim() || standInSiteSignIns[index].site }
    standInSiteSignIns[index] = updated
    notifyStandInSiteSignIns()
    return updated
  },
  removeSiteSignIn(id: string): void {
    const next = standInSiteSignIns.filter((item) => item.id !== id)
    standInSiteSignIns.splice(0, standInSiteSignIns.length, ...next)
    notifyStandInSiteSignIns()
  },
  setPendingCookieSource(id: number, cookieSource: CookieSource | null): void {
    const normalized = normalizeCookieSource(cookieSource)
    let changed = false
    standIns.pendingLinks = standIns.pendingLinks.map((item) => {
      if (item.id !== id) return item
      changed = true
      return { ...item, cookieSource: normalized }
    })
    if (changed) notifyStandInPending()
  },
  setPendingRule(id: number, ruleId: string | null): void {
    standIns.setPendingRules([id], ruleId)
  },
  setPendingRules(ids: number[], ruleId: string | null): void {
    const idSet = new Set(ids)
    const normalized = ruleId?.trim() || null
    let changed = false
    standIns.pendingLinks = standIns.pendingLinks.map((item) => {
      if (!idSet.has(item.id) || item.state === "needsPicking" || item.preview?.inQueue) return item
      changed = true
      return { ...item, ruleId: normalized }
    })
    if (changed) notifyStandInPending()
  },
  setPendingFolder(id: number, folder: string | null): void {
    standIns.setPendingFolders([id], folder)
  },
  setPendingFolders(ids: number[], folder: string | null): void {
    const idSet = new Set(ids)
    const normalized = folder?.trim() || null
    let changed = false
    standIns.pendingLinks = standIns.pendingLinks.map((item) => {
      if (!idSet.has(item.id) || item.state === "needsPicking" || item.preview?.inQueue) return item
      changed = true
      return {
        ...item,
        folder: normalized,
        packageId: normalized !== null ? null : item.packageId,
      }
    })
    if (changed) {
      notifyStandInPending()
      notifyStandInPackages()
    }
  },
  setWatchedCookieSource(id: number, cookieSource: CookieSource | null): void {
    const normalized = normalizeCookieSource(cookieSource)
    const current = watchedStandIns()
    const target = current.find((source) => source.id === id)
    if (!target) throw { kind: "notFound" }
    const duplicate = findWatchedSource(current, target.url, normalized)
    if (duplicate && duplicate.id !== id) {
      throw { kind: "alreadyWatched" }
    }
    standInWatchedSourceOverrides.set(id, normalized)
    const added = standInAddedWatched.find((source) => source.id === id)
    if (added) {
      added.cookieSource = normalized
      added.resolvedCookies = standInAttribution(normalized)
    }
    notifyStandInWatched()
  },
}

/** Replaces leaf stem or folder name inside stand-in Windows paths. */
function renameStandInPath(path: string, newName: string, multiFile: boolean): string {
  const cut = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"))
  const dir = cut >= 0 ? path.slice(0, cut + 1) : ""
  const leaf = cut >= 0 ? path.slice(cut + 1) : path
  if (multiFile) return `${dir}${newName}\\${leaf}`
  const dot = leaf.lastIndexOf(".")
  const ext = dot > 0 ? leaf.slice(dot) : ""
  return `${dir}${newName}${ext}`
}

/** Whether a link is on X, whose accounts count their photos and videos rather than their posts. */
/** The stand-in X account of thousands of posts, which X lists a stretch at a time. */
function isBig(link: string): boolean {
  return link.includes("big")
}

function isOnX(link: string): boolean {
  return /^(https?:\/\/)?(www\.)?(x|twitter)\.com\//.test(link)
}

/** A listing with a downloaded item and a queued one: 60 for a channel or an account, 300 for a playlist, to check a
 * long list. */
/** Watched sources on three sites: a channel with new and skipped videos, a quiet channel, a playlist being checked,
 * an Instagram account whose last check failed and an X account with new posts, one of them found by the account too. */
const standInDisabledSources = new Set<number>()
const standInPinnedSources = new Set<number>()
function isStandInDormant(id: number): boolean {
  const after = standIns.watchedOptions.dormantAfterDays
  return after !== null && !standInWokenSources.has(id) && (STAND_IN_QUIET_DAYS.get(id) ?? 0) >= after
}
const standInWokenSources = new Set<number>()
/** The stand-in sources that found nothing for long, by ID, with the days since. */
const STAND_IN_QUIET_DAYS: ReadonlyMap<number, number> = new Map([[3, 275]])
const STAND_IN_COOKIE_SOURCES: DiscoveredCookieSource[] = [
  {
    source: { browser: "zen", profile: "abc.Default (release)", container: DEFAULT_CONTAINER_STORE_ID },
    profileName: "Default (release)",
    containerName: "No Container",
    containerColor: null,
    isDefaultProfile: true,
  },
  {
    source: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-6" },
    profileName: "Default (release)",
    containerName: "Personal",
    containerColor: "blue",
    isDefaultProfile: true,
  },
  {
    source: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
    profileName: "Default (release)",
    containerName: "R-18",
    containerColor: "pink",
    isDefaultProfile: true,
  },
  {
    source: { browser: "zen", profile: "work", container: DEFAULT_CONTAINER_STORE_ID },
    profileName: "Work",
    containerName: "No Container",
    containerColor: null,
    isDefaultProfile: false,
  },
  {
    source: { browser: "zen", profile: "work", container: "firefox-container-2" },
    profileName: "Work",
    containerName: "Personal",
    containerColor: "blue",
    isDefaultProfile: false,
  },
  {
    source: { browser: "chrome", profile: "Profile 1" },
    profileName: "Work",
    containerName: null,
    containerColor: null,
    isDefaultProfile: true,
  },
]

function standInAttribution(source: CookieSource | null): CookieAttribution {
  const matched = source
    ? findDiscoveredCookieSource(source, STAND_IN_COOKIE_SOURCES)
    : STAND_IN_COOKIE_SOURCES[0]
  if (matched) {
    return {
      source: matched.source,
      profileName: matched.profileName,
      containerName: matched.containerName,
      containerColor: matched.containerColor,
    }
  }
  const fallback = normalizeCookieSource(source) ?? STAND_IN_COOKIE_SOURCES[0].source
  return {
    source: fallback,
    profileName: fallback.profile ?? "Default",
    containerName: fallback.container ?? null,
    containerColor: null,
  }
}

const standInRemovedSources = new Set<number>()
const standInAddedWatched: WatchedSource[] = []
const standInWatchedSourceOverrides = new Map<number, CookieSource | null>()
const standInWatchedScheduleOverrides = new Map<number, SourceScheduleOverride | null>([
  [1, { kind: "auto", cap: { kind: "global" } }],
  [3, { kind: "manual", schedule: { kind: "every", hours: 72 } }],
])
const STAND_IN_POST_GAPS = new Map<number, number>([
  [1, 14 * 86_400],
  [2, 7 * 86_400],
  [5, 2 * 86_400],
])
let nextStandInWatchedId = 100

function resolveStandInFolderTemplate(template: string, video: VideoInfo, presetName: string): string {
  const filled = fillPlaceholders(template, {
    site: video.siteName,
    uploader: video.uploader ?? "Unknown",
    account: video.account ?? video.uploader ?? "Unknown",
    playlist: video.playlist ?? "No Playlist",
    title: video.title || "Untitled",
    id: video.videoId || "Unknown",
    kind: video.post ? "Images" : "Videos",
    source: video.post ? "Posts" : "Video Sites",
    preset: video.post ? "Posts" : presetName,
    year: video.uploadDate?.slice(0, 4) ?? "Unknown",
    month: video.uploadDate?.slice(5, 7) ?? "Unknown",
    date: video.uploadDate ?? "Unknown",
    added: "2026-12-14",
    tags: "No Tags",
    pages: video.post ? String(video.postFiles?.length ?? 1) : "Unknown",
  })
  return /^([a-z]:[\\/]|[\\/]{2})/i.test(filled) ? filled : `${standIns.defaultDownloadFolder}\\${filled}`
}

function watchedStandIns(): WatchedSource[] {
  const toItem = (item: ListedItem, index: number): WatchedItem => ({
    ...item,
    firstSeenAt: Math.floor(Date.now() / 1000) - index * 3600,
    picked: null,
  })
  const channel = listingStandIn("channel")
  const account = listingStandIn("account")
  const now = Math.floor(Date.now() / 1000)
  const sources: Omit<WatchedSource, "scheduleOverride" | "scheduleInfo" | "dormant" | "quietSince">[] = [
    {
      id: 1,
      url: channel.url,
      kind: "channel",
      name: channel.title,
      customName: null,
      siteName: channel.siteName,
      thumbnailUrl: channel.thumbnailUrl,
      picture: null,
      folder: "D:\\Videos\\{uploader}",
      presetId: "best-audio",
      newItemsStart: null,
      unpack: null,
      addedAt: now - 7 * 86_400,
      lastCheckedAt: now - 2 * 3600,
      lastError: null,
      checking: false,
      downloadedCount: 12,
      latestPost: "2026-11-12",
      newItems: channel.items.slice(0, 3).map(toItem),
      lockedItems: [],
      skippedItems: channel.items.slice(5, 7).map(toItem),
      disabled: false,
      pinned: false,
      cookieSource: null,
      resolvedCookies: standInAttribution(null),
    },
    {
      id: 3,
      url: "https://www.youtube.com/@quiet/videos",
      kind: "channel",
      name: "A Quiet Channel",
      customName: null,
      siteName: "youtube.com",
      thumbnailUrl: channel.thumbnailUrl,
      picture: null,
      folder: null,
      presetId: null,
      newItemsStart: null,
      unpack: null,
      addedAt: now - 30 * 86_400,
      lastCheckedAt: now - 3 * 86_400,
      lastError: null,
      checking: false,
      downloadedCount: 4,
      latestPost: "2025-06-02",
      newItems: [],
      lockedItems: [],
      skippedItems: [],
      disabled: false,
      pinned: false,
      cookieSource: null,
      resolvedCookies: null,
    },
    {
      id: 4,
      url: "https://www.youtube.com/playlist?list=PLstandin",
      kind: "playlist",
      name: "A Long Playlist",
      customName: null,
      siteName: "youtube.com",
      thumbnailUrl: channel.thumbnailUrl,
      picture: null,
      folder: null,
      presetId: null,
      newItemsStart: null,
      unpack: null,
      addedAt: now - 10 * 86_400,
      lastCheckedAt: null,
      lastError: null,
      checking: true,
      downloadedCount: 0,
      latestPost: null,
      newItems: [],
      lockedItems: [],
      skippedItems: [],
      disabled: false,
      pinned: false,
      cookieSource: null,
      resolvedCookies: null,
    },
    {
      id: 5,
      url: "https://x.com/someone/media",
      kind: "account",
      name: "Someone on X",
      customName: null,
      siteName: "x.com",
      thumbnailUrl: account.thumbnailUrl,
      picture: null,
      folder: "X\\{account}",
      presetId: null,
      newItemsStart: "ticked",
      unpack: "inPlace",
      addedAt: now - 5 * 86_400,
      lastCheckedAt: now - 20 * 60,
      lastError: null,
      checking: false,
      downloadedCount: 0,
      latestPost: "2026-11-13",
      newItems: [...account.items.slice(0, 4), channel.items[1]].map(toItem),
      lockedItems: [],
      skippedItems: [],
      disabled: false,
      pinned: false,
      cookieSource: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
      resolvedCookies: standInAttribution({
        browser: "zen",
        profile: "abc.Default (release)",
        container: "firefox-container-7",
      }),
    },
    {
      id: 6,
      url: "https://www.fanbox.cc/@creator/posts",
      kind: "account",
      name: "Creator on Fanbox",
      customName: null,
      siteName: "fanbox.cc",
      thumbnailUrl: account.thumbnailUrl,
      picture: null,
      folder: null,
      presetId: null,
      newItemsStart: null,
      unpack: null,
      addedAt: now - 4 * 86_400,
      lastCheckedAt: now - 1800,
      lastError: null,
      checking: false,
      downloadedCount: 1,
      latestPost: "2026-11-11",
      newItems: [
        {
          video: {
            ...account.items[0].video,
            site: "fanbox",
            siteName: "fanbox.cc",
            videoId: "9000",
            url: "https://www.fanbox.cc/@creator/posts/9000",
            title: "Free Fanbox Artwork Pack",
            uploader: "Creator",
            post: null,
            files: { count: 0, bytes: 0 },
            postFiles: [],
            sharedFiles: [],
            fanbox: { fee: 0, locked: false },
          },
          approximateDate: null,
          firstSeenAt: now - 1800,
          lastDownload: null,
          inQueue: false,
          picked: null,
        },
      ],
      lockedItems: [
        {
          video: {
            ...account.items[0].video,
            site: "fanbox",
            siteName: "fanbox.cc",
            videoId: "9001",
            url: "https://www.fanbox.cc/@creator/posts/9001",
            title: "Supporter Illustration Set",
            uploader: "Creator",
            fanbox: { fee: 500, locked: true },
          },
          approximateDate: null,
          firstSeenAt: now - 3600,
          lastDownload: null,
          inQueue: false,
          picked: null,
        },
        {
          video: {
            ...account.items[1].video,
            site: "fanbox",
            siteName: "fanbox.cc",
            videoId: "9002",
            url: "https://www.fanbox.cc/@creator/posts/9002",
            title: "High-Res Archive & PSD",
            uploader: "Creator",
            fanbox: { fee: 1000, locked: true },
          },
          approximateDate: null,
          firstSeenAt: now - 7200,
          lastDownload: null,
          inQueue: false,
          picked: null,
        },
      ],
      skippedItems: [],
      disabled: false,
      pinned: false,
      cookieSource: null,
      resolvedCookies: null,
    },
    {
      id: 2,
      url: "https://www.instagram.com/someaccount/posts/",
      kind: "account",
      name: account.title,
      customName: null,
      siteName: account.siteName,
      thumbnailUrl: account.thumbnailUrl,
      picture: null,
      folder: null,
      presetId: null,
      newItemsStart: null,
      unpack: null,
      addedAt: now - 2 * 86_400,
      lastCheckedAt: now - 600,
      lastError: { kind: "signInRequired", detail: "login required", site: "Instagram", cookies: "notSignedIn" },
      checking: false,
      downloadedCount: 3,
      latestPost: "2026-10-30",
      newItems: [],
      lockedItems: [],
      skippedItems: [],
      disabled: false,
      pinned: false,
      cookieSource: null,
      resolvedCookies: null,
    },
  ]
  return [...sources, ...standInAddedWatched]
    .filter((source) => !standInRemovedSources.has(source.id))
    .map((source) => {
      const override = standInWatchedSourceOverrides.has(source.id)
        ? (standInWatchedSourceOverrides.get(source.id) ?? null)
        : source.cookieSource
      const resolvedCookies = standInWatchedSourceOverrides.has(source.id)
        ? standInAttribution(override)
        : source.resolvedCookies
      const disabled = source.disabled || standInDisabledSources.has(source.id)
      const scheduleOverride = standInWatchedScheduleOverrides.has(source.id)
        ? (standInWatchedScheduleOverrides.get(source.id) ?? null)
        : null
      const effectivelyDisabled =
        disabled || standIns.watchedOptions.disabledSites.includes(source.siteName.trim().toLowerCase())
      return {
        ...source,
        disabled,
        pinned: source.pinned || standInPinnedSources.has(source.id),
        dormant: isStandInDormant(source.id),
        quietSince: now - (STAND_IN_QUIET_DAYS.get(source.id) ?? 1) * 86_400,
        cookieSource: override,
        resolvedCookies,
        scheduleOverride,
        scheduleInfo: computeStandInScheduleInfo(
          standIns.watchedOptions.schedule,
          scheduleOverride,
          source.lastCheckedAt,
          effectivelyDisabled,
          STAND_IN_POST_GAPS.get(source.id) ?? null,
          now,
        ),
      }
    })
}

/** The stand-in's Load More or Load All in progress, which `cancelLoadingMore` stops. */
const loadingMore: { stopped: boolean; timer: ReturnType<typeof setTimeout> | null } = { stopped: false, timer: null }

/** A channel, a playlist or an account: Instagram's, which says how many posts it has, or with `onX` X's, which says
 * how many photos and videos instead: 372, or 28,260 on the `big` one. */
function listingStandIn(
  kind: ListingKind,
  onX = false,
  big = false,
  customCount: number | null = null,
  cookieSource: CookieSource | null = null,
): Listing {
  const posts = kind === "account"
  const count = customCount ?? (kind === "playlist" ? 300 : 50)
  const resolvedCookies = standInAttribution(cookieSource)
  if (posts && onX) {
    const link = big ? "https://x.com/bigaccount/media" : "https://x.com/someone/media"
    const title = big ? "A Big Account on X" : "Someone on X"
    const place = (skip: number) => ({ cursor: null, skip })
    return {
      kind,
      title,
      uploader: null,
      siteName: "x.com",
      url: big ? "https://x.com/bigaccount" : "https://x.com/someone",
      thumbnailUrl: previewStandIn.video.thumbnailUrl,
      total: null,
      mediaTotal: big ? 28_260 : 372,
      pace: { items: 1000, pauseSeconds: 900 },
      newestOnly: true,
      items: Array.from({ length: count }, (_, index) => listedStandIn(kind, index)),
      more: {
        link,
        title,
        read: count,
        cursor: null,
        channelId: null,
        media: { photos: place(40), videos: place(10), handedDownTo: null },
        cookieSource,
      },
      resolvedCookies,
    }
  }
  const title = { channel: "jawed", playlist: "A Long Playlist", account: "Some Account" }[kind]
  const link = posts ? "https://www.instagram.com/someaccount/posts/" : "https://www.youtube.com/@jawed/videos"
  return {
    kind,
    title,
    uploader: kind === "playlist" ? "jawed" : null,
    siteName: posts ? "instagram.com" : "youtube.com",
    url: posts ? "https://www.instagram.com/someaccount/" : link,
    thumbnailUrl: previewStandIn.video.thumbnailUrl,
    total: posts ? Math.max(8634, count) : null,
    mediaTotal: null,
    pace: null,
    newestOnly: kind !== "playlist",
    items: Array.from({ length: count }, (_, index) => listedStandIn(kind, index)),
    more:
      kind === "playlist" && customCount === null
        ? null
        : { link, title, read: count, cursor: null, channelId: posts ? null : "UC4QobU6STFB0P71PMvOGN5A", media: null, cookieSource },
    resolvedCookies,
  }
}

/** A stand-in listing's item at `index` in its order, newest first: the fifth queued; on the account, all but the 3
 * newest of its first 150 posts downloaded, as if the newest were downloaded once before, else every 7th from the
 * third. */
function listedStandIn(kind: ListingKind, index: number): ListedItem {
  const posts = kind === "account"
  const daysAgo = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString().slice(0, 10)
  const base = posts ? postStandIn.video : previewStandIn.video
  return {
    video: {
      ...base,
      videoId: `listed${index}`,
      url: `${base.url}#${index}`,
      title: posts ? `Post number ${index + 1}, with a caption long enough to need cutting short` : `Video number ${index + 1}`,
      thumbnailUrl: posts ? standInPicture(index) : base.thumbnailUrl,
      post: posts ? STAND_IN_POSTS[index % STAND_IN_POSTS.length] : null,
      durationSeconds: posts ? null : 45 + index * 97,
      uploadDate: posts ? daysAgo(index * 3) : null,
    },
    approximateDate: posts ? null : daysAgo(index * 5),
    lastDownload: (posts ? index >= 3 && index < 150 : index % 7 === 2) ? previewStandIn.lastDownload : null,
    inQueue: index === 4,
  }
}

/** What an account's posts hold, in turn: images, a video, an image, both, so the type filter has types to offer. */
const STAND_IN_POSTS = [
  { images: 3, videos: 0, others: 0 },
  { images: 0, videos: 1, others: 0 },
  { images: 1, videos: 0, others: 0 },
  { images: 2, videos: 1, others: 0 },
]

/** The shapes an account's posts come in (square, portrait, a reel's, landscape), as width over height. */
const STAND_IN_SHAPES = [1, 4 / 5, 9 / 16, 1.91, 3 / 4, 4 / 5, 1, 16 / 9]

/** A picture made here, numbered and in one of the shapes posts come in, so Masonry and Gallery can be checked in a
 * browser without the network. */
function standInPicture(index: number): string {
  const ratio = STAND_IN_SHAPES[index % STAND_IN_SHAPES.length]
  const width = 400
  const height = Math.round(width / ratio)
  const hue = (index * 47) % 360
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">` +
    `<stop offset="0" stop-color="hsl(${hue} 55% 62%)"/><stop offset="1" stop-color="hsl(${(hue + 60) % 360} 50% 38%)"/>` +
    `</linearGradient></defs><rect width="100%" height="100%" fill="url(#g)"/>` +
    `<text x="50%" y="50%" font-family="sans-serif" font-size="96" fill="white" text-anchor="middle" dominant-baseline="central">${index + 1}</text></svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

const standInPendingListeners = new Set<(links: PendingLink[]) => void>()
const standInQueueListeners = new Set<(items: QueueItem[]) => void>()
const standInPackageListeners = new Set<(overview: PackagesOverview) => void>()
const standInWatchedListeners = new Set<(sources: WatchedSource[], scheduled: boolean) => void>()

let nextStandInPackageId = 100
let nextStandInPendingId = 500
let nextStandInQueueId = 200
const standInPackagesList: Package[] = [
  {
    id: 1,
    name: "Summer Anime 2026",
    folder: String.raw`C:\Users\You\Downloads\Tsundoku\Summer Anime 2026`,
    baseFolder: String.raw`C:\Users\You\Downloads\Tsundoku`,
    subfolderByName: true,
    createdAt: 1_793_800_000,
    lastUsedAt: 1_793_850_000,
  },
  {
    id: 2,
    name: "Wallpaper Archive",
    folder: String.raw`D:\Media\Wallpaper Archive`,
    baseFolder: String.raw`D:\Media`,
    subfolderByName: true,
    createdAt: 1_793_700_000,
    lastUsedAt: 1_793_820_000,
  },
]

function normalizeStandInFolder(baseFolder: string, name: string, subfolderByName: boolean): { base: string; folder: string } {
  const trimmedName = name.trim()
  if (!trimmedName) throw { kind: "emptyName" }
  const rawBase = baseFolder.trim() || standIns.defaultDownloadFolder
  const base = rawBase.replace(/[\\/]+$/, "").endsWith(":") ? `${rawBase.replace(/[\\/]+$/, "")}\\` : rawBase.replace(/[\\/]+$/, "")
  if (!base) throw { kind: "emptyFolder" }
  if (!subfolderByName) return { base, folder: base }
  const safe = trimmedName.replace(/[<>:"/\\|?*]/g, "_").replace(/^[. ]+|[. ]+$/g, "") || "Package"
  const folder = base.endsWith("\\") ? `${base}${safe}` : `${base}\\${safe}`
  return { base, folder }
}

export function standInPackagesOverview(): PackagesOverview {
  const activeIds = new Set<number>()
  for (const link of standIns.pendingLinks) {
    if (link.packageId !== null) activeIds.add(link.packageId)
  }
  for (const item of standIns.queueItems) {
    if (item.packageId !== null) activeIds.add(item.packageId)
  }
  const sorted = [...standInPackagesList].sort((a, b) => b.lastUsedAt - a.lastUsedAt || b.id - a.id)
  return {
    active: sorted.filter((pkg) => activeIds.has(pkg.id)),
    inactive: sorted.filter((pkg) => !activeIds.has(pkg.id)),
  }
}

function notifyStandInPackages() {
  const overview = standInPackagesOverview()
  for (const listener of standInPackageListeners) listener(overview)
}

function notifyStandInQueue() {
  const snapshot = [...standIns.queueItems]
  for (const listener of standInQueueListeners) listener(snapshot)
}

function notifyStandInPending() {
  const snapshot = [...standIns.pendingLinks]
  for (const listener of standInPendingListeners) listener(snapshot)
}

function notifyStandInWatched() {
  const snapshot = watchedStandIns()
  for (const listener of standInWatchedListeners) listener(snapshot, false)
}

export function subscribeStandInPending(handler: (links: PendingLink[]) => void): () => void {
  standInPendingListeners.add(handler)
  return () => standInPendingListeners.delete(handler)
}

export function subscribeStandInQueue(handler: (items: QueueItem[]) => void): () => void {
  standInQueueListeners.add(handler)
  return () => standInQueueListeners.delete(handler)
}

export function subscribeStandInPackages(handler: (overview: PackagesOverview) => void): () => void {
  standInPackageListeners.add(handler)
  return () => standInPackageListeners.delete(handler)
}

export function subscribeStandInWatched(handler: (sources: WatchedSource[], scheduled: boolean) => void): () => void {
  standInWatchedListeners.add(handler)
  return () => standInWatchedListeners.delete(handler)
}

const standInSiteSignIns: SiteSignIn[] = [
  {
    id: "exhentai.org",
    site: "exhentai.org",
    label: "ExHentai",
    kind: "builtIn",
    cookieCount: 5,
    domains: ["exhentai.org", "e-hentai.org"],
    updatedAt: Date.now() - 2 * 3_600_000,
  },
]
let standInActiveSiteSession: SiteSignInSessionState | null = null
const standInSiteSignInListeners = new Set<(items: SiteSignIn[]) => void>()
const standInSiteSessionListeners = new Set<(session: SiteSignInSessionState | null) => void>()

function notifyStandInSiteSignIns() {
  const snapshot = [...standInSiteSignIns]
  for (const listener of standInSiteSignInListeners) listener(snapshot)
}

function notifyStandInSiteSession() {
  for (const listener of standInSiteSessionListeners) listener(standInActiveSiteSession)
}

export function subscribeStandInSiteSignIns(handler: (items: SiteSignIn[]) => void): () => void {
  standInSiteSignInListeners.add(handler)
  return () => standInSiteSignInListeners.delete(handler)
}

export function subscribeStandInSiteSignInSession(
  handler: (session: SiteSignInSessionState | null) => void,
): () => void {
  standInSiteSessionListeners.add(handler)
  return () => standInSiteSessionListeners.delete(handler)
}

function normalizeStandInSite(raw: string): string | null {
  const trimmed = raw.trim().toLowerCase()
  if (!trimmed) return null
  const withoutScheme = trimmed.includes("://") ? trimmed.split("://", 2)[1] : trimmed
  const host = (withoutScheme.split(/[/?#]/, 1)[0] ?? "").split(":", 1)[0]?.replace(/^www\./, "") ?? ""
  return host.includes(".") ? host : null
}

function allocateStandInSiteId(site: string): string {
  if (!standInSiteSignIns.some((item) => item.id === site)) return site
  let suffix = 2
  while (standInSiteSignIns.some((item) => item.id === `${site}-${suffix}`)) suffix += 1
  return `${site}-${suffix}`
}

export const standInPackageActions = {
  overview: (): PackagesOverview => standInPackagesOverview(),
  create(name: string, baseFolder: string, subfolderByName: boolean, resurrectId: number | null): Package {
    const { base, folder } = normalizeStandInFolder(baseFolder, name, subfolderByName)
    const now = Math.floor(Date.now() / 1000)
    const overview = standInPackagesOverview()
    const target =
      (resurrectId !== null ? overview.inactive.find((pkg) => pkg.id === resurrectId) : null) ??
      overview.inactive.find((pkg) => pkg.name.toLowerCase() === name.trim().toLowerCase()) ??
      null
    if (target) {
      target.name = name.trim()
      target.baseFolder = base
      target.folder = folder
      target.subfolderByName = subfolderByName
      target.lastUsedAt = now
      notifyStandInPackages()
      return { ...target }
    }
    const created: Package = {
      id: nextStandInPackageId++,
      name: name.trim(),
      baseFolder: base,
      folder,
      subfolderByName,
      createdAt: now,
      lastUsedAt: now,
    }
    standInPackagesList.unshift(created)
    notifyStandInPackages()
    return { ...created }
  },
  edit(id: number, name: string, baseFolder: string, subfolderByName: boolean, moveDoneFiles: boolean): PackageEditSummary {
    const pkg = standInPackagesList.find((candidate) => candidate.id === id)
    if (!pkg) throw { kind: "package", error: { kind: "notFound" } }
    const { base, folder } = normalizeStandInFolder(baseFolder, name, subfolderByName)
    const folderChanged = pkg.folder.toLowerCase() !== folder.toLowerCase()
    pkg.name = name.trim()
    pkg.baseFolder = base
    pkg.folder = folder
    pkg.subfolderByName = subfolderByName
    pkg.lastUsedAt = Math.floor(Date.now() / 1000)

    let updatedPending = 0
    for (const link of standIns.pendingLinks) {
      if (link.packageId === id) updatedPending += 1
    }
    let updatedQueue = 0
    let skippedRunning = 0
    let movedDone = 0
    standIns.queueItems = standIns.queueItems.map((item) => {
      if (item.packageId !== id) return item
      const from: QueueItem["folderFrom"] = { kind: "package", id: pkg.id, name: pkg.name }
      if (item.state === "running") {
        if (folderChanged) skippedRunning += 1
        return { ...item, folderFrom: from }
      }
      if (item.state === "done") {
        if (!folderChanged || !moveDoneFiles || !item.result) {
          return { ...item, folderFrom: from }
        }
        const fileName = item.result.filePath.split(/[\\/]/).at(-1) ?? "download.mkv"
        movedDone += 1
        updatedQueue += 1
        return {
          ...item,
          folder: pkg.folder,
          folderFrom: from,
          result: { ...item.result, filePath: `${pkg.folder}\\${fileName}` },
        }
      }
      updatedQueue += 1
      return { ...item, folder: pkg.folder, folderChosen: false, folderFrom: from }
    })
    notifyStandInPending()
    notifyStandInQueue()
    notifyStandInPackages()
    return {
      package: { ...pkg },
      updatedPending,
      updatedQueue,
      skippedRunning,
      movedDone,
      missingDone: 0,
      failedDone: 0,
    }
  },
  dissolve(id: number): void {
    standIns.pendingLinks = standIns.pendingLinks.map((link) =>
      link.packageId === id ? { ...link, packageId: null } : link,
    )
    standIns.queueItems = standIns.queueItems.map((item) => {
      if (item.packageId !== id) return item
      const folder = item.state === "done" || item.state === "running" ? item.folder : standIns.defaultDownloadFolder
      const folderFrom = item.state === "done" || item.state === "running" ? null : { kind: "downloadFolder" as const }
      return { ...item, packageId: null, folder, folderChosen: false, folderFrom }
    })
    notifyStandInPending()
    notifyStandInQueue()
    notifyStandInPackages()
  },
  setPendingPackages(ids: number[], packageId: number | null): number {
    const idSet = new Set(ids)
    const pkg = packageId === null ? null : standInPackagesList.find((candidate) => candidate.id === packageId) ?? null
    if (packageId !== null && !pkg) throw { kind: "package", error: { kind: "notFound" } }
    if (pkg) pkg.lastUsedAt = Math.floor(Date.now() / 1000)
    let count = 0
    standIns.pendingLinks = standIns.pendingLinks.map((link) => {
      if (!idSet.has(link.id) || link.state === "needsPicking" || link.preview?.inQueue) return link
      count += 1
      return {
        ...link,
        packageId,
        folder: packageId === null ? link.folder : null,
      }
    })
    notifyStandInPending()
    notifyStandInPackages()
    return count
  },
  setQueuePackages(ids: number[], packageId: number | null): number {
    const idSet = new Set(ids)
    const pkg = packageId === null ? null : standInPackagesList.find((candidate) => candidate.id === packageId) ?? null
    if (packageId !== null && !pkg) throw { kind: "package", error: { kind: "notFound" } }
    if (pkg) pkg.lastUsedAt = Math.floor(Date.now() / 1000)
    let count = 0
    standIns.queueItems = standIns.queueItems.map((item) => {
      if (!idSet.has(item.id) || item.state === "running") return item
      if (pkg && item.state === "done") return item
      count += 1
      if (pkg) {
        return {
          ...item,
          packageId: pkg.id,
          folder: pkg.folder,
          folderChosen: false,
          folderFrom: { kind: "package", id: pkg.id, name: pkg.name },
        }
      }
      return {
        ...item,
        packageId: null,
        folder: item.state === "done" ? item.folder : standIns.defaultDownloadFolder,
        folderChosen: false,
        folderFrom: item.state === "done" ? null : { kind: "downloadFolder" },
      }
    })
    notifyStandInQueue()
    notifyStandInPackages()
    return count
  },
  addToQueue(
    video: VideoInfo,
    presetId: string,
    overwrite: boolean,
    folder: string | null,
    ruleId: string | null,
    packageId: number | null,
    cookieSource: CookieSource | null = null,
    quality: QualitySelection | null = null,
    clipRange: ClipRange | null = null,
    exactCut = false,
  ): QueueItem {
    const pkg = packageId === null ? null : standInPackagesList.find((candidate) => candidate.id === packageId) ?? null
    const basePreset = standIns.presetsOverview.presets.find((candidate) => candidate.id === presetId) ?? presetStandIns[0]
    const preset: Preset = quality
      ? {
          ...basePreset,
          id: `custom-pick:${quality.formatSelector}`,
          name: quality.summary || basePreset.name,
          output:
            quality.mode === "audio" || (quality.container === null && quality.audioFormat !== null)
              ? { kind: "audio", format: quality.audioFormat ?? "original" }
              : { kind: "video", maxHeight: quality.height, container: quality.container ?? "mkv" },
          embedSubtitles: quality.embedSubtitles,
          subtitleLanguages: quality.subtitleLanguages || basePreset.subtitleLanguages,
          formatSelector: quality.formatSelector,
        }
      : basePreset
    const resolvedFolder = folder ?? pkg?.folder ?? standIns.destination(video, ruleId).folder
    const effectiveClip = clipRange ?? quality?.clipRange ?? undefined
    const effectiveExact = Boolean(effectiveClip && (exactCut || quality?.exactCut))
    const item = queueStandIn(nextStandInQueueId++, "waiting", video.title, {
      video,
      preset,
      overwrite,
      ruleId,
      folder: resolvedFolder,
      folderChosen: Boolean(folder),
      folderFrom: folder ? null : pkg ? { kind: "package", id: pkg.id, name: pkg.name } : { kind: "downloadFolder" },
      packageId: folder ? null : pkg ? pkg.id : null,
      cookieSource,
      clipRange: effectiveClip,
      exactCut: effectiveExact,
    })
    standIns.queueItems = [...standIns.queueItems, item]
    notifyStandInQueue()
    notifyStandInPackages()
    return item
  },
  startPendingLinkWithQuality(id: number, presetId: string, quality: QualitySelection): void {
    const target = standIns.pendingLinks.find((item) => item.id === id)
    if (target?.preview?.video) {
      standInPackageActions.addToQueue(
        target.preview.video,
        presetId,
        false,
        target.folder,
        target.ruleId,
        target.packageId,
        target.cookieSource,
        quality,
      )
    }
    standIns.pendingLinks = standIns.pendingLinks.filter((item) => item.id !== id)
    notifyStandInPending()
  },
  addManyToQueue(
    picks: { video: VideoInfo; presetId: string | null; overwrite: boolean; folder?: string | null; quality?: QualitySelection }[],
    source: QueueSource | null,
    packageId: number | null,
  ): number {
    const pkg = packageId === null ? null : standInPackagesList.find((candidate) => candidate.id === packageId) ?? null
    const watched = source ? findWatchedSource(watchedStandIns(), source.url, source.cookieSource) : null
    for (const pick of picks) {
      const takesPreset = !pick.video.post && !pick.video.files
      const effectivePresetId = takesPreset ? (pick.presetId ?? watched?.presetId ?? null) : pick.presetId
      const basePreset = effectivePresetId
        ? (standIns.presetsOverview.presets.find((c) => c.id === effectivePresetId) ?? presetStandIns[0])
        : null
      const preset: Preset | null =
        basePreset && pick.quality && takesPreset
          ? {
              ...basePreset,
              id: `custom-pick:${pick.quality.formatSelector}`,
              name: pick.quality.summary || basePreset.name,
              output:
                pick.quality.mode === "audio" || (pick.quality.container === null && pick.quality.audioFormat !== null)
                  ? { kind: "audio", format: pick.quality.audioFormat ?? "original" }
                  : { kind: "video", maxHeight: pick.quality.height, container: pick.quality.container ?? "mkv" },
              embedSubtitles: pick.quality.embedSubtitles,
              subtitleLanguages: pick.quality.subtitleLanguages || basePreset.subtitleLanguages,
              formatSelector: pick.quality.formatSelector,
            }
          : basePreset
      const watchedFolder =
        !pick.folder && !pkg && watched?.folder
          ? resolveStandInFolderTemplate(watched.folder, pick.video, preset?.name ?? "Best Video")
          : null
      const resolvedFolder = pick.folder ?? watchedFolder ?? pkg?.folder ?? standIns.destination(pick.video).folder
      standIns.queueItems = [
        ...standIns.queueItems,
        queueStandIn(nextStandInQueueId++, "waiting", pick.video.title, {
          video: pick.video,
          preset,
          source,
          folder: resolvedFolder,
          folderChosen: Boolean(pick.folder || watchedFolder),
          folderFrom:
            pick.folder || watchedFolder
              ? null
              : pkg
                ? { kind: "package", id: pkg.id, name: pkg.name }
                : { kind: "downloadFolder" },
          packageId: pick.folder || watchedFolder ? null : pkg ? pkg.id : null,
          cookieSource: source?.cookieSource ?? null,
        }),
      ]
    }
    notifyStandInQueue()
    notifyStandInPackages()
    return picks.length
  },
}

/** Browser-only helpers generating large datasets for virtualization testing (`?pending=N`, `?queue=N`, etc.). */
export function manyPendingStandIns(count: number): PendingLink[] {
  const base = standIns.pendingLinks
  const result: PendingLink[] = base.slice(0, Math.min(count, base.length))
  for (let index = result.length; index < count; index += 1) {
    const id = 1000 + index
    const mod = index % 4
    const site = mod === 0 ? "youtube" : mod === 1 ? "instagram" : mod === 2 ? "pixiv" : "vimeo"
    const siteName =
      mod === 0 ? "youtube.com" : mod === 1 ? "instagram.com" : mod === 2 ? "pixiv.net" : "vimeo.com"
    const isPost = mod === 1 || mod === 2
    const url =
      mod === 1
        ? `https://www.instagram.com/p/Batch${id}/`
        : mod === 2
          ? `https://www.pixiv.net/artworks/${100000 + index}`
          : mod === 3
            ? `https://vimeo.com/${900000 + index}`
            : `https://www.youtube.com/watch?v=batch_${id}`
    const state = index % 17 === 0 ? "failed" : index % 23 === 0 ? "needsPassword" : index % 19 === 0 ? "waiting" : "ready"
    const video: VideoInfo = {
      ...previewStandIn.video,
      site,
      siteName,
      videoId: `batch_${id}`,
      url,
      title: `Pending Item ${index + 1}`,
      uploader: mod === 1 ? "Instagram" : mod === 2 ? "Pixiv Artist" : mod === 3 ? "Vimeo Creator" : "jawed",
      post: isPost ? { images: 2, videos: 0, others: 0 } : null,
      files: null,
      postFiles:
        index % 10 === 0 && isPost
          ? [1, 2].map((number) => ({
              number,
              video: false,
              thumbnailUrl: standInPicture(index + number),
              picked: true,
            }))
          : undefined,
      thumbnailUrl: isPost ? standInPicture(index) : previewStandIn.video.thumbnailUrl,
    }
    result.push(
      pendingStandIn(id, url, {
        state,
        preview:
          state === "ready"
            ? {
                video,
                lastDownload: index % 9 === 0 ? historyStandIns[0].lastDownload : null,
                inQueue: false,
                missingJsRuntime: false,
                mirrors: [],
              }
            : null,
        error:
          state === "failed"
            ? { kind: "unavailable", detail: `[${site}] ${id}: Unavailable` }
            : state === "needsPassword"
              ? { kind: "passwordNeeded", wrong: false, tried: 0 }
              : null,
      }),
    )
  }
  return result
}

export function manyQueueStandIns(count: number): QueueItem[] {
  const base = standIns.queueItems
  const result: QueueItem[] = base.slice(0, Math.min(count, base.length))
  const states: QueueItem["state"][] = ["waiting", "running", "stopped", "failed", "done"]
  for (let index = result.length; index < count; index += 1) {
    const id = 1000 + index
    const state = states[index % states.length]
    const bundledSource = index < 40 ? channelSourceStandIn : index < 48 ? accountSourceStandIn : null
    result.push(
      queueStandIn(id, state, `Queued Download ${index + 1}`, {
        source: bundledSource,
        progress:
          state === "running"
            ? {
                stage: "downloadingVideo",
                fraction: 0.35,
                downloadedBytes: 35_000_000,
                totalBytes: 100_000_000,
                speed: 2_500_000,
                eta: 26,
              }
            : null,
        result: state === "done" ? finishedStandIn(id) : null,
        error:
          state === "failed"
            ? { kind: "ytDlp", error: { kind: "network", detail: "Connection reset by peer" } }
            : null,
      }),
    )
  }
  return result
}

export function manyTorrentStandIns(count: number): Torrent[] {
  const base = standIns.torrents
  const result: Torrent[] = base.slice(0, Math.min(count, base.length))
  const states: Torrent["state"][] = ["downloading", "seeding", "stopped", "finished", "ready", "needsAttention"]
  for (let index = result.length; index < count; index += 1) {
    const id = 1000 + index
    const hash = id.toString(16).padStart(40, "a")
    if (index === base.length) {
      const files: [string, number][] = Array.from({ length: 250 }, (_, fileIndex) => [
        `Set ${Math.floor(fileIndex / 125) + 1}/Photo ${String(fileIndex + 1).padStart(3, "0")}.jpg`,
        2_000_000 + fileIndex * 10_000,
      ])
      result.push(
        torrentStandIn(id, hash, {
          link: magnetStandIn(hash, "Large Multi-Folder Archive"),
          name: "Large Multi-Folder Archive",
          state: "ready",
          video: torrentVideoStandIn(hash, "Large Multi-Folder Archive", files),
          destination: { folder: TORRENTS_FOLDER, source: { kind: "rule", number: 1 } },
        }),
      )
      continue
    }
    const state = states[index % states.length]
    const name = `Torrent Release ${index + 1}.mkv`
    result.push(
      startedTorrentStandIn(id, hash, name, 1_500_000_000 + index * 1_000_000, {
        state,
        destination: {
          folder: index % 2 === 0 ? TORRENTS_FOLDER : String.raw`D:\Torrents\Archive`,
          source: { kind: "rule", number: 1 },
        },
        progress: torrentProgressStandIn(
          id,
          state === "finished" || state === "seeding" ? 1_500_000_000 : 500_000_000,
          1_500_000_000,
          {
            downloadSpeed: state === "downloading" ? 4_200_000 : 0,
            uploadSpeed: state === "seeding" ? 900_000 : 0,
            peers: state === "downloading" ? 14 : 0,
            seeds: state === "downloading" ? 8 : 0,
            secondsLeft: state === "downloading" ? 180 : null,
          },
        ),
        finishedAt: state === "finished" || state === "seeding" ? Math.floor(Date.now() / 1000) - index * 60 : null,
        problem:
          state === "needsAttention"
            ? {
                kind: "trackerRefused",
                tracker: "https://torrent.example.org/announce",
                message: "Tracker timeout",
              }
            : null,
      }),
    )
  }
  return result
}

export function manyDownloadFilesStandIns(count: number): HistoryFile[] {
  return Array.from({ length: count }, (_, position) => ({
    position,
    path: ["C:", "Users", "You", "Pictures", "Instagram", `batch_${String(position + 1).padStart(4, "0")}.jpg`].join(
      "\\",
    ),
    size: 500_000 + (position % 20) * 100_000,
    exists: position % 15 !== 0,
  }))
}

export function manySupportedSitesStandIn(extraCount: number): SupportedSites {
  const extra = Array.from({ length: extraCount }, (_, index) => ({
    name: `site-${String(index + 1).padStart(4, "0")}.example`,
    signedIn: null,
  }))
  return {
    ...standIns.supportedSites,
    sites: [...standIns.supportedSites.sites, ...extra],
  }
}

function parseStandInSize(raw: string): number | null {
  const match = /^\s*(\d+(?:\.\d+)?)\s*(k|kb|kib|m|mb|mib|g|gb|gib)?\s*$/i.exec(raw)
  if (!match) return null
  const amount = Number(match[1])
  if (!Number.isFinite(amount)) return null
  const unit = (match[2] ?? "").toLowerCase()
  const multiplier = unit.startsWith("g")
    ? 1 << 30
    : unit.startsWith("m")
      ? 1 << 20
      : unit.startsWith("k")
        ? 1 << 10
        : 1
  return amount * multiplier
}

function matchesStandInCondition(
  condition: RuleCondition,
  video: VideoInfo,
  extraLinks: readonly string[] = [],
): boolean {
  const values = condition.value
    .split("\n")
    .map((part) => part.trim())
    .filter(Boolean)
  if (values.length === 0) return false
  if (condition.field === "size") {
    const limit = parseStandInSize(condition.value)
    const bytes = video.files?.bytes ?? 0
    if (limit === null) return false
    return condition.operator === "over" ? bytes > limit : bytes < limit
  }
  const source = video.direct?.fromBrowser
    ? "browser"
    : video.site === "torrent"
      ? "torrent"
      : video.files
        ? "filehost"
        : video.post
          ? "post"
          : "media"
  const kind = video.post ? "images" : video.files ? "files" : "videos"
  const subjects: string[] =
    condition.field === "site"
      ? [video.site, video.siteName]
      : condition.field === "title"
        ? [video.title]
        : condition.field === "link"
          ? [video.url, ...extraLinks]
          : condition.field === "page"
            ? video.direct?.page
              ? [video.direct.page]
              : []
            : condition.field === "tracker"
              ? (video.trackers ?? [])
              : condition.field === "source"
                ? [source]
                : condition.field === "kind"
                  ? [kind]
                  : []
  const matchesOne = (needle: string) => {
    const fold = (text: string) => (condition.caseSensitive ? text : text.toLowerCase())
    if (condition.operator === "matches" || condition.operator === "doesNotMatch") {
      try {
        const pattern = new RegExp(needle, condition.caseSensitive ? "" : "i")
        return subjects.some((item) => pattern.test(item))
      } catch {
        return false
      }
    }
    const target = fold(needle)
    if (condition.operator === "is" || condition.operator === "isNot") {
      return subjects.some((item) => fold(item) === target)
    }
    return subjects.some((item) => fold(item).includes(target))
  }
  const positive = values.some(matchesOne)
  const negated =
    condition.operator === "isNot" || condition.operator === "doesNotContain" || condition.operator === "doesNotMatch"
  return negated ? !positive : positive
}

function matchesStandInConditions(
  conditions: readonly RuleCondition[],
  video: VideoInfo,
  extraLinks: readonly string[] = [],
): boolean {
  let group = true
  for (let i = 0; i < conditions.length; i++) {
    if (i === 0 || conditions[i].join === "all") {
      if (!group) return false
      group = false
    }
    group = group || matchesStandInCondition(conditions[i], video, extraLinks)
  }
  return group
}

function svgDataUrl(body: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">${body}</svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

const STAND_IN_SITE_ICONS: Record<string, string> = {
  "github.com": svgDataUrl(
    `<path fill="#1f2328" fill-rule="evenodd" d="M16 3C8.8 3 3 8.8 3 16c0 5.7 3.7 10.6 8.9 12.3.6.1.9-.3.9-.6v-2.2c-3.6.8-4.4-1.5-4.4-1.5-.6-1.5-1.5-1.9-1.5-1.9-1.2-.8.1-.8.1-.8 1.3.1 2 1.4 2 1.4 1.2 2 3.1 1.4 3.8 1.1.1-.8.5-1.4.8-1.7-2.9-.3-5.9-1.4-5.9-6.4 0-1.4.5-2.6 1.3-3.5-.1-.3-.6-1.6.1-3.4 0 0 1.1-.3 3.6 1.3 1-.3 2.2-.4 3.3-.4s2.3.1 3.3.4c2.5-1.7 3.6-1.3 3.6-1.3.7 1.8.2 3.1.1 3.4.8.9 1.3 2.1 1.3 3.5 0 5-3 6.1-5.9 6.4.5.4.9 1.2.9 2.4v3.6c0 .4.2.8.9.6C25.3 26.6 29 21.7 29 16 29 8.8 23.2 3 16 3Z"/>`,
  ),
  "x.com": svgDataUrl(
    `<path fill="#000000" d="M5 4h5.6l6.7 9.5L25.4 4H28l-9.5 11.1L29 28h-5.6l-7.2-10.2L7.5 28H4.9l10.2-11.9L5 4Zm4.2 2.2 13.7 19.6h2.2L11.4 6.2H9.2Z"/>`,
  ),
  "twitter.com": svgDataUrl(
    `<path fill="#000000" d="M5 4h5.6l6.7 9.5L25.4 4H28l-9.5 11.1L29 28h-5.6l-7.2-10.2L7.5 28H4.9l10.2-11.9L5 4Zm4.2 2.2 13.7 19.6h2.2L11.4 6.2H9.2Z"/>`,
  ),
  "1fichier.com": svgDataUrl(
    `<path fill="#0a2463" d="M16 3 6 7.5v8.2c0 6.4 4.3 12 10 13.8 5.7-1.8 10-7.4 10-13.8V7.5L16 3Z"/>`,
  ),
  "gofile.io": svgDataUrl(
    `<path fill="#fde047" d="M4 9.5A2.5 2.5 0 0 1 6.5 7h6l2.5 3h10.5A2.5 2.5 0 0 1 28 12.5v11A2.5 2.5 0 0 1 25.5 26h-19A2.5 2.5 0 0 1 4 23.5v-14Z"/>`,
  ),
  "mediafire.com": svgDataUrl(
    `<rect width="32" height="32" rx="6" fill="#0c2e8a"/><text x="16" y="17.5" fill="#ffffff" font-family="system-ui,sans-serif" font-size="14" font-weight="700" text-anchor="middle" dominant-baseline="middle">MF</text>`,
  ),
  "mega.nz": svgDataUrl(
    `<circle cx="16" cy="16" r="15" fill="#d9272e"/><text x="16" y="17" fill="#ffffff" font-family="system-ui,sans-serif" font-size="16" font-weight="700" text-anchor="middle" dominant-baseline="middle">M</text>`,
  ),
  "torrent.example.org": svgDataUrl(
    `<path fill="#5c0d11" d="M2 5h10v4H6v5h5v4H6v5h6v4H2V5Zm12 9h4v4h-4v-4Zm6-9h4v9h4V5h4v22h-4v-9h-4v9h-4V5Z"/>`,
  ),
}

/** Representative inline SVG favicons used in browser preview mode so site-icon contrast handling runs live. */
export function standInSiteIconUrl(host: string): string | null {
  const normalized = host.toLowerCase().replace(/^www\./, "")
  return STAND_IN_SITE_ICONS[normalized] ?? null
}
