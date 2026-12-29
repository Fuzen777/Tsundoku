import type { ItemGroup } from "./arrange"
import type { CookieSource } from "./bindings/CookieSource"
import type { HistoryQuery } from "./bindings/HistoryQuery"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { NewItemsStart } from "./bindings/NewItemsStart"
import type { WatchedArrangement } from "./bindings/WatchedArrangement"
import type { WatchedItem } from "./bindings/WatchedItem"
import type { WatchedLayout } from "./bindings/WatchedLayout"
import type { WatchedShow } from "./bindings/WatchedShow"
import type { WatchedSort } from "./bindings/WatchedSort"
import type { WatchedSource } from "./bindings/WatchedSource"
import type { VideoInfo } from "./bindings/VideoInfo"
import { normalizeCookieSource, sameCookieSource } from "./cookieSources"
import type { MenuItem } from "./components/Menu"
import { itemKey } from "./listingPicker"
import { strings } from "./strings"

/*
  How the Watched view lays out its sources: sorted and grouped as its toolbar says (WatchedArrangement, saved in
  settings.json), with the sources whose last check failed above the rest, and every source's new items in one list for
  All New Items.
*/

/** The arrangement until the saved one is read: a card each, grouped by site, the ones with the most new items first. */
export const DEFAULT_WATCHED_ARRANGEMENT: WatchedArrangement = {
  show: "sources",
  group: "site",
  sort: "mostNew",
  descending: true,
  layout: "cards",
  showLatestDownloads: true,
  showDetails: true,
  showExtraActions: true,
  onlyWithNew: false,
}

/** The source layouts in the order the toolbar lists them. */
export const WATCHED_LAYOUTS: readonly WatchedLayout[] = ["cards", "compact"]

export type WatchedDisplayFlags = Pick<
  WatchedArrangement,
  "showLatestDownloads" | "showDetails" | "showExtraActions"
>

export type WatchedDisplayPreset = "everyday" | "inspect"

/** Quick Display popover presets: Everyday trims visual clutter; Inspect reveals every detail and row action. */
export const WATCHED_DISPLAY_PRESETS: Record<WatchedDisplayPreset, WatchedDisplayFlags> = {
  everyday: {
    showLatestDownloads: false,
    showDetails: false,
    showExtraActions: false,
  },
  inspect: {
    showLatestDownloads: true,
    showDetails: true,
    showExtraActions: true,
  },
}

/** The matching preset name when display flags match one exactly, or `null` when customized. */
export function activeDisplayPreset(flags: WatchedDisplayFlags): WatchedDisplayPreset | null {
  if (flags.showLatestDownloads && flags.showDetails && flags.showExtraActions) return "inspect"
  if (!flags.showLatestDownloads && !flags.showDetails && !flags.showExtraActions) return "everyday"
  return null
}

/** How many optional source elements are currently turned off. */
export function hiddenDisplayCount(flags: WatchedDisplayFlags): number {
  return (
    Number(!flags.showLatestDownloads) + Number(!flags.showDetails) + Number(!flags.showExtraActions)
  )
}

/** Whether a source stays visible under **Only With New**: new items, active errors, or in-progress checks. */
export function matchesOnlyWithNew(
  source: Pick<WatchedSource, "newItems" | "lastError" | "checking">,
): boolean {
  return source.newItems.length > 0 || source.lastError !== null || source.checking
}

/** Filters sources by the toolbar's **Only With New** toggle. */
export function filterSources(
  sources: readonly WatchedSource[],
  arrangement: Pick<WatchedArrangement, "onlyWithNew">,
): WatchedSource[] {
  return arrangement.onlyWithNew ? sources.filter(matchesOnlyWithNew) : [...sources]
}

/** The sorts in the order the toolbar lists them. */
export const WATCHED_SORTS: readonly WatchedSort[] = ["mostNew", "name", "lastChecked", "latestPost", "added"]

/** The Dormant group's key: folded to start with (`DORMANT_HEADER_KEY` in the core). */
export const DORMANT_GROUP = "dormant"

/** The sources grouped and sorted, and whether the groups get headings. */
export interface ArrangedSources {
  groups: ItemGroup<WatchedSource>[]
  /** Off when there's one group of everything: ungrouped, with no failed check. */
  headings: boolean
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" })

/** The name shown for a watched source: its custom name if set, else the site's name. */
export function sourceName(source: Pick<WatchedSource, "name" | "customName">): string {
  return source.customName ?? source.name
}

/** Normalized site key used for grouping and independent site-level disabling. */
export function siteKey(siteName: string): string {
  return siteName.trim().toLowerCase()
}

/** Finds the watched source matching a listing's `(url, cookieSource)` pair using normalized cookie sources. */
export function findWatchedSource<T extends Pick<WatchedSource, "url" | "cookieSource">>(
  sources: readonly T[],
  url: string,
  cookieSource: CookieSource | null | undefined,
): T | null {
  const normalizedSource = normalizeCookieSource(cookieSource)
  return (
    sources.find((source) => source.url === url && sameCookieSource(source.cookieSource, normalizedSource)) ?? null
  )
}

/** Whether `siteName` is disabled at the site level. */
export function isSiteDisabled(siteName: string, disabledSites: readonly string[] = []): boolean {
  const key = siteKey(siteName)
  return key !== "" && disabledSites.some((site) => siteKey(site) === key)
}

/** Whether a source is disabled either individually or by its site toggle. */
export function isSourceEffectivelyDisabled(
  source: Pick<WatchedSource, "disabled" | "siteName">,
  disabledSites: readonly string[] = [],
): boolean {
  return source.disabled || isSiteDisabled(source.siteName, disabledSites)
}

export type DisableStatus = "active" | "source" | "site" | "both"

/** Distinguishes active sources from source-disabled, site-disabled, or both-disabled sources. */
export function sourceDisableStatus(
  source: Pick<WatchedSource, "disabled" | "siteName">,
  disabledSites: readonly string[] = [],
): DisableStatus {
  const siteOff = isSiteDisabled(source.siteName, disabledSites)
  if (source.disabled && siteOff) return "both"
  if (source.disabled) return "source"
  if (siteOff) return "site"
  return "active"
}

/** Unique watched site display names sorted naturally for the toolbar Sites checklist. */
export function watchedSites(sources: readonly Pick<WatchedSource, "siteName">[]): string[] {
  const byKey = new Map<string, string>()
  for (const source of sources) {
    const key = siteKey(source.siteName)
    if (key && !byKey.has(key)) byKey.set(key, source.siteName)
  }
  return [...byKey.values()].sort(collator.compare)
}

/** Whether a source is in the Dormant group: it found nothing for long, and isn't disabled, which comes first. */
export function isDormant(source: WatchedSource, disabledSites: readonly string[] = []): boolean {
  return source.dormant && !isSourceEffectivelyDisabled(source, disabledSites)
}

/** Whether a source's last check failed: dormant ones keep errors on their card too, and disabled sources keep errors on their card rather than Needs Attention. */
export function needsAttention(source: WatchedSource, disabledSites: readonly string[] = []): boolean {
  return !isSourceEffectivelyDisabled(source, disabledSites) && !source.dormant && source.lastError !== null
}

/**
 * Sorts the sources, then groups them: Needs Attention first for active failed checks, then active Pinned sources
 * across sites, then active sites (or Sources / Other Sources when ungrouped), with dormant sources, disabled sites and
 * individually disabled sources placed cleanly at the bottom.
 */
export function arrangeSources(
  sources: readonly WatchedSource[],
  arrangement: WatchedArrangement,
  disabledSites: readonly string[] = [],
): ArrangedSources {
  const filtered = filterSources(sources, arrangement)
  const sorted = sortSources(filtered, arrangement.sort, arrangement.descending)
  const failed = sorted.filter((source) => needsAttention(source, disabledSites))
  const active = sorted.filter(
    (source) =>
      !isSourceEffectivelyDisabled(source, disabledSites) && !source.dormant && source.lastError === null,
  )
  const pinned = active.filter((source) => source.pinned)
  const enabled = active.filter((source) => !source.pinned)
  const dormant = sorted.filter((source) => isDormant(source, disabledSites))
  const dormantGroups: ItemGroup<WatchedSource>[] =
    dormant.length > 0
      ? [{ key: DORMANT_GROUP, label: strings.watched.dormantGroup, rank: 1, items: dormant }]
      : []
  const disabledAll = sorted.filter((source) => isSourceEffectivelyDisabled(source, disabledSites))
  const groups: ItemGroup<WatchedSource>[] = []
  if (failed.length > 0) {
    groups.push({ key: "attention", label: strings.watched.needsAttention, rank: -2, items: failed })
  }
  if (pinned.length > 0) {
    groups.push({ key: "pinned", label: strings.watched.pinnedGroup, rank: -1, items: pinned })
  }
  if (arrangement.group === "site") {
    const bySite = new Map<string, ItemGroup<WatchedSource>>()
    for (const source of enabled) {
      const key = `site:${siteKey(source.siteName)}`
      const group = bySite.get(key)
      if (group) group.items.push(source)
      else bySite.set(key, { key, label: source.siteName, rank: 0, items: [source] })
    }
    groups.push(...[...bySite.values()].sort((first, second) => collator.compare(first.label, second.label)))
    groups.push(...dormantGroups)

    const disabledSiteGroups = new Map<string, ItemGroup<WatchedSource>>()
    const individuallyDisabled: WatchedSource[] = []
    for (const source of disabledAll) {
      if (isSiteDisabled(source.siteName, disabledSites)) {
        const key = `disabled-site:${siteKey(source.siteName)}`
        const group = disabledSiteGroups.get(key)
        if (group) group.items.push(source)
        else disabledSiteGroups.set(key, { key, label: source.siteName, rank: 1, items: [source] })
      } else {
        individuallyDisabled.push(source)
      }
    }
    groups.push(...[...disabledSiteGroups.values()].sort((first, second) => collator.compare(first.label, second.label)))
    if (individuallyDisabled.length > 0) {
      groups.push({
        key: "disabled",
        label: strings.watched.disabledGroup,
        rank: 2,
        items: individuallyDisabled,
      })
    }
  } else {
    if (enabled.length > 0) {
      groups.push({
        key: "others",
        label:
          failed.length > 0 || pinned.length > 0
            ? strings.watched.otherSources
            : disabledAll.length > 0 || dormant.length > 0
              ? strings.watched.activeSources
              : "",
        rank: 0,
        items: enabled,
      })
    }
    groups.push(...dormantGroups)
    if (disabledAll.length > 0) {
      groups.push({
        key: "disabled",
        label: strings.watched.disabledGroup,
        rank: 2,
        items: disabledAll,
      })
    }
  }
  return {
    groups,
    headings:
      arrangement.group === "site" ||
      failed.length > 0 ||
      pinned.length > 0 ||
      dormant.length > 0 ||
      disabledAll.length > 0,
  }
}

/**
 * The sources in the sort's order. A value a source doesn't have (never checked, no dates) comes last whichever the
 * direction, and ties go by name, then by when it was watched, A and the earliest first.
 */
export function sortSources(sources: readonly WatchedSource[], sort: WatchedSort, descending: boolean): WatchedSource[] {
  const direction = descending ? -1 : 1
  return [...sources].sort((first, second) => {
    const firstValue = sortValue(first, sort)
    const secondValue = sortValue(second, sort)
    if (firstValue === null || secondValue === null) {
      if (firstValue !== secondValue) return firstValue === null ? 1 : -1
    } else {
      const order =
        typeof firstValue === "number" && typeof secondValue === "number"
          ? firstValue - secondValue
          : collator.compare(String(firstValue), String(secondValue))
      if (order !== 0) return order * direction
    }
    return (
      collator.compare(sourceName(first), sourceName(second)) ||
      first.addedAt - second.addedAt ||
      first.id - second.id
    )
  })
}

function sortValue(source: WatchedSource, sort: WatchedSort): string | number | null {
  switch (sort) {
    case "mostNew":
      return source.newItems.length
    case "name":
      return sourceName(source)
    case "lastChecked":
      return source.lastCheckedAt
    case "latestPost":
      return source.latestPost
    case "added":
      return source.addedAt
  }
}

/** New Items Start's choices, in the order offered. */
export const NEW_ITEMS_STARTS: readonly NewItemsStart[] = ["unticked", "ticked"]

/** Whether what a check found on a source starts ticked: its own choice, else Settings → Watched's (`fallback`, Unticked
 * until it's read). An item downloaded before never does. */
export function newItemStartsTicked(
  item: WatchedItem,
  source: Pick<WatchedSource, "newItemsStart">,
  fallback: NewItemsStart | undefined,
): boolean {
  return !item.lastDownload && (source.newItemsStart ?? fallback ?? "unticked") === "ticked"
}

/** A new item in All New Items, with the source that found it. */
export interface SourcedItem extends WatchedItem {
  sourceId: number
  /** The source's name, with its site when another source has the same name ("NASA on x.com"). */
  sourceName: string
}

/**
 * Every source's new items in one list, the latest posted first (an item without a date by when a check found it). An
 * item two sources found shows once, as the first source watched has it, which is the one Download Selected queues it
 * from.
 */
export function allNewItems(
  sources: readonly WatchedSource[],
  disabledSites: readonly string[] = [],
): SourcedItem[] {
  return sourcedItems(
    sources.filter((source) => !isSourceEffectivelyDisabled(source, disabledSites)),
    (source) => source.newItems,
  )
}

/**
 * What Check All checks: every source that isn't dormant or disabled (nor its site), in the order Sources shows them whatever
 * Only With New hides, since sources on one site are checked one after the other in that order.
 */
export function checkAllSources(
  sources: readonly WatchedSource[],
  arrangement: WatchedArrangement,
  disabledSites: readonly string[] = [],
): WatchedSource[] {
  return arrangeSources(sources, { ...arrangement, onlyWithNew: false }, disabledSites)
    .groups.flatMap((group) => group.items)
    .filter((source) => !source.dormant && !isSourceEffectivelyDisabled(source, disabledSites))
}

/** Whether Check All has nothing to start: no source to check, or every one already checking. */
export function checkAllIdle(toCheck: readonly WatchedSource[]): boolean {
  return toCheck.length === 0 || toCheck.every((source) => source.checking)
}

export type EmptyAllNewAction = "stay" | "sources" | "leave"

/**
 * What Feeds does when All New Items has no unlocked new items:
 * - `"sources"`: Feeds opened while All New Items was already empty (`previousWaiting === null`) — land on Sources.
 * - `"leave"`: All New Items drained from `> 0` to `0` while open (downloaded, skipped, its source unfollowed or
 *   disabled) — reset Feeds back to Sources and navigate to the next actionable tab (`allNewClearedTarget`).
 * - `"stay"`: items remain, Sources is open, or the user clicked All New Items by hand while empty.
 */
export function emptyAllNewAction(
  show: WatchedShow,
  waiting: number,
  previousWaiting: number | null,
): EmptyAllNewAction {
  if (show !== "allNew" || waiting > 0) return "stay"
  if (previousWaiting === null) return "sources"
  if (previousWaiting > 0) return "leave"
  return "stay"
}

/**
 * Every enabled source's locked items (Requires Subscription) in one list, the latest posted first, each once from the
 * first enabled source watched that holds it.
 */
export function allLockedItems(
  sources: readonly WatchedSource[],
  disabledSites: readonly string[] = [],
): SourcedItem[] {
  return sourcedItems(
    sources.filter((source) => !isSourceEffectivelyDisabled(source, disabledSites)),
    (source) => source.lockedItems,
  )
}

function sourcedItems(
  sources: readonly WatchedSource[],
  pick: (source: WatchedSource) => readonly WatchedItem[],
): SourcedItem[] {
  const seen = new Set<string>()
  const items: SourcedItem[] = []
  const labels = sourceLabels(sources)
  for (const source of [...sources].sort((first, second) => first.id - second.id)) {
    const shownName = labels.get(source.id) ?? sourceName(source)
    for (const item of pick(source)) {
      const key = itemKey(item)
      if (seen.has(key)) continue
      seen.add(key)
      items.push({ ...item, sourceId: source.id, sourceName: shownName })
    }
  }
  return items
    .map((item, index) => ({ item, index, day: postedDay(item) }))
    .sort((first, second) => second.day.localeCompare(first.day) || first.index - second.index)
    .map(({ item }) => item)
}

/**
 * What to call each source where several are named together (All New Items, the history's filter), by ID: its name, or
 * its name and site when another source has the same name ("NASA on x.com").
 */
export function sourceLabels(sources: readonly WatchedSource[]): Map<number, string> {
  const named = new Map<string, number>()
  for (const source of sources) {
    const name = sourceName(source).toLowerCase()
    named.set(name, (named.get(name) ?? 0) + 1)
  }
  return new Map(
    sources.map((source) => {
      const name = sourceName(source)
      return [
        source.id,
        (named.get(name.toLowerCase()) ?? 0) > 1 ? strings.watched.sourceOnSite(name, source.siteName) : name,
      ]
    }),
  )
}

/** The day an item was posted (YYYY-MM-DD), else the day a check found it, for sorting. */
function postedDay({ video, approximateDate, firstSeenAt }: WatchedItem): string {
  return video.uploadDate ?? approximateDate ?? new Date(firstSeenAt * 1000).toISOString().slice(0, 10)
}

/**
 * Whether a check found something between two copies of the sources: a source in both has a new item it didn't have.
 * Only a check makes an item of a source new after it's added, so a source added since doesn't count.
 */
export function checkFoundItems(
  before: readonly WatchedSource[],
  after: readonly WatchedSource[],
  disabledSites: readonly string[] = [],
): boolean {
  const knownBefore = new Map(before.map((source) => [source.id, new Set(source.newItems.map(itemKey))]))
  return after.some((source) => {
    if (isSourceEffectivelyDisabled(source, disabledSites)) return false
    const known = knownBefore.get(source.id)
    return known !== undefined && source.newItems.some((item) => !known.has(itemKey(item)))
  })
}

/** How many new items wait across active (non-disabled) sources. */
export function newCount(
  sources: readonly WatchedSource[],
  disabledSites: readonly string[] = [],
): number {
  return sources.reduce(
    (total, source) => total + (isSourceEffectivelyDisabled(source, disabledSites) ? 0 : source.newItems.length),
    0,
  )
}

/** Whether a source's card is open, unless it was opened or closed by hand: active sources open while they have new
 * items, while disabled sources start folded cleanly at the bottom. */
export function isExpanded(
  source: WatchedSource,
  chosen: ReadonlyMap<number, boolean>,
  disabledSites: readonly string[] = [],
): boolean {
  return chosen.get(source.id) ?? (!isSourceEffectivelyDisabled(source, disabledSites) && source.newItems.length > 0)
}

/** How many of a source's latest downloads its folded card reads: more than a row holds at the widest, so the strip
 * always fills its row, cut to whole pictures. */
export const LATEST_DOWNLOADS = 16

/** The history query for a source's latest downloads: what it met (`watchedSource`), the latest downloaded first. */
export function latestDownloadsQuery(sourceId: number): HistoryQuery {
  return {
    search: null,
    origin: null,
    site: null,
    preset: null,
    kind: null,
    files: null,
    downloadedFrom: null,
    downloadedUntil: null,
    watchedSource: sourceId,
    folder: null,
    group: "none",
    sort: "downloaded",
    descending: true,
  }
}

/** A picture's shape in the strip: square for a post, as Instagram's are, else 16:9 as a video's. */
export function stripShape(video: Pick<HistoryVideo, "post">): "square" | "wide" {
  return video.post === null ? "wide" : "square"
}

/** Orders a listing's items for Save In previewing: unlocked items first, then locked ones, preserving order. */
export function orderedSampleVideos(items: readonly { video: VideoInfo }[]): VideoInfo[] {
  const unlocked: VideoInfo[] = []
  const locked: VideoInfo[] = []
  for (const { video } of items) {
    if (video.fanbox?.locked) locked.push(video)
    else unlocked.push(video)
  }
  return [...unlocked, ...locked]
}

/** Concise author + title attribution for a sample watched item without repeating identical uploader/account names. */
export function formatSampleItem(title: string, uploader: string | null, account: string | null): string {
  const cleanTitle = title.trim()
  const cleanUploader = uploader?.trim() || null
  const cleanAccount = account?.trim() || null
  let author: string | null = null
  if (cleanUploader && cleanAccount) {
    author =
      cleanUploader.toLowerCase() === cleanAccount.toLowerCase()
        ? `@${cleanAccount}`
        : `${cleanUploader} (@${cleanAccount})`
  } else if (cleanUploader) {
    author = cleanUploader
  } else if (cleanAccount) {
    author = `@${cleanAccount}`
  }
  if (author && cleanTitle) return `${author} — ${cleanTitle}`
  return author ?? cleanTitle
}

/** Two-line tooltip for the Watched Save In folder preview: full path on line 1, sample item attribution on line 2. */
export function formatWatchedPreviewTooltip(
  folder: string,
  sampleTitle: string,
  sampleUploader: string | null,
  sampleAccount: string | null,
): string {
  const sample = formatSampleItem(sampleTitle, sampleUploader, sampleAccount)
  return sample ? `${folder}\n${strings.watched.previewFrom(sample)}` : folder
}

/** Double-confirmed danger menu item fields for unfollowing an item's source from Feeds → All New Items. */
export function allNewUnfollowMenuItem(
  item: Pick<SourcedItem, "sourceId" | "sourceName">,
  onUnfollow: () => void,
): Pick<MenuItem, "label" | "confirmLabel" | "confirmTarget" | "danger" | "separatorBefore" | "onSelect"> {
  return {
    label: strings.watched.unfollowSource(item.sourceName),
    confirmLabel: strings.watched.confirmUnfollowSource(item.sourceName),
    confirmTarget: `unfollow-source:${item.sourceId}`,
    danger: true,
    separatorBefore: true,
    onSelect: onUnfollow,
  }
}
