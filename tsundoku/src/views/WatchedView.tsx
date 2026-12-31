import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react"
import { Badge } from "@fuzen/ui/react"
import { createPortal } from "react-dom"
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  Check,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  Clock,
  ExternalLink,
  Eye,
  EyeOff,
  FolderOpen,
  Globe,
  History,
  Link,
  Loader2,
  MoreHorizontal,
  Pencil,
  Pin,
  PinOff,
  Play,
  RefreshCw,
  Rss,
  SlidersHorizontal,
  Sunrise,
  TextCursorInput,
  Trash2,
} from "lucide-react"
import {
  checkWatchedSource,
  checkWatchedSources,
  wakeWatchedSource,
  confirmWithUser,
  downloadLockedWatchedItems,
  downloadNewWatchedItems,
  downloadWatchedItems,
  editWatchedSource,
  keptThumbnailUrl,
  openDownload,
  openWebPage,
  removeWatchedSource,
  setWatchedCookieSource,
  setWatchedScheduleOverride,
  showDownloadInFolder,
  skipLockedAllWatchedItems,
  skipLockedWatchedItems,
  skipNewWatchedItems,
  skipWatchedItems,
} from "../api"
import { describeUnpacking, UNPACKING_CHOICES, type UnpackingChoice } from "../archives"
import type { AutoCapOverride } from "../bindings/AutoCapOverride"
import type { CookieSource } from "../bindings/CookieSource"
import type { ManualCheckSchedule } from "../bindings/ManualCheckSchedule"
import type { SourceScheduleOverride } from "../bindings/SourceScheduleOverride"
import type { WatchedSchedule } from "../bindings/WatchedSchedule"
import type { HistoryVideo } from "../bindings/HistoryVideo"
import type { ItemKey } from "../bindings/ItemKey"
import type { ItemQuality } from "../bindings/ItemQuality"
import type { NewItemsStart } from "../bindings/NewItemsStart"
import type { Preset } from "../bindings/Preset"
import type { QualitySelection } from "../bindings/QualitySelection"
import type { WatchedGroup } from "../bindings/WatchedGroup"
import type { WatchedItem } from "../bindings/WatchedItem"
import type { WatchedLayout } from "../bindings/WatchedLayout"
import type { WatchedShow } from "../bindings/WatchedShow"
import type { WatchedSort } from "../bindings/WatchedSort"
import type { WatchedSource } from "../bindings/WatchedSource"
import { GroupedList } from "../components/ArrangedList"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { Collapsible } from "../components/Collapsible"
import { CookieSourceSelect, CookieSourceSwitcher } from "../components/CookieSourceSelect"
import { ContextMenu, type ContextMenuItem } from "../components/ContextMenu"
import { EmptyState } from "../components/EmptyState"
import { FailureFixes } from "../components/FailureFixes"
import { Field, SelectInput, TextInput, Checkbox } from "../components/Field"
import { IconButton } from "../components/IconButton"
import { ExpandToggle } from "../components/LinkButton"
import { ListedItems } from "../components/ListingPicker"
import { type MenuItem } from "../components/Menu"
import { MenuButton } from "../components/MenuButton"
import { Page } from "../components/Page"
import { PickerToolbar } from "../components/PickerToolbar"
import { PickerViewControls } from "../components/PickerViewControls"
import { PresentItem } from "../components/PresentItem"
import { ProgressBar } from "../components/ProgressBar"
import { QualityPickerModal } from "../components/QualityPickerModal"
import { SegmentedControl, ToggleButton } from "../components/SegmentedControl"
import { SourcePicture } from "../components/SourcePicture"
import { SourcePictureField } from "../components/SourcePictureField"
import { StatusMessage } from "../components/StatusMessage"
import { WaitingForBrowser } from "../components/WaitingForBrowser"
import { classes, INPUT_CLASSES } from "../components/styles"
import { Thumbnail } from "../components/Thumbnail"
import { WatchedFolderField } from "../components/WatchedFolderField"
import { useCopyLink } from "../copyLink"
import {
  describeHistoryError,
  describePreviewError,
  describeWatchedError,
  fixFor,
  isCancelled,
  type ErrorDescription,
} from "../errors"
import { useFoldedGroups } from "../foldedGroups"
import { formatDay, formatRoughAge, formatRoughSpan, formatTimeAgo, joinDetails } from "../format"
import { isKnown, isSelectable, itemKey, nounOf, ofType } from "../listingPicker"
import { useListingProgressDisplay } from "../listingProgress"
import {
  itemStartsUnreviewed,
  resolveActiveTab,
  splitByTabs,
  tabSelectAllState,
  unseenUnreviewed,
  watchedSkipTargets,
  type WatchedAllTab,
} from "../pickerTabs"
import { useAppActions } from "../navigation"
import { NOTHING_PAUSED } from "../pause"
import { pictureDraftOf, savePictureDraft } from "../pictureDraft"
import { classifyHistoryVideo, useDoubleClickAction } from "../doubleClickAction"
import {
  useLatestWatchedDownloads,
  usePaused,
  usePickerLayout,
  usePresets,
  useRulePresets,
  useSetWatchedSiteDisabled,
  useSetWatchedSourceDisabled,
  useSetWatchedSourcePinned,
  useWatchedArrangement,
  useWatchedOptions,
  useWatchedSources,
  useBrowserCookieSources,
} from "../queries"
import { setViewingWatchedSources, useWatchedProgress } from "../queueEvents"
import { askItemsNeedingQuality, isVideoEligibleForQuality } from "../qualityPicker"
import { strings } from "../strings"
import { useContextMenu } from "../useContextMenu"
import { useTypeFilter } from "../useTypeFilter"
import {
  AUTO_CAP_HOURS,
  capOverrideFromOptionValue,
  capOverrideOptionValue,
  DEFAULT_DAILY_TIME,
  describeSourceTimer,
  formatGlobalScheduleSummary,
  formatTimeInputValue,
  MANUAL_INTERVAL_HOURS,
  manualFromOptionValue,
  manualOptionValue,
  parseTimeInputValue,
  useScheduleNow,
  useWatchedScheduleStatus,
} from "../watchedSchedule"
import { useHeldCheck } from "../heldChecks"
import { useWatchedCheckWave, type CheckWaveSummary } from "../watchedCheckWave"
import { CheckInProgress } from "../components/CheckInProgress"
import {
  activeDisplayPreset,
  allLockedItems,
  allNewItems,
  DORMANT_GROUP,
  isDormant,
  checkAllIdle,
  checkAllSources,
  emptyAllNewAction,
  allNewUnfollowMenuItem,
  arrangeSources,
  hiddenDisplayCount,
  isExpanded,
  isSiteDisabled,
  isSourceEffectivelyDisabled,
  NEW_ITEMS_STARTS,
  newCount,
  siteKey,
  sourceDisableStatus,
  sourceName,
  stripShape,
  WATCHED_DISPLAY_PRESETS,
  WATCHED_LAYOUTS,
  WATCHED_SORTS,
  watchedSites,
  type SourcedItem,
  type WatchedDisplayFlags,
  type WatchedDisplayPreset,
} from "../watchedSources"
import { useWatchedPickedSet, useWatchedTabTicks, watchedMemory } from "../watchedTicks"

const text = strings.watched

const SHOWS: readonly WatchedShow[] = ["sources", "allNew"]
const GROUP_OPTIONS = (["none", "site"] as const satisfies readonly WatchedGroup[]).map((group) => ({
  value: group,
  label: text.groups[group],
}))
const LAYOUT_OPTIONS = WATCHED_LAYOUTS.map((layout) => ({
  value: layout,
  label: text.layouts[layout],
  hint: text.layoutHints[layout],
}))

const EMPTY_SEEN: ReadonlySet<string> = new Set()
const NO_SOURCES: WatchedSource[] = []

/**
 * The watched channels, playlists and accounts: a card each, as many side by side as the width fits, grouped by site and
 * sorted as the toolbar says, the ones whose last check failed first under Needs Attention. A card folds to its summary,
 * and starts open while it has new items. All New Items shows every source's new items in one picker instead, across
 * the whole width.
 */
export function WatchedView({ onLeaveAllNew }: { onLeaveAllNew: () => void }) {
  const { data: loadedSources } = useWatchedSources()
  const sources = loadedSources ?? NO_SOURCES
  const { arrangement, ready, change, error: arrangeError } = useWatchedArrangement()
  const { layout: watchedLayout, change: changeWatchedLayout } = usePickerLayout("watched")
  const [expansion, setExpansion] = useState(watchedMemory.expansion)
  const folds = useFoldedGroups("watched")
  const { setFolded } = folds
  const [error, setError] = useState<ErrorDescription | null>(null)
  const { data: watchedOptions } = useWatchedOptions()
  const disabledSites = watchedOptions?.disabledSites ?? []
  const setSiteDisabled = useSetWatchedSiteDisabled()
  const { groups, headings } = arrangeSources(sources, arrangement, disabledSites)
  const shown = groups.flatMap((group) => group.items)
  const enabledShown = checkAllSources(sources, arrangement, disabledSites)
  const sites = watchedSites(sources)
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const waiting = allNewItems(sources, disabledSites).length
  const showingAll = arrangement.show === "allNew"
  const scheduleStatus = useWatchedScheduleStatus(
    watchedOptions?.schedule,
    sources,
    paused.watched,
    disabledSites,
  )
  const checkWave = useWatchedCheckWave(sources)

  useEffect(() => {
    setViewingWatchedSources(!showingAll)
    return () => setViewingWatchedSources(false)
  }, [showingAll])

  // Back to Sources when All New Items is empty on opening, or leave Feeds for the next actionable tab once its last
  // item drains; judged only once the sources, the disabled sites and the arrangement have loaded, and before painting,
  // so the empty list never flashes.
  const previousWaiting = useRef<number | null>(null)
  const loaded = loadedSources !== undefined && watchedOptions !== undefined && ready
  useLayoutEffect(() => {
    if (!loaded) return
    const action = emptyAllNewAction(arrangement.show, waiting, previousWaiting.current)
    previousWaiting.current = waiting
    if (action === "sources") {
      void change({ show: "sources" })
    } else if (action === "leave") {
      onLeaveAllNew()
    }
  }, [loaded, arrangement.show, waiting, change, onLeaveAllNew])

  const choose = (update: (current: ReadonlyMap<number, boolean>) => ReadonlyMap<number, boolean>) =>
    setExpansion((current) => {
      const next = update(current)
      watchedMemory.expansion = next
      return next
    })
  const toggle = (source: WatchedSource) =>
    choose((current) => new Map(current).set(source.id, !isExpanded(source, current, disabledSites)))
  // Expand All also unfolds the folded headings, so every card it opens shows; Collapse All folds the cards only.
  const anyFolded =
    shown.some((source) => !isExpanded(source, expansion, disabledSites)) ||
    (headings && groups.some((group) => folds.isFolded(group.key)))
  const setAll = (open: boolean) => {
    choose(() => new Map(shown.map((source) => [source.id, open])))
    if (open) folds.unfoldAll()
  }

  const check = (ids: number[]) => {
    setError(null)
    checkWatchedSources(ids).catch((caught: unknown) => setError(describeWatchedError(caught)))
  }
  const toggleSite = (siteName: string, disabled: boolean) => {
    setError(null)
    if (disabled) {
      setFolded(`disabled-site:${siteKey(siteName)}`, true)
    }
    setSiteDisabled(siteName, disabled).catch((caught: unknown) => setError(describeWatchedError(caught)))
  }
  const allChecking = checkAllIdle(enabledShown)
  const card = (source: WatchedSource) => (
    <SourceCard
      source={source}
      disabledSites={disabledSites}
      expanded={isExpanded(source, expansion, disabledSites)}
      layout={arrangement.layout}
      display={arrangement}
      group={arrangement.group}
      onToggle={() => toggle(source)}
    />
  )

  const actions = sources.length > 0 && (
    <>
      {checkWave ? (
        <span
          className="inline-flex items-center gap-1.5 text-xs text-fg-secondary tabular-nums"
          data-tooltip={checkWave.tooltip}
        >
          <Loader2 size={13} className="shrink-0 motion-safe:animate-spin" aria-hidden />
          <span className="max-w-52 truncate">{checkWave.label}</span>
        </span>
      ) : (
        scheduleStatus && (
          <span
            className={classes("text-xs tabular-nums", scheduleStatus.paused ? "text-warning" : "text-fg-muted")}
            data-tooltip={scheduleStatus.tooltip}
          >
            {scheduleStatus.text}
          </span>
        )
      )}
      <Button
        size="sm"
        variant="secondary"
        disabled={allChecking}
        data-tooltip={enabledShown.length === 0 ? text.checkAllDisabledHint : text.checkAllHint}
        onClick={() => check(enabledShown.map((source) => source.id))}
      >
        {text.checkAll}
      </Button>
    </>
  )

  return (
    <Page
      title={strings.nav.watched}
      actions={actions}
      viewControls={
        sources.length > 0 && !showingAll && <PickerViewControls layout={watchedLayout} onChange={changeWatchedLayout} />
      }
      quickSettings="watched"
    >
      {sources.length === 0 ? (
        <EmptyState icon={Rss} title={text.emptyTitle} body={text.emptyBody} />
      ) : (
        // All New Items fits the view's height, its card shrinking to it, so its list scrolls with its buttons in sight;
        // where the view is shorter than 20 rem (the What's New card above it), the list keeps about 10 rem and the
        // view scrolls.
        <div className={classes("flex flex-col gap-3", showingAll && "h-full min-h-80")}>
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl
              label={text.show}
              options={SHOWS.map((show) => ({
                value: show,
                label: show === "allNew" ? text.shows.allNew(waiting) : text.shows.sources,
              }))}
              value={arrangement.show}
              disabled={!ready}
              onChange={(show) => void change({ show })}
            />
            {!showingAll && (
              <>
                <SegmentedControl<WatchedLayout>
                  label={text.layout}
                  options={LAYOUT_OPTIONS}
                  value={arrangement.layout}
                  disabled={!ready}
                  middleClickClear={{
                    active: arrangement.layout !== "cards",
                    onClear: () => void change({ layout: "cards" }),
                  }}
                  onChange={(layout) => void change({ layout })}
                />
                <span className="ml-2 text-xs text-fg-secondary">{text.groupBy}</span>
                <SegmentedControl
                  label={text.groupBy}
                  options={GROUP_OPTIONS}
                  value={arrangement.group}
                  disabled={!ready}
                  onChange={(group) => void change({ group })}
                />
                <SelectInput
                  aria-label={text.sortBy}
                  data-tooltip={text.sortBy}
                  value={arrangement.sort}
                  disabled={!ready}
                  onChange={(event) => void change({ sort: event.target.value as WatchedSort })}
                >
                  {WATCHED_SORTS.map((sort) => (
                    <option key={sort} value={sort}>
                      {text.sorts[sort]}
                    </option>
                  ))}
                </SelectInput>
                <IconButton
                  label={arrangement.descending ? text.descending : text.ascending}
                  icon={arrangement.descending ? ArrowDownWideNarrow : ArrowUpNarrowWide}
                  variant="secondary"
                  disabled={!ready}
                  onClick={() => void change({ descending: !arrangement.descending })}
                />
                <ToggleButton
                  label={text.onlyWithNew}
                  hint={text.onlyWithNewHint}
                  pressed={arrangement.onlyWithNew}
                  disabled={!ready}
                  middleClickClear={{
                    active: arrangement.onlyWithNew,
                    onClear: () => void change({ onlyWithNew: false }),
                  }}
                  onChange={(onlyWithNew) => void change({ onlyWithNew })}
                />
                <WatchedDisplayMenu
                  flags={arrangement}
                  disabled={!ready}
                  onChange={(updates) => void change(updates)}
                />
                {sites.length > 0 && (
                  <WatchedSitesMenu
                    sites={sites}
                    sources={sources}
                    disabledSites={disabledSites}
                    onToggleSite={(siteName, disabled) => toggleSite(siteName, disabled)}
                  />
                )}
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => setAll(anyFolded)}>
                  {anyFolded ? text.expandAll : text.collapseAll}
                </Button>
              </>
            )}
          </div>
          {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
          {error && <StatusMessage tone="danger" {...error} />}
          {showingAll ? (
            <AllNewItems sources={sources} checkWave={checkWave} disabledSites={disabledSites} />
          ) : shown.length === 0 && arrangement.onlyWithNew ? (
            <div className="flex flex-col items-center gap-3 py-8">
              <EmptyState icon={Rss} title={text.onlyWithNewEmptyTitle} body={text.onlyWithNewEmptyBody} />
              <Button size="sm" variant="secondary" onClick={() => void change({ onlyWithNew: false })}>
                {text.showAllSources}
              </Button>
            </div>
          ) : (
            <GroupedList
              view="watched"
              groups={groups}
              grouped={headings}
              folds={folds}
              stickyHeaders
              keyOf={(source) => source.id}
              headingExtra={(group) => {
                if (group.key === "disabled") return null
                if (group.key === DORMANT_GROUP) {
                  return (
                    <>
                      <GroupNewCount sources={group.items} disabledSites={disabledSites} />
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={checkAllIdle(group.items)}
                        data-tooltip={text.checkAllDormantHint}
                        onClick={() => check(group.items.map((source) => source.id))}
                      >
                        {text.checkAllDormant}
                      </Button>
                    </>
                  )
                }
                if (group.key.startsWith("disabled-site:")) {
                  return (
                    <span className="shrink-0 rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-muted">
                      {text.disabledBadge}
                    </span>
                  )
                }
                return <GroupNewCount sources={group.items} disabledSites={disabledSites} />
              }}
              groupActions={(group) => {
                if (group.key === "disabled") return []
                if (group.key.startsWith("disabled-site:")) {
                  return [
                    {
                      label: text.enableSite(group.label),
                      icon: Eye,
                      inline: true,
                      onSelect: () => toggleSite(group.label, false),
                    },
                  ]
                }
                const enabledIds = group.items
                  .filter((source) => !isSourceEffectivelyDisabled(source, disabledSites))
                  .map((source) => source.id)
                const isDormantGroup = group.key === DORMANT_GROUP
                const checkAction = {
                  label: isDormantGroup ? text.checkAllDormant : text.checkGroup(group.label),
                  icon: RefreshCw,
                  // Dormant has it as a button.
                  inline: !isDormantGroup,
                  disabled:
                    enabledIds.length === 0 ||
                    group.items
                      .filter((source) => !isSourceEffectivelyDisabled(source, disabledSites))
                      .every((source) => source.checking),
                  onSelect: () => check(enabledIds),
                }
                if (group.key.startsWith("site:")) {
                  return [
                    checkAction,
                    {
                      label: text.disableSite(group.label),
                      icon: EyeOff,
                      inline: true,
                      onSelect: () => toggleSite(group.label, true),
                    },
                  ]
                }
                return [checkAction]
              }}
              renderItem={card}
              // Cards fill as many columns as fit at 40 rem or more each; Compact stacks single-line expandable rows.
              renderItems={(items) =>
                arrangement.layout === "compact" ? (
                  <div className="flex flex-col gap-1.5">
                    {items.map((source) => (
                      <PresentItem key={source.id} itemKey={source.id}>
                        {card(source)}
                      </PresentItem>
                    ))}
                  </div>
                ) : (
                  <div className="grid grid-cols-[repeat(auto-fill,minmax(min(40rem,100%),1fr))] items-start gap-3">
                    {items.map((source) => (
                      <PresentItem key={source.id} itemKey={source.id}>
                        {card(source)}
                      </PresentItem>
                    ))}
                  </div>
                )
              }
            />
          )}
        </div>
      )}
    </Page>
  )
}

/** After a group's name and count: how many new items wait in it. Check All Under it follows as its icon. */
function GroupNewCount({
  sources,
  disabledSites,
}: {
  sources: readonly WatchedSource[]
  disabledSites: readonly string[]
}) {
  const waiting = newCount(sources, disabledSites)
  return (
    waiting > 0 && <span className="shrink-0 text-xs font-medium text-accent tabular-nums">{text.groupNew(waiting)}</span>
  )
}

interface WatchedSitesMenuProps {
  sites: readonly string[]
  sources: readonly WatchedSource[]
  disabledSites: readonly string[]
  onToggleSite: (siteName: string, disabled: boolean) => void
}

/** Toolbar checklist popover letting users toggle whole sites independently even when Group By is None. */
function WatchedSitesMenu({ sites, sources, disabledSites, onToggleSite }: WatchedSitesMenuProps) {
  const buttonRef = useRef<HTMLButtonElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)
  const [anchor, setAnchor] = useState<DOMRect | null>(null)
  const offCount = sites.filter((site) => isSiteDisabled(site, disabledSites)).length
  const countsBySite = new Map<string, number>()
  for (const source of sources) {
    const key = siteKey(source.siteName)
    countsBySite.set(key, (countsBySite.get(key) ?? 0) + 1)
  }

  useEffect(() => {
    if (!anchor) return
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node
      if (panelRef.current?.contains(target) || buttonRef.current?.contains(target)) return
      setAnchor(null)
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setAnchor(null)
        buttonRef.current?.focus()
      }
    }
    const close = () => setAnchor(null)
    document.addEventListener("mousedown", onPointerDown)
    document.addEventListener("keydown", onKeyDown)
    window.addEventListener("resize", close)
    return () => {
      document.removeEventListener("mousedown", onPointerDown)
      document.removeEventListener("keydown", onKeyDown)
      window.removeEventListener("resize", close)
    }
  }, [anchor])

  const left = anchor ? Math.max(8, Math.min(anchor.left, window.innerWidth - 232)) : 0
  const top = anchor ? Math.min(anchor.bottom + 4, window.innerHeight - 16) : 0

  return (
    <>
      <Button
        ref={buttonRef}
        size="sm"
        variant="secondary"
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        data-tooltip={text.sitesMenuHint}
        onClick={() => setAnchor((was) => (was ? null : (buttonRef.current?.getBoundingClientRect() ?? null)))}
      >
        <Globe size={14} className="text-fg-secondary" aria-hidden />
        {text.sitesMenu}
        {offCount > 0 && (
          <span className="rounded bg-warning/15 px-1.5 py-0.5 text-[11px] font-medium text-warning tabular-nums">
            {text.sitesOff(offCount)}
          </span>
        )}
        <ChevronDown size={14} className="text-fg-muted" aria-hidden />
      </Button>
      {anchor &&
        createPortal(
          <div
            ref={panelRef}
            role="menu"
            aria-label={text.sitesMenu}
            style={{ left, top }}
            className="fixed z-50 flex max-h-[calc(100vh-16px)] min-w-52 flex-col gap-0.5 overflow-y-auto rounded-md border border-line-strong bg-bg p-1.5 shadow-lg"
          >
            {sites.map((site) => {
              const siteOff = isSiteDisabled(site, disabledSites)
              const count = countsBySite.get(siteKey(site)) ?? 0
              return (
                <div
                  key={site}
                  className="flex items-center justify-between gap-4 rounded px-2 py-1 hover:bg-input"
                >
                  <Checkbox
                    label={site}
                    checked={!siteOff}
                    onChange={(enabled) => onToggleSite(site, !enabled)}
                  />
                  <span className="text-xs text-fg-muted tabular-nums">{count}</span>
                </div>
              )
            })}
          </div>,
          document.body,
        )}
    </>
  )
}

interface WatchedDisplayMenuProps {
  flags: WatchedDisplayFlags
  disabled: boolean
  onChange: (updates: Partial<WatchedDisplayFlags>) => void
}

/** Toolbar popover with Everyday / Inspect quick presets and persisted per-element toggles for Feeds sources. */
function WatchedDisplayMenu({ flags, disabled, onChange }: WatchedDisplayMenuProps) {
  const buttonRef = useRef<HTMLButtonElement>(null)
  const panelRef = useRef<HTMLDivElement>(null)
  const [anchor, setAnchor] = useState<DOMRect | null>(null)
  const preset = activeDisplayPreset(flags)
  const hiddenCount = hiddenDisplayCount(flags)

  useEffect(() => {
    if (!anchor) return
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node
      if (panelRef.current?.contains(target) || buttonRef.current?.contains(target)) return
      setAnchor(null)
    }
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setAnchor(null)
        buttonRef.current?.focus()
      }
    }
    const close = () => setAnchor(null)
    document.addEventListener("mousedown", onPointerDown)
    document.addEventListener("keydown", onKeyDown)
    window.addEventListener("resize", close)
    return () => {
      document.removeEventListener("mousedown", onPointerDown)
      document.removeEventListener("keydown", onKeyDown)
      window.removeEventListener("resize", close)
    }
  }, [anchor])

  const left = anchor ? Math.max(8, Math.min(anchor.left, window.innerWidth - 280)) : 0
  const top = anchor ? Math.min(anchor.bottom + 4, window.innerHeight - 16) : 0
  const presets: readonly WatchedDisplayPreset[] = ["everyday", "inspect"]
  const badgeLabel =
    preset === "everyday"
      ? text.displayPresets.everyday
      : hiddenCount > 0
        ? text.displayHiddenCount(hiddenCount)
        : null

  return (
    <>
      <Button
        ref={buttonRef}
        size="sm"
        variant="secondary"
        disabled={disabled}
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        data-tooltip={text.displayMenuHint}
        onClick={() => setAnchor((was) => (was ? null : (buttonRef.current?.getBoundingClientRect() ?? null)))}
      >
        <SlidersHorizontal size={14} className="text-fg-secondary" aria-hidden />
        {text.displayMenu}
        {badgeLabel && (
          <span className="rounded bg-accent/15 px-1.5 py-0.5 text-[11px] font-medium text-accent tabular-nums">
            {badgeLabel}
          </span>
        )}
        <ChevronDown size={14} className="text-fg-muted" aria-hidden />
      </Button>
      {anchor &&
        createPortal(
          <div
            ref={panelRef}
            role="menu"
            aria-label={text.displayMenu}
            style={{ left, top }}
            className="fixed z-50 flex max-h-[calc(100vh-16px)] w-68 max-w-[calc(100vw-16px)] flex-col gap-2 overflow-y-auto rounded-md border border-line-strong bg-bg p-2.5 shadow-lg"
          >
            <div className="grid grid-cols-2 gap-1.5">
              {presets.map((entry) => {
                const selected = preset === entry
                return (
                  <button
                    key={entry}
                    type="button"
                    aria-pressed={selected}
                    data-tooltip={text.displayPresetHints[entry]}
                    onClick={() => onChange(WATCHED_DISPLAY_PRESETS[entry])}
                    className={classes(
                      "rounded-md border px-2.5 py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                      selected
                        ? "border-accent bg-accent-fill text-on-accent"
                        : "border-line bg-input text-fg-secondary hover:bg-input-hover hover:text-fg",
                    )}
                  >
                    {text.displayPresets[entry]}
                  </button>
                )
              })}
            </div>
            <div role="separator" className="border-t border-line" />
            <p className="px-1 text-xs font-medium text-fg-muted">{text.displayShowHeading}</p>
            <div className="flex flex-col gap-2 px-1">
              <label className="flex cursor-pointer items-start gap-2">
                <input
                  type="checkbox"
                  checked={flags.showLatestDownloads}
                  className="mt-0.5 size-4 shrink-0 accent-accent"
                  onChange={(event) => onChange({ showLatestDownloads: event.target.checked })}
                />
                <span className="flex min-w-0 flex-col">
                  <span className="text-xs font-medium text-fg">{text.displayToggles.latestDownloads}</span>
                  <span className="text-[11px] text-fg-muted">{text.displayToggles.latestDownloadsHint}</span>
                </span>
              </label>
              <label className="flex cursor-pointer items-start gap-2">
                <input
                  type="checkbox"
                  checked={flags.showDetails}
                  className="mt-0.5 size-4 shrink-0 accent-accent"
                  onChange={(event) => onChange({ showDetails: event.target.checked })}
                />
                <span className="flex min-w-0 flex-col">
                  <span className="text-xs font-medium text-fg">{text.displayToggles.details}</span>
                  <span className="text-[11px] text-fg-muted">{text.displayToggles.detailsHint}</span>
                </span>
              </label>
              <label className="flex cursor-pointer items-start gap-2">
                <input
                  type="checkbox"
                  checked={flags.showExtraActions}
                  className="mt-0.5 size-4 shrink-0 accent-accent"
                  onChange={(event) => onChange({ showExtraActions: event.target.checked })}
                />
                <span className="flex min-w-0 flex-col">
                  <span className="text-xs font-medium text-fg">{text.displayToggles.extraActions}</span>
                  <span className="text-[11px] text-fg-muted">{text.displayToggles.extraActionsHint}</span>
                </span>
              </label>
            </div>
          </div>,
          document.body,
        )}
    </>
  )
}

interface SourceCardProps {
  source: WatchedSource
  disabledSites: readonly string[]
  expanded: boolean
  layout: WatchedLayout
  display: WatchedDisplayFlags
  group: WatchedGroup
  onToggle: () => void
}

/**
 * A source: its chevron, picture, name, kind and site, and what checks found, with its actions on the right. Open, it
 * shows where it saves, its new items and what was skipped before. A failed check's message and the editor show either
 * way. Renders either a multi-column Card or a single-line expandable Compact row.
 */
function SourceCard({ source, disabledSites, expanded, layout, display, group, onToggle }: SourceCardProps) {
  const { data: presets } = usePresets()
  const { data: watchedOptions } = useWatchedOptions()
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const { showWatchedDownloads } = useAppActions()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const setSourceDisabled = useSetWatchedSourceDisabled()
  const setSourcePinned = useSetWatchedSourcePinned()
  const copyLink = useCopyLink()
  const menu = useContextMenu()
  const [editing, setEditing] = useState<false | "edit" | "rename">(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const globalSchedule: WatchedSchedule = watchedOptions?.schedule ?? { kind: "off" }
  const timerActive = !paused.watched && source.scheduleInfo.effectiveMode !== "off"
  const nowMs = useScheduleNow(timerActive)
  const scheduleTimer =
    !source.checking && !source.dormant && !source.disabled && !isSiteDisabled(source.siteName, disabledSites)
      ? describeSourceTimer(source, globalSchedule, paused.watched, nowMs)
      : null
  const presetName = presets?.presets.find((preset) => preset.id === source.presetId)?.name
  const Chevron = expanded ? ChevronDown : ChevronRight
  const hasItems =
    source.newItems.length > 0 || source.lockedItems.length > 0 || source.skippedItems.length > 0
  const name = sourceName(source)
  const disableStatus = sourceDisableStatus(source, disabledSites)
  const effectivelyDisabled = disableStatus !== "active"
  const dormant = isDormant(source, disabledSites)
  const disableBadge =
    disableStatus === "both"
      ? text.bothDisabledBadge
      : disableStatus === "site"
        ? text.siteDisabledBadge
        : disableStatus === "source"
          ? text.disabledBadge
          : null

  const act = (action: () => Promise<unknown>) => {
    setError(null)
    action().catch((caught: unknown) => setError(describeWatchedError(caught)))
  }

  const remove = () => removeWatchedSource(source.id)

  const check = () => act(() => checkWatchedSource(source.id))
  const togglePinnedItem: ContextMenuItem = {
    label: source.pinned ? text.unpin : text.pin,
    icon: source.pinned ? PinOff : Pin,
    onSelect: () => act(() => setSourcePinned(source.id, !source.pinned)),
  }
  const wakeUp = () => act(() => wakeWatchedSource(source.id))
  const wakeUpItems: ContextMenuItem[] = dormant ? [{ label: text.wakeUp, icon: Sunrise, onSelect: wakeUp }] : []
  const toggleDisabledItem: ContextMenuItem = {
    label: source.disabled ? text.enable : text.disable,
    icon: source.disabled ? Eye : EyeOff,
    onSelect: () => act(() => setSourceDisabled(source.id, !source.disabled)),
  }
  const scheduleText = strings.settings.watchedSchedule
  const override = source.scheduleOverride
  const setSchedule = (next: SourceScheduleOverride | null) =>
    act(() => setWatchedScheduleOverride(source.id, next))
  const isEveryHours = (hours: number) =>
    override?.kind === "manual" && override.schedule.kind === "every" && override.schedule.hours === hours
  const scheduleMenuItems: ContextMenuItem[] = [
    {
      label: scheduleText.followGlobal,
      icon: override === null ? Check : undefined,
      onSelect: () => setSchedule(null),
    },
    {
      label: scheduleText.modes.auto,
      icon: override?.kind === "auto" ? Check : undefined,
      onSelect: () => setSchedule({ kind: "auto", cap: { kind: "global" } }),
    },
    {
      label: scheduleText.every(6),
      icon: isEveryHours(6) ? Check : undefined,
      onSelect: () => setSchedule({ kind: "manual", schedule: { kind: "every", hours: 6 } }),
    },
    {
      label: scheduleText.every(24),
      icon: isEveryHours(24) ? Check : undefined,
      onSelect: () => setSchedule({ kind: "manual", schedule: { kind: "every", hours: 24 } }),
    },
    {
      label: scheduleText.every(72),
      icon: isEveryHours(72) ? Check : undefined,
      onSelect: () => setSchedule({ kind: "manual", schedule: { kind: "every", hours: 72 } }),
    },
    {
      label: scheduleText.every(168),
      icon: isEveryHours(168) ? Check : undefined,
      onSelect: () => setSchedule({ kind: "manual", schedule: { kind: "every", hours: 168 } }),
    },
    {
      label: scheduleText.manualOnly,
      icon: override?.kind === "off" ? Check : undefined,
      onSelect: () => setSchedule({ kind: "off" }),
    },
    {
      label: scheduleText.editSchedule,
      separatorBefore: true,
      onSelect: () => setEditing("edit"),
    },
  ]
  const moreItems: ContextMenuItem[] = [
    ...wakeUpItems,
    ...(!display.showExtraActions && source.downloadedCount > 0
      ? [{ label: text.showInHistory, icon: History, onSelect: () => showWatchedDownloads(source.id) }]
      : []),
    { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(source.url)) },
    { label: scheduleText.menuLabel, icon: Clock, items: scheduleMenuItems },
    ...(!display.showExtraActions
      ? [{ label: text.edit, icon: Pencil, onSelect: () => setEditing("edit") }]
      : []),
    { label: text.rename, icon: TextCursorInput, onSelect: () => setEditing("rename") },
    togglePinnedItem,
    toggleDisabledItem,
    {
      label: text.remove,
      icon: Trash2,
      danger: true,
      confirmLabel: text.confirmUnfollow,
      confirmTarget: `unfollow-source:${source.id}`,
      onSelect: () => act(remove),
    },
  ]
  const cardMenuItems = (): ContextMenuItem[] => [
    ...(!source.checking ? [{ label: text.checkNow, icon: RefreshCw, onSelect: check }] : []),
    ...wakeUpItems,
    ...(source.downloadedCount > 0
      ? [{ label: text.showInHistory, icon: History, onSelect: () => showWatchedDownloads(source.id) }]
      : []),
    { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(source.url)) },
    { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(source.url) },
    { label: scheduleText.menuLabel, icon: Clock, items: scheduleMenuItems },
    { label: text.edit, icon: Pencil, onSelect: () => setEditing("edit") },
    { label: text.rename, icon: TextCursorInput, onSelect: () => setEditing("rename") },
    togglePinnedItem,
    toggleDisabledItem,
    {
      label: text.remove,
      icon: Trash2,
      danger: true,
      confirmLabel: text.confirmUnfollow,
      confirmTarget: `unfollow-source:${source.id}`,
      onSelect: () => act(remove),
    },
  ]
  const checkProgress = useWatchedProgress(source)
  const checkingDisplay = useListingProgressDisplay(checkProgress, source.kind, text.checking)
  const compact = layout === "compact"
  const waiting = source.newItems.length
  const errorSummary = source.lastError && !source.checking ? describePreviewError(source.lastError) : null
  // Its last check waits for a browser, rather than having failed.
  const waitsFor = errorSummary && source.lastError?.kind === "browserClosed" ? source.lastError.browser : null
  const rowActions = (
    <div className={classes("flex shrink-0 items-center", compact ? "gap-0.5" : "gap-1")}>
      {display.showExtraActions &&
        (cookieSources.length > 0 || source.cookieSource !== null || source.resolvedCookies !== null) && (
          <span className={compact ? "hidden @3xl:inline-flex" : "inline-flex"}>
            <CookieSourceSwitcher
              value={source.cookieSource}
              resolvedCookies={source.resolvedCookies}
              cookieSources={cookieSources}
              disabled={source.checking}
              onChange={(next) => act(() => setWatchedCookieSource(source.id, next))}
            />
          </span>
        )}
      <IconButton
        label={source.checking ? text.checking : text.checkNow}
        icon={RefreshCw}
        variant={compact ? "ghost" : "secondary"}
        disabled={source.checking}
        onClick={check}
      />
      {dormant && (
        <Button size="sm" variant="secondary" data-tooltip={text.wakeUpHint} onClick={wakeUp}>
          {text.wakeUp}
        </Button>
      )}
      {display.showExtraActions && (
        <>
          <IconButton
            label={text.showInHistory}
            icon={History}
            disabled={source.downloadedCount === 0}
            onClick={() => showWatchedDownloads(source.id)}
          />
          <IconButton
            label={text.edit}
            icon={Pencil}
            onClick={() => setEditing((shown) => (shown ? false : "edit"))}
          />
        </>
      )}
      <MenuButton label={text.moreActions} icon={MoreHorizontal} items={moreItems} />
    </div>
  )
  const expandedMeta = expanded && (
    <span className="truncate text-xs text-fg-muted" data-tooltip={source.folder ?? undefined}>
      {joinDetails([
        source.folder ? text.savesIn(source.folder) : text.savesByRules,
        presetName && text.startsAs(presetName),
        source.newItemsStart && text.newItemsStartLine[source.newItemsStart],
        source.unpack && describeUnpacking(source.unpack),
      ])}
    </span>
  )
  const newBadge = waiting > 0 && (
    <span className="shrink-0 rounded-full bg-accent-fill px-2 py-0.5 text-[11px] font-medium text-on-accent tabular-nums">
      {text.groupNew(waiting)}
    </span>
  )
  return (
    <Card
      className={classes(
        "relative flex flex-col",
        compact ? "@container gap-2 px-3 py-1.5" : "gap-3 p-4",
        (effectivelyDisabled || dormant) && "opacity-75",
      )}
    >
      {compact ? (
        <div
          className="flex min-h-9 items-center gap-2.5 overflow-hidden"
          onContextMenu={menu.onContextMenu}
          onKeyDown={menu.openFromKey}
        >
          <button
            type="button"
            aria-expanded={expanded}
            aria-label={expanded ? text.collapse(name) : text.expand(name)}
            onClick={onToggle}
            className="flex min-w-0 flex-1 items-center gap-2.5 rounded text-left focus-visible:outline-2 focus-visible:outline-accent"
          >
            <Chevron size={15} className="shrink-0 text-fg-secondary" aria-hidden />
            <SourcePicture listing={source} picture={source.picture} size="compact" />
            <span className="min-w-0 truncate font-semibold" data-tooltip={name}>
              {name}
            </span>
            {source.pinned && (
              <span
                className="inline-flex shrink-0 text-accent"
                data-tooltip={text.pinnedBadge}
                aria-label={text.pinnedBadge}
              >
                <Pin size={13} aria-hidden />
              </span>
            )}
            {disableBadge && (
              <span className="shrink-0 rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                {disableBadge}
              </span>
            )}
            {newBadge}
            <span className="ml-auto flex min-w-0 shrink items-center gap-2 overflow-hidden text-xs text-fg-muted tabular-nums">
              {source.checking ? (
                <span className="inline-flex min-w-0 items-center gap-1.5 text-fg-secondary">
                  <Loader2 size={12} className="shrink-0 motion-safe:animate-spin" aria-hidden />
                  <span className="hidden max-w-44 truncate @xl:inline">{checkingDisplay.text}</span>
                </span>
              ) : waitsFor !== null ? (
                <Badge tone="warning" tooltip={errorSummary?.message}>
                  {strings.waitingForBrowser.badge(waitsFor)}
                </Badge>
              ) : errorSummary ? (
                <span
                  className="inline-flex shrink-0 items-center gap-1 rounded bg-danger/15 px-1.5 py-0.5 text-[11px] font-medium text-danger"
                  data-tooltip={errorSummary.message}
                >
                  <CircleAlert size={12} aria-hidden />
                  {text.checkFailedBadge}
                </span>
              ) : (
                display.showDetails && (
                  <span className="hidden min-w-0 items-center gap-2 truncate @4xl:inline-flex">
                    {group === "none" && <span className="shrink-0">{source.siteName}</span>}
                    {dormant && <span className="shrink-0">{silenceOf(source)}</span>}
                    <span className="shrink-0">
                      {source.lastCheckedAt === null
                        ? text.neverChecked
                        : text.checked(formatTimeAgo(source.lastCheckedAt))}
                    </span>
                    {scheduleTimer && (
                      <span
                        className={classes(
                          "inline-flex shrink-0 items-center gap-1",
                          scheduleTimer.muted ? "text-fg-muted" : "text-fg-secondary",
                        )}
                        data-tooltip={scheduleTimer.tooltip}
                      >
                        <Clock size={11} className="shrink-0 text-fg-muted" aria-hidden />
                        <span>{scheduleTimer.text}</span>
                      </span>
                    )}
                  </span>
                )
              )}
            </span>
          </button>
          {rowActions}
        </div>
      ) : (
        <div className="flex items-start gap-3" onContextMenu={menu.onContextMenu} onKeyDown={menu.openFromKey}>
          <button
            type="button"
            aria-expanded={expanded}
            aria-label={expanded ? text.collapse(name) : text.expand(name)}
            onClick={onToggle}
            className="flex min-w-0 flex-1 items-start gap-3 rounded text-left focus-visible:outline-2 focus-visible:outline-accent"
          >
            <Chevron size={16} className="mt-5 shrink-0 text-fg-secondary" aria-hidden />
            <SourcePicture listing={source} picture={source.picture} />
            <span className="flex min-w-0 flex-1 flex-col gap-0.5">
              <span className="flex min-w-0 items-center gap-2">
                <span className="truncate font-semibold" data-tooltip={name}>
                  {name}
                </span>
                {source.pinned && (
                  <span
                    className="inline-flex shrink-0 text-accent"
                    data-tooltip={text.pinnedBadge}
                    aria-label={text.pinnedBadge}
                  >
                    <Pin size={13} aria-hidden />
                  </span>
                )}
                {disableBadge && (
                  <span className="shrink-0 rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                    {disableBadge}
                  </span>
                )}
                {!display.showDetails && newBadge}
                {waitsFor !== null && <Badge tone="warning">{strings.waitingForBrowser.badge(waitsFor)}</Badge>}
              </span>
              {display.showDetails ? (
                <>
                  <span className="truncate text-xs text-fg-secondary">
                    {joinDetails([strings.picker.kinds[source.kind], source.siteName])}
                  </span>
                  <SourceSummary source={source} checkingLabel={checkingDisplay.text} />
                  {scheduleTimer && (
                    <span
                      className={classes(
                        "inline-flex w-fit items-center gap-1 text-xs tabular-nums",
                        scheduleTimer.muted ? "text-fg-muted" : "text-fg-secondary",
                      )}
                      data-tooltip={scheduleTimer.tooltip}
                    >
                      <Clock size={12} className="shrink-0 text-fg-muted" aria-hidden />
                      <span>{scheduleTimer.text}</span>
                    </span>
                  )}
                </>
              ) : (
                source.checking && (
                  <span className="truncate text-xs text-fg-secondary tabular-nums">{checkingDisplay.text}</span>
                )
              )}
              {expandedMeta}
            </span>
          </button>
          {rowActions}
        </div>
      )}
      {source.checking && <ProgressBar value={checkingDisplay.fraction} label={checkingDisplay.text} />}
      {menu.at && (
        <ContextMenu label={strings.tiles.menu(name)} items={cardMenuItems()} at={menu.at} onClose={menu.close} />
      )}
      {/* Folding and unfolding slide (Collapsible). */}
      {!compact && (
        <Collapsible open={display.showLatestDownloads && !expanded && source.downloadedCount > 0} gap={3}>
          {/* Under the name, past the chevron and the picture (a playlist's is wider). */}
          <LatestDownloads sourceId={source.id} className={source.kind === "playlist" ? "pl-34" : "pl-24"} />
        </Collapsible>
      )}
      {waitsFor !== null && <WaitingForBrowser browser={waitsFor} waits="check" />}
      {errorSummary && waitsFor === null && (
        <StatusMessage tone="danger" {...errorSummary}>
          {source.lastError && fixFor(source.lastError) && (
            <FailureFixes error={source.lastError} link={source.url} onRetry={check} />
          )}
        </StatusMessage>
      )}
      {error && <StatusMessage tone="danger" {...error} />}
      {editing && <SourceEditor source={source} focusName={editing === "rename"} onDone={() => setEditing(false)} />}
      {compact && expanded && (
        <div className="border-t border-line pt-2">{expandedMeta}</div>
      )}
      <Collapsible open={expanded && hasItems} gap={3} className="flex flex-col gap-3 border-t border-line pt-3">
        {source.newItems.length > 0 && <NewItems source={source} />}
        {source.lockedItems.length > 0 && <LockedItems source={source} />}
        {source.skippedItems.length > 0 && <SkippedItems source={source} />}
      </Collapsible>
    </Card>
  )
}

/**
 * A folded card's strip of the source's latest downloads, the latest first: as many pictures as fit on one row (the
 * row's height hides the ones that wrap), each opening its file. Its room is kept while they're read, so the card
 * doesn't grow under the pointer.
 */
function LatestDownloads({ sourceId, className }: { sourceId: number; className: string }) {
  const { data: videos = [] } = useLatestWatchedDownloads(sourceId)
  const { previewFile } = useAppActions()
  const doubleClick = useDoubleClickAction()
  const [error, setError] = useState<ErrorDescription | null>(null)
  const open = (downloadId: number) => {
    setError(null)
    openDownload(downloadId).catch((caught: unknown) => setError(describeHistoryError(caught)))
  }
  const showInFolder = (downloadId: number) => {
    setError(null)
    showDownloadInFolder(downloadId).catch((caught: unknown) => setError(describeHistoryError(caught)))
  }
  const activate = (video: HistoryVideo) => {
    doubleClick.trigger({
      targetKey: `watched-latest:${sourceId}:${video.id}`,
      classification: classifyHistoryVideo(video),
      onInApp: () => previewFile({ kind: "download", downloadId: video.lastDownload.id, position: null }),
      onSystem: () => open(video.lastDownload.id),
      onFolder: () => showInFolder(video.lastDownload.id),
    })
  }
  const launchWarning = doubleClick.armed ? doubleClick.armedWarning(doubleClick.armed.key, "click") : null
  return (
    <>
      <ul
        aria-label={text.latestDownloads}
        className={classes("flex h-12 flex-wrap gap-x-1.5 gap-y-4 overflow-hidden", className)}
      >
        {videos.map((video) => (
          <LatestDownload
            key={video.id}
            video={video}
            onActivate={() => activate(video)}
            onOpen={open}
            onShowInFolder={showInFolder}
          />
        ))}
      </ul>
      {launchWarning && <StatusMessage tone="warning" message={launchWarning} />}
      {error && <StatusMessage tone="danger" {...error} />}
    </>
  )
}

/** A picture in the strip: the thumbnail kept in the data folder, else the site's; dimmed when its file is gone. */
function LatestDownload({
  video,
  onActivate,
  onOpen,
  onShowInFolder,
}: {
  video: HistoryVideo
  onActivate: () => void
  onOpen: (downloadId: number) => void
  onShowInFolder: (downloadId: number) => void
}) {
  const { lastDownload } = video
  const { previewFile } = useAppActions()
  const menu = useContextMenu()
  const exists = lastDownload.fileExists
  const kept = video.thumbnailFile && keptThumbnailUrl(video.thumbnailFile)
  const openBuiltInPreview = () => previewFile({ kind: "download", downloadId: lastDownload.id, position: null })
  return (
    // The hover text sits on the item, since a disabled button shows none.
    <li
      className="shrink-0"
      data-tooltip={[
        video.title,
        joinDetails([
          text.downloadedOn(formatDay(lastDownload.downloadedAt)),
          !exists && strings.history.fileMissing,
        ]),
      ].join("\n")}
      onContextMenu={exists ? menu.onContextMenu : undefined}
    >
      <button
        type="button"
        aria-label={text.openDownload(video.title)}
        disabled={!exists}
        onClick={onActivate}
        onKeyDown={(event) => {
          if (exists && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey) {
            event.preventDefault()
            openBuiltInPreview()
          }
        }}
        onKeyUp={(event) => {
          if (exists && event.key === " " && !event.altKey && !event.ctrlKey && !event.metaKey) {
            event.preventDefault()
          }
        }}
        onMouseDown={(event) => {
          if (exists && event.button === 1) event.preventDefault()
        }}
        onAuxClick={(event) => {
          if (exists && event.button === 1) {
            event.preventDefault()
            openBuiltInPreview()
          }
        }}
        className="block rounded-md transition-opacity hover:opacity-80 focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-40"
      >
        <Thumbnail
          key={`${video.thumbnailFile}|${video.thumbnailUrl}`}
          url={kept ?? video.thumbnailUrl}
          fallbackUrl={kept && video.thumbnailUrl}
          className={stripShape(video) === "square" ? "size-12" : "h-12 w-21"}
        />
      </button>
      {menu.at && exists && (
        <ContextMenu
          label={strings.tiles.menu(video.title)}
          items={[
            { label: strings.filePreview.preview, icon: Eye, onSelect: openBuiltInPreview },
            { label: strings.history.openFile, icon: Play, onSelect: () => onOpen(lastDownload.id) },
            { label: strings.history.showInFolder, icon: FolderOpen, onSelect: () => onShowInFolder(lastDownload.id) },
          ]}
          at={menu.at}
          onClose={menu.close}
        />
      )}
    </li>
  )
}

/** How long a source has found nothing: "Nothing new for 9 months". */
function silenceOf(source: WatchedSource): string {
  return text.nothingNewFor(formatRoughSpan(Math.floor((Date.now() / 1000 - source.quietSince) / 86_400)))
}

/** "Checked 2 hours ago · 3 new · 12 downloaded · 2 skipped · Last post 3 weeks ago", the new items in the accent. */
function SourceSummary({ source, checkingLabel }: { source: WatchedSource; checkingLabel: string }) {
  const waiting = source.newItems.length
  const heldBack = useHeldCheck().heldIds.has(source.id)
  const counts = joinDetails([
    source.downloadedCount > 0 && text.downloadedCount(source.downloadedCount),
    source.lockedItems.length > 0 && text.lockedCount(source.lockedItems.length),
    source.skippedItems.length > 0 && text.skippedCount(source.skippedItems.length),
    source.latestPost && text.latestPost(formatRoughAge(source.latestPost)),
  ])
  return (
    <span className="text-xs text-fg-secondary tabular-nums">
      {source.checking ? (
        checkingLabel
      ) : (
        <>
          {source.lastCheckedAt === null ? text.neverChecked : text.checked(formatTimeAgo(source.lastCheckedAt))}
          {" · "}
          <span className={waiting > 0 ? "font-medium text-accent" : undefined}>{heldBack && waiting === 0
              ? text.heldCheck.sourceWaits
              : source.dormant && waiting === 0
                ? silenceOf(source)
                : text.newCount(waiting)}</span>
        </>
      )}
      {counts && ` · ${counts}`}
    </span>
  )
}

/** Edit's New Items Start: the source's own choice, or Default for Settings → Watched's. */
type NewItemsChoice = NewItemsStart | "default"

/** Edit: the Name, picture, Save In, Videos Start As, New Items Start and Unpack Archives, saved together. */
function SourceEditor({
  source,
  focusName,
  onDone,
}: {
  source: WatchedSource
  focusName: boolean
  onDone: () => void
}) {
  const { data: presets } = usePresets()
  const { data: watchedOptions } = useWatchedOptions()
  const { data: cookieSources = [] } = useBrowserCookieSources()
  const nameInput = useRef<HTMLInputElement>(null)
  const [customName, setCustomName] = useState(source.customName ?? "")
  const [picture, setPicture] = useState(() => pictureDraftOf(source))
  const [folder, setFolder] = useState(source.folder ?? "")
  const [presetId, setPresetId] = useState(source.presetId ?? "")
  const [newItemsStart, setNewItemsStart] = useState<NewItemsStart | "default">(source.newItemsStart ?? "default")
  const [unpack, setUnpack] = useState<UnpackingChoice>(source.unpack ?? "default")
  const [cookieSource, setCookieSource] = useState<CookieSource | null>(source.cookieSource ?? null)
  const [scheduleMode, setScheduleMode] = useState<"global" | "auto" | "manual" | "off">(
    source.scheduleOverride === null ? "global" : source.scheduleOverride.kind,
  )
  const [autoCap, setAutoCap] = useState<AutoCapOverride>(
    source.scheduleOverride?.kind === "auto" ? source.scheduleOverride.cap : { kind: "global" },
  )
  const [manualSchedule, setManualSchedule] = useState<ManualCheckSchedule>(
    source.scheduleOverride?.kind === "manual"
      ? source.scheduleOverride.schedule
      : { kind: "every", hours: 24 },
  )
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const scheduleText = strings.settings.watchedSchedule
  const globalSummary = formatGlobalScheduleSummary(watchedOptions?.schedule ?? { kind: "off" })
  const builtScheduleOverride: SourceScheduleOverride | null =
    scheduleMode === "global"
      ? null
      : scheduleMode === "auto"
        ? { kind: "auto", cap: autoCap }
        : scheduleMode === "manual"
          ? { kind: "manual", schedule: manualSchedule }
          : { kind: "off" }

  useEffect(() => {
    if (!focusName) return
    nameInput.current?.focus()
    nameInput.current?.select()
  }, [focusName])

  async function save() {
    setSaving(true)
    setError(null)
    try {
      // The picture first: reading it from its site is what may fail.
      await savePictureDraft(source, picture)
      await editWatchedSource(source.id, {
        customName: customName.trim() || null,
        folder: folder.trim() || null,
        presetId: presetId || null,
        newItemsStart: newItemsStart === "default" ? null : newItemsStart,
        unpack: unpack === "default" ? null : unpack,
        cookieSource,
        scheduleOverride: builtScheduleOverride,
      })
      onDone()
    } catch (caught) {
      setError(describeWatchedError(caught))
      setSaving(false)
    }
  }

  return (
    <div className="flex flex-col gap-3 border-t border-line pt-3">
      <Field label={text.name} hint={text.nameHint} htmlFor={`watched-name-${source.id}`}>
        <TextInput
          ref={nameInput}
          id={`watched-name-${source.id}`}
          placeholder={source.name}
          value={customName}
          disabled={saving}
          onChange={(event) => setCustomName(event.target.value)}
        />
      </Field>
      <SourcePictureField source={source} draft={picture} onChange={setPicture} disabled={saving} />
      <WatchedFolderField
        id={`watched-folder-${source.id}`}
        siteName={source.siteName}
        sourceId={source.id}
        refreshKey={source.lastCheckedAt}
        value={folder}
        presetId={source.kind !== "account" ? presetId || null : null}
        disabled={saving}
        onChange={setFolder}
      />
      {source.kind !== "account" && (
        <Field label={text.videosStartAs} htmlFor={`watched-preset-${source.id}`}>
          <SelectInput
            id={`watched-preset-${source.id}`}
            value={presetId}
            disabled={saving || !presets}
            onChange={(event) => setPresetId(event.target.value)}
          >
            <option value="">{text.rulesPreset}</option>
            {presets?.presets.map((preset) => (
              <option key={preset.id} value={preset.id}>
                {preset.name}
              </option>
            ))}
          </SelectInput>
        </Field>
      )}
      {(cookieSources.length > 0 || cookieSource !== null) && (
        <Field label={strings.cookieSources.label} htmlFor={`watched-cookie-source-${source.id}`}>
          <CookieSourceSelect
            id={`watched-cookie-source-${source.id}`}
            value={cookieSource}
            cookieSources={cookieSources}
            disabled={saving}
            onChange={setCookieSource}
          />
        </Field>
      )}
      <Field
        label={text.newItemsStart}
        hint={text.newItemsStartDefaultHint(text.newItemsStarts[watchedOptions?.newItemsStart ?? "unticked"])}
      >
        <SegmentedControl<NewItemsChoice>
          label={text.newItemsStart}
          options={[
            { value: "default", label: text.newItemsStartDefault },
            ...NEW_ITEMS_STARTS.map((start) => ({ value: start, label: text.newItemsStarts[start] })),
          ]}
          value={newItemsStart}
          disabled={saving}
          onChange={setNewItemsStart}
        />
      </Field>
      <Field label={text.unpackArchives} hint={text.unpackArchivesHint}>
        <SegmentedControl<UnpackingChoice>
          label={text.unpackArchives}
          options={UNPACKING_CHOICES}
          value={unpack}
          disabled={saving}
          onChange={setUnpack}
        />
      </Field>
      <Field label={scheduleText.sourceScheduleLabel} hint={scheduleText.sourceScheduleHint(globalSummary)}>
        <div className="flex flex-col gap-2">
          <div>
            <SegmentedControl<"global" | "auto" | "manual" | "off">
              label={scheduleText.sourceScheduleLabel}
              options={[
                { value: "global", label: scheduleText.followGlobal },
                { value: "auto", label: scheduleText.modes.auto },
                { value: "manual", label: scheduleText.modes.manual },
                { value: "off", label: scheduleText.modes.off },
              ]}
              value={scheduleMode}
              disabled={saving}
              onChange={setScheduleMode}
            />
          </div>
          {scheduleMode === "auto" && (
            <label className="flex flex-wrap items-center gap-2 text-xs text-fg-secondary">
              <span>{scheduleText.maxCap}</span>
              <SelectInput
                aria-label={scheduleText.maxCap}
                value={capOverrideOptionValue(autoCap)}
                disabled={saving}
                onChange={(event) => setAutoCap(capOverrideFromOptionValue(event.target.value))}
              >
                <option value="global">{scheduleText.followGlobalCap}</option>
                {AUTO_CAP_HOURS.map((hours) => (
                  <option key={hours} value={`hours:${hours}`}>
                    {scheduleText.every(hours)}
                  </option>
                ))}
                <option value="noCap">{scheduleText.noCap}</option>
              </SelectInput>
            </label>
          )}
          {scheduleMode === "manual" && (
            <div className="flex flex-wrap items-center gap-2">
              <SelectInput
                aria-label={scheduleText.interval}
                value={manualOptionValue(manualSchedule)}
                disabled={saving}
                onChange={(event) => setManualSchedule(manualFromOptionValue(event.target.value, manualSchedule))}
              >
                {MANUAL_INTERVAL_HOURS.map((hours) => (
                  <option key={hours} value={`every:${hours}`}>
                    {scheduleText.every(hours)}
                  </option>
                ))}
                <option value="daily">{scheduleText.daily}</option>
              </SelectInput>
              {manualSchedule.kind === "daily" && (
                <input
                  type="time"
                  aria-label={scheduleText.timeLabel}
                  value={formatTimeInputValue(manualSchedule.hour, manualSchedule.minute)}
                  disabled={saving}
                  className={classes(INPUT_CLASSES, "w-auto tabular-nums")}
                  onChange={(event) => {
                    const parsed = parseTimeInputValue(event.target.value) ?? DEFAULT_DAILY_TIME
                    setManualSchedule({ kind: "daily", ...parsed })
                  }}
                />
              )}
            </div>
          )}
        </div>
      </Field>
      {error && <StatusMessage tone="danger" {...error} />}
      <div className="flex justify-end gap-2">
        <Button variant="ghost" disabled={saving} onClick={onDone}>
          {text.discard}
        </Button>
        <Button variant="primary" loading={saving} onClick={() => void save()}>
          {text.save}
        </Button>
      </div>
    </div>
  )
}

/**
 * What checks found, split across Selected / Unreviewed / Discarded as New Items Start says (the source's, else
 * Settings'). Download Selected queues Selected and skips the rest shown; Skip All skips what's shown. Those another
 * type hides stay new.
 */
function NewItems({ source }: { source: WatchedSource }) {
  const { data: options } = useWatchedOptions()
  const { data: presets } = usePresets()
  const rulePresets = useRulePresets(source.newItems.map((item) => item.video))
  const qualityFlow = useWatchedQualityFlow()

  const presetFor = (item: WatchedItem): Preset | null => {
    if (!presets || !isVideoEligibleForQuality(item.video)) return null
    const index = source.newItems.indexOf(item)
    const ruleId = index >= 0 ? rulePresets[index]?.presetId : null
    const id = source.presetId ?? ruleId ?? presets.defaultId
    return presets.presets.find((candidate) => candidate.id === id) ?? null
  }

  return (
    <>
      <TabbedWatchedPicker
        scopeKey={`source:${source.id}`}
        items={source.newItems}
        startsUnreviewed={(item) => itemStartsUnreviewed(item, source, options?.newItemsStart)}
        optionsReady={options !== undefined}
        noun={strings.picker.nouns[nounOf(source)]}
        showUploader={source.kind === "playlist"}
        extraMenuItems={(item) =>
          isVideoEligibleForQuality(item.video)
            ? [
                {
                  label: strings.qualityPicker.chooseQuality,
                  icon: SlidersHorizontal,
                  onSelect: () =>
                    qualityFlow.prompt(
                      [item],
                      presetFor,
                      () => source.cookieSource,
                      async (qualities) =>
                        downloadWatchedItems(
                          source.id,
                          keysOf([item]),
                          [],
                          qualities,
                        ),
                    ),
                },
              ]
            : []
        }
        onDownload={async (picked, skipped) => {
          const askItems = askItemsNeedingQuality(picked, presetFor)
          if (askItems.length === 0) {
            await downloadWatchedItems(source.id, keysOf(picked), keysOf(skipped))
            return
          }
          await qualityFlow.prompt(askItems, presetFor, () => source.cookieSource, async (qualities, includedKeys) => {
            const skippedAsk = new Set(askItems.map(itemKey).filter((k) => !includedKeys.has(k)))
            const finalPicked = picked.filter((item) => !skippedAsk.has(itemKey(item)))
            if (finalPicked.length === 0) return
            await downloadWatchedItems(source.id, keysOf(finalPicked), keysOf(skipped), qualities)
          })
        }}
        onSkipAll={(skipped) => skipWatchedItems(source.id, keysOf(skipped))}
      />
      {qualityFlow.modal}
    </>
  )
}

/** Requires Subscription, folded to start with: locked posts behind a plan, selectable anytime and kept until
 * downloaded, skipped or unlocked by a later check. */
function LockedItems({ source }: { source: WatchedSource }) {
  const sectionKey = `locked:${source.id}`
  const [shown, setShown] = useState(() => watchedMemory.unfoldedSections.get(sectionKey) ?? false)
  const { data: presets } = usePresets()
  const rulePresets = useRulePresets(shown ? source.lockedItems.map((item) => item.video) : [])
  const qualityFlow = useWatchedQualityFlow()

  const presetFor = (item: WatchedItem): Preset | null => {
    if (!presets || !isVideoEligibleForQuality(item.video)) return null
    const index = source.lockedItems.indexOf(item)
    const ruleId = index >= 0 ? rulePresets[index]?.presetId : null
    const id = source.presetId ?? ruleId ?? presets.defaultId
    return presets.presets.find((candidate) => candidate.id === id) ?? null
  }

  return (
    <div className="flex flex-col gap-2">
      <ExpandToggle
        expanded={shown}
        onToggle={() =>
          setShown((open) => {
            const next = !open
            watchedMemory.unfoldedSections.set(sectionKey, next)
            return next
          })
        }
        label={text.requiresSubscription(source.lockedItems.length)}
      />
      {shown && (
        <PlainItemPicker
          scopeKey={`source:${source.id}:locked`}
          bucket="locked"
          items={source.lockedItems}
          allowLocked
          showUploader={source.kind === "playlist"}
          extraMenuItems={(item) =>
            isVideoEligibleForQuality(item.video)
              ? [
                  {
                    label: strings.qualityPicker.chooseQuality,
                    icon: SlidersHorizontal,
                    onSelect: () =>
                      qualityFlow.prompt(
                        [item],
                        presetFor,
                        () => source.cookieSource,
                        async (qualities) => downloadWatchedItems(source.id, keysOf([item]), [], qualities),
                      ),
                  },
                ]
              : []
          }
          actions={({ picked }, run, busy) => (
            <>
              <Button
                variant="ghost"
                disabled={busy || picked.length === 0}
                data-tooltip={text.skipSelectedHint}
                onClick={() => run(() => skipLockedWatchedItems(source.id, keysOf(picked)), picked)}
              >
                {text.skipSelected(picked.length)}
              </Button>
              <Button
                variant="secondary"
                loading={busy}
                disabled={picked.length === 0}
                data-tooltip={text.downloadLockedHint}
                onClick={() =>
                  run(async () => {
                    const askItems = askItemsNeedingQuality(picked, presetFor)
                    if (askItems.length === 0) {
                      return downloadWatchedItems(source.id, keysOf(picked), [])
                    }
                    return qualityFlow.prompt(
                      askItems,
                      presetFor,
                      () => source.cookieSource,
                      async (qualities, includedKeys) => {
                        const skippedAsk = new Set(askItems.map(itemKey).filter((k) => !includedKeys.has(k)))
                        const finalPicked = picked.filter((item) => !skippedAsk.has(itemKey(item)))
                        if (finalPicked.length === 0) return
                        await downloadWatchedItems(source.id, keysOf(finalPicked), [], qualities)
                      },
                    )
                  }, picked)
                }
              >
                {text.downloadSelected(picked.length)}
              </Button>
            </>
          )}
        />
      )}
      {qualityFlow.modal}
    </div>
  )
}

/** Skipped Before, folded to start with: the picker again, keeping any persisted ticks across tab switches and restarts. */
function SkippedItems({ source }: { source: WatchedSource }) {
  const sectionKey = `skipped:${source.id}`
  const [shown, setShown] = useState(() => watchedMemory.unfoldedSections.get(sectionKey) ?? false)
  const { data: presets } = usePresets()
  const rulePresets = useRulePresets(shown ? source.skippedItems.map((item) => item.video) : [])
  const qualityFlow = useWatchedQualityFlow()

  const presetFor = (item: WatchedItem): Preset | null => {
    if (!presets || !isVideoEligibleForQuality(item.video)) return null
    const index = source.skippedItems.indexOf(item)
    const ruleId = index >= 0 ? rulePresets[index]?.presetId : null
    const id = source.presetId ?? ruleId ?? presets.defaultId
    return presets.presets.find((candidate) => candidate.id === id) ?? null
  }

  return (
    <div className="flex flex-col gap-2">
      <ExpandToggle
        expanded={shown}
        onToggle={() =>
          setShown((open) => {
            const next = !open
            watchedMemory.unfoldedSections.set(sectionKey, next)
            return next
          })
        }
        label={text.skipped(source.skippedItems.length)}
      />
      {shown && (
        <PlainItemPicker
          scopeKey={`source:${source.id}:skipped`}
          bucket="skipped"
          items={source.skippedItems}
          allowLocked
          showUploader={source.kind === "playlist"}
          extraMenuItems={(item) =>
            isVideoEligibleForQuality(item.video)
              ? [
                  {
                    label: strings.qualityPicker.chooseQuality,
                    icon: SlidersHorizontal,
                    onSelect: () =>
                      qualityFlow.prompt(
                        [item],
                        presetFor,
                        () => source.cookieSource,
                        async (qualities) => downloadWatchedItems(source.id, keysOf([item]), [], qualities),
                      ),
                  },
                ]
              : []
          }
          actions={({ picked }, run, busy) => (
            <Button
              variant="secondary"
              loading={busy}
              disabled={picked.length === 0}
              onClick={() =>
                run(async () => {
                  const askItems = askItemsNeedingQuality(picked, presetFor)
                  if (askItems.length === 0) {
                    return downloadWatchedItems(source.id, keysOf(picked), [])
                  }
                  return qualityFlow.prompt(
                    askItems,
                    presetFor,
                    () => source.cookieSource,
                    async (qualities, includedKeys) => {
                      const skippedAsk = new Set(askItems.map(itemKey).filter((k) => !includedKeys.has(k)))
                      const finalPicked = picked.filter((item) => !skippedAsk.has(itemKey(item)))
                      if (finalPicked.length === 0) return
                      await downloadWatchedItems(source.id, keysOf(finalPicked), [], qualities)
                    },
                  )
                }, picked)
              }
            >
              {text.downloadSelected(picked.length)}
            </Button>
          )}
        />
      )}
      {qualityFlow.modal}
    </div>
  )
}

/** All New Items: every source's new items in one tabbed picker (plus a Requires Subscription tab in the same tab bar
 * when locked posts exist), each named with its source, taking what the view's height leaves it. */
function AllNewItems({
  sources,
  checkWave,
  disabledSites,
}: {
  sources: readonly WatchedSource[]
  checkWave: CheckWaveSummary | null
  disabledSites: readonly string[]
}) {
  const { data: options } = useWatchedOptions()
  const { data: presets } = usePresets()
  const [actionError, setActionError] = useState<ErrorDescription | null>(null)
  const { holding } = useHeldCheck()
  const newItems = allNewItems(sources, disabledSites)
  const lockedItems = allLockedItems(sources, disabledSites)
  const allCombined = [...newItems, ...lockedItems]
  const rulePresets = useRulePresets(allCombined.map((item) => item.video))
  const qualityFlow = useWatchedQualityFlow()
  if (newItems.length === 0 && lockedItems.length === 0) {
    if (checkWave && holding) return <CheckInProgress wave={checkWave} />
    return <p className="text-fg-secondary">{checkWave ? text.heldCheck.noneYet : text.allNewNone}</p>
  }
  const byId = new Map(sources.map((source) => [source.id, source]))
  const presetFor = (item: SourcedItem): Preset | null => {
    if (!presets || !isVideoEligibleForQuality(item.video)) return null
    const index = allCombined.indexOf(item)
    const ruleId = index >= 0 ? rulePresets[index]?.presetId : null
    const sourcePreset = byId.get(item.sourceId)?.presetId
    const id = sourcePreset ?? ruleId ?? presets.defaultId
    return presets.presets.find((candidate) => candidate.id === id) ?? null
  }
  const cookieFor = (item: SourcedItem): CookieSource | null => byId.get(item.sourceId)?.cookieSource ?? null
  const unfollowSource = async (item: SourcedItem) => {
    setActionError(null)
    try {
      await removeWatchedSource(item.sourceId)
    } catch (caught: unknown) {
      setActionError(describeWatchedError(caught))
    }
  }
  return (
    <Card className="flex min-h-0 flex-col gap-2 p-4">
      {actionError && <StatusMessage tone="danger" {...actionError} />}
      {checkWave && holding && (
        <p className="flex shrink-0 items-center gap-2 rounded-md bg-input px-3 py-2 text-xs text-fg-secondary">
          <Loader2 size={13} className="shrink-0 text-accent motion-safe:animate-spin" aria-hidden />
          {text.heldCheck.joinLater}
        </p>
      )}
      <TabbedWatchedPicker
        scopeKey="allNew"
        fill
        showLayoutControls
        items={newItems}
        startsUnreviewed={(item) =>
          itemStartsUnreviewed(item, byId.get(item.sourceId) ?? { newItemsStart: null }, options?.newItemsStart)
        }
        optionsReady={options !== undefined}
        noun={strings.picker.nouns.item}
        showUploader={false}
        sourceOf={(item: SourcedItem) => item.sourceName}
        extraMenuItems={(item) => [
          ...(isVideoEligibleForQuality(item.video)
            ? [
                {
                  label: strings.qualityPicker.chooseQuality,
                  icon: SlidersHorizontal,
                  onSelect: () =>
                    qualityFlow.prompt(
                      [item],
                      presetFor,
                      cookieFor,
                      async (qualities) =>
                        item.video.fanbox?.locked
                          ? downloadLockedWatchedItems(keysOf([item]), qualities)
                          : downloadNewWatchedItems(keysOf([item]), [], qualities),
                    ),
                },
              ]
            : []),
          {
            ...allNewUnfollowMenuItem(item, () => void unfollowSource(item)),
            icon: Trash2,
          },
        ]}
        lockedTab={
          lockedItems.length > 0
            ? {
                items: lockedItems,
                onDownload: async (picked) => {
                  const askItems = askItemsNeedingQuality(picked, presetFor)
                  if (askItems.length === 0) {
                    await downloadLockedWatchedItems(keysOf(picked))
                    return
                  }
                  await qualityFlow.prompt(askItems, presetFor, cookieFor, async (qualities, includedKeys) => {
                    const skippedAsk = new Set(askItems.map(itemKey).filter((k) => !includedKeys.has(k)))
                    const finalPicked = picked.filter((item) => !skippedAsk.has(itemKey(item)))
                    if (finalPicked.length > 0) {
                      await downloadLockedWatchedItems(keysOf(finalPicked), qualities)
                    }
                  })
                },
                onSkipSelected: (picked) => skipLockedAllWatchedItems(keysOf(picked)),
              }
            : undefined
        }
        onDownload={async (picked, skipped) => {
          const askItems = askItemsNeedingQuality(picked, presetFor)
          if (askItems.length === 0) {
            await downloadNewWatchedItems(keysOf(picked), keysOf(skipped))
            return
          }
          await qualityFlow.prompt(askItems, presetFor, cookieFor, async (qualities, includedKeys) => {
            const skippedAsk = new Set(askItems.map(itemKey).filter((k) => !includedKeys.has(k)))
            const finalPicked = picked.filter((item) => !skippedAsk.has(itemKey(item)))
            if (finalPicked.length > 0) {
              await downloadNewWatchedItems(keysOf(finalPicked), keysOf(skipped), qualities)
            }
          })
        }}
        onSkipAll={(skipped) => skipNewWatchedItems(keysOf(skipped))}
      />
      {qualityFlow.modal}
    </Card>
  )
}

const EMPTY_WATCHED_ITEMS: readonly WatchedItem[] = []

interface TabbedWatchedPickerProps<Item extends WatchedItem> {
  scopeKey: string
  items: readonly Item[]
  startsUnreviewed: (item: Item) => boolean
  optionsReady: boolean
  noun: readonly [string, string]
  showUploader: boolean
  sourceOf?: (item: Item) => string
  extraMenuItems?: (item: Item) => readonly MenuItem[]
  fill?: boolean
  /** Whether to show layout/size controls in the toolbar (true in All New Items; omitted in SourceCard where the
   * top-level Watched header owns them). */
  showLayoutControls?: boolean
  lockedTab?: {
    items: readonly Item[]
    onDownload: (picked: Item[]) => Promise<unknown>
    onSkipSelected: (picked: Item[]) => Promise<unknown>
  }
  onDownload: (picked: Item[], skipped: Item[]) => Promise<unknown>
  onSkipAll: (skipped: readonly Item[]) => Promise<unknown>
}

/**
 * Watched new-items picker sharing ListingPicker's toolbar, Hide Downloaded, Undo, and tabs (Selected, Unreviewed for
 * start-unticked items, Discarded, and optionally Requires Subscription in All New Items).
 */
function TabbedWatchedPicker<Item extends WatchedItem>({
  scopeKey,
  items,
  startsUnreviewed,
  optionsReady,
  noun,
  showUploader,
  sourceOf,
  extraMenuItems,
  fill = false,
  showLayoutControls = false,
  lockedTab,
  onDownload,
  onSkipAll,
}: TabbedWatchedPickerProps<Item>) {
  const [chosenTab, setChosenTab] = useState<WatchedAllTab | null>(() => watchedMemory.tabs.get(scopeKey) ?? null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const { layout, change: changeLayout } = usePickerLayout("watched")

  const chooseTab = (tab: WatchedAllTab | null) => {
    setChosenTab(tab)
    if (tab === null) watchedMemory.tabs.delete(scopeKey)
    else watchedMemory.tabs.set(scopeKey, tab)
  }

  const onPersistError = (caught: unknown) => setError(describeWatchedError(caught))
  const tabTicks = useWatchedTabTicks(scopeKey, items, startsUnreviewed, onPersistError)

  const visible = layout.hideDownloaded ? items.filter((item) => !isKnown(item)) : items
  const newTypes = useTypeFilter(visible, {
    get: () => watchedMemory.types.get(scopeKey) ?? "all",
    set: (next) => watchedMemory.types.set(scopeKey, next),
  })
  const shown = newTypes.shown
  const itemsOfActiveType = ofType(items, newTypes.type)
  const hidden = items.length - shown.length
  const showUnreviewed = items.some(startsUnreviewed)
  const { selected, unreviewed, discarded } = splitByTabs(shown, tabTicks.overrides, startsUnreviewed)
  const titleOf = new Map(items.map((item) => [itemKey(item), item.video.title]))

  const lockedItems = lockedTab?.items ?? (EMPTY_WATCHED_ITEMS as readonly Item[])
  const lockedTicks = useWatchedPickedSet("locked", lockedItems, onPersistError)
  const lockedTypes = useTypeFilter(lockedItems, {
    get: () => watchedMemory.types.get(`${scopeKey}:locked`) ?? "all",
    set: (next) => watchedMemory.types.set(`${scopeKey}:locked`, next),
  })
  const lockedShown = lockedTypes.shown
  const lockedHidden = lockedItems.length - lockedShown.length
  const lockedPicked = lockedShown.filter((item) => isSelectable(item, true) && lockedTicks.pickedSet.has(itemKey(item)))

  const activeTab = resolveActiveTab(chosenTab, {
    selectedCount: selected.length,
    showUnreviewed,
    unreviewedCount: unreviewed.length,
    hasLocked: lockedItems.length > 0,
  })

  useEffect(() => {
    if (!optionsReady || activeTab !== "unreviewed") return
    let seen = watchedMemory.seenUnreviewed.get(scopeKey)
    if (!seen) {
      seen = new Set()
      watchedMemory.seenUnreviewed.set(scopeKey, seen)
    }
    for (const item of unreviewed) seen.add(itemKey(item))
  }, [optionsReady, activeTab, unreviewed, scopeKey])

  const tabOptions = [
    {
      value: "selected" as const,
      label: strings.picker.typeCount(strings.picker.tabs.selected, selected.length),
      hint: strings.picker.tabHints.selected,
    },
    ...(showUnreviewed
      ? [
          {
            value: "unreviewed" as const,
            label: strings.picker.typeCount(strings.picker.tabs.unreviewed, unreviewed.length),
            hint: strings.picker.tabHints.unreviewed,
          },
        ]
      : []),
    {
      value: "discarded" as const,
      label: strings.picker.typeCount(strings.picker.tabs.discarded, discarded.length),
      hint: strings.picker.tabHints.discarded,
    },
    ...(lockedItems.length > 0
      ? [
          {
            value: "locked" as const,
            label: text.allNewTabs.locked(activeTab === "locked" ? lockedShown.length : lockedItems.length),
            hint: text.allNewTabHints.locked,
          },
        ]
      : []),
  ]

  const tabControl = (
    <SegmentedControl<WatchedAllTab>
      label={strings.picker.tab}
      options={tabOptions}
      value={activeTab}
      onChange={chooseTab}
    />
  )

  const tick = (item: Item, on: boolean) => {
    if (chosenTab === null) chooseTab(activeTab)
    setError(null)
    tabTicks.apply([item], on ? "selected" : "discarded")
  }

  async function confirmUnreviewedIfNeeded(kind: "download" | "skip"): Promise<boolean> {
    const seen = watchedMemory.seenUnreviewed.get(scopeKey) ?? EMPTY_SEEN
    const unseen = unseenUnreviewed(unreviewed, seen, activeTab === "unreviewed")
    if (unseen.length === 0) return true
    return confirmWithUser({
      title: text.unreviewedConfirm.title(unseen.length),
      message:
        kind === "download"
          ? text.unreviewedConfirm.downloadMessage(unseen.length, noun)
          : text.unreviewedConfirm.skipAllMessage(unseen.length, noun),
      confirmLabel: kind === "download" ? text.unreviewedConfirm.downloadConfirm : text.unreviewedConfirm.skipAllConfirm,
      cancelLabel: strings.dialogs.cancel,
    })
  }

  async function runNew(kind: "download" | "skip", acted: readonly Item[], action: () => Promise<unknown>) {
    if (!(await confirmUnreviewedIfNeeded(kind))) return
    setBusy(true)
    setError(null)
    try {
      await action()
      tabTicks.clearActed(acted)
      chooseTab(null)
      watchedMemory.seenUnreviewed.delete(scopeKey)
    } catch (caught) {
      if (!isCancelled(caught)) setError(describeWatchedError(caught))
    } finally {
      setBusy(false)
    }
  }

  async function runLocked(acted: readonly Item[], action: () => Promise<unknown>) {
    setBusy(true)
    setError(null)
    try {
      await action()
      lockedTicks.clearActed(acted)
    } catch (caught) {
      if (!isCancelled(caught)) setError(describeWatchedError(caught))
    } finally {
      setBusy(false)
    }
  }

  if (activeTab === "locked" && lockedTab && lockedItems.length > 0) {
    const lockedSelectAll = tabSelectAllState(lockedShown, (item) => lockedTicks.pickedSet.has(itemKey(item)), true)
    return (
      <div className={classes("flex flex-col gap-2", fill && "min-h-0")}>
        <PickerToolbar
          selectAll={{
            label: text.selectAll,
            checked: lockedSelectAll.allSelected,
            indeterminate: lockedSelectAll.indeterminate,
            disabled: busy || lockedSelectAll.selectable.length === 0,
            onChange: (ticked) => {
              setError(null)
              lockedTicks.setPicked(lockedSelectAll.selectable, ticked)
            },
          }}
          count={joinDetails([
            text.selected(lockedPicked.length, lockedShown.length),
            lockedHidden > 0 && strings.picker.hidden(lockedHidden),
          ])}
          typeFilter={{
            counts: lockedTypes.counts,
            value: lockedTypes.type,
            onChange: lockedTypes.choose,
            disabled: busy,
          }}
          tabs={tabControl}
          layout={showLayoutControls ? layout : undefined}
          onLayoutChange={showLayoutControls ? changeLayout : undefined}
        />
        <ListedItems
          key="locked"
          items={lockedShown}
          layout={layout}
          allowLocked
          showUploader={showUploader}
          sourceOf={sourceOf}
          extraMenuItems={extraMenuItems}
          isSelected={(item) => lockedTicks.pickedSet.has(itemKey(item))}
          disabled={busy}
          onSelect={(item, on) => {
            setError(null)
            lockedTicks.setPicked([item], on)
          }}
          onSelectMany={(batch, on) => {
            setError(null)
            lockedTicks.setPicked(batch, on)
          }}
          fill={fill}
        />
        {error && <StatusMessage tone="danger" {...error} />}
        <div className="flex justify-end gap-2">
          <Button
            variant="ghost"
            disabled={busy || lockedPicked.length === 0}
            data-tooltip={text.skipSelectedHint}
            onClick={() => void runLocked(lockedPicked, () => lockedTab.onSkipSelected(lockedPicked))}
          >
            {text.skipSelected(lockedPicked.length)}
          </Button>
          <Button
            variant="primary"
            loading={busy}
            disabled={lockedPicked.length === 0}
            data-tooltip={text.downloadLockedHint}
            onClick={() => void runLocked(lockedPicked, () => lockedTab.onDownload(lockedPicked))}
          >
            {text.downloadSelected(lockedPicked.length)}
          </Button>
        </div>
      </div>
    )
  }

  const newTab = activeTab === "locked" ? "selected" : activeTab
  const tabItems = newTab === "selected" ? selected : newTab === "unreviewed" ? unreviewed : discarded
  const selectAll = tabSelectAllState(tabItems, () => newTab === "selected")

  return (
    <div className={classes("flex flex-col gap-2", fill && "min-h-0")}>
      <PickerToolbar
        selectAll={{
          label: strings.picker.selectAllTab[newTab],
          checked: selectAll.allSelected,
          indeterminate: selectAll.indeterminate,
          disabled: busy || selectAll.selectable.length === 0,
          onChange: (on) => {
            if (chosenTab === null) chooseTab(newTab)
            setError(null)
            tabTicks.apply(tabItems, on ? "selected" : "discarded")
          },
        }}
        count={joinDetails([
          strings.picker.shownCount(shown.length, noun),
          hidden > 0 && strings.picker.hidden(hidden),
        ])}
        undo={{
          change: tabTicks.undo.at(-1),
          titleOf,
          disabled: busy,
          onUndo: () => {
            setError(null)
            tabTicks.undoLast()
          },
        }}
        typeFilter={{
          counts: newTypes.counts,
          value: newTypes.type,
          onChange: newTypes.choose,
          disabled: busy,
        }}
        tabs={tabControl}
        hideDownloaded={{
          pressed: layout.hideDownloaded,
          disabled: busy,
          onChange: (hideDownloaded) => changeLayout((latest) => ({ ...latest, hideDownloaded })),
        }}
        layout={showLayoutControls ? layout : undefined}
        onLayoutChange={showLayoutControls ? changeLayout : undefined}
      />
      {items.length === 0 ? (
        <p className="text-fg-secondary">{text.allNewNone}</p>
      ) : shown.length === 0 ? (
        <p className="text-fg-secondary">{strings.picker.allHiddenHere}</p>
      ) : tabItems.length === 0 ? (
        <p className="text-fg-secondary">
          {newTab === "selected"
            ? showUnreviewed
              ? strings.picker.emptyTabs.selectedWithUnreviewed
              : strings.picker.emptyTabs.selected
            : strings.picker.emptyTabs[newTab]}
        </p>
      ) : (
        <ListedItems
          key={newTab}
          items={tabItems}
          layout={layout}
          showUploader={showUploader}
          sourceOf={sourceOf}
          extraMenuItems={extraMenuItems}
          isSelected={() => newTab === "selected"}
          disabled={busy}
          onSelect={tick}
          onSelectMany={(batch, on) => {
            if (chosenTab === null) chooseTab(activeTab)
            setError(null)
            tabTicks.apply(batch, on ? "selected" : "discarded")
          }}
          fill={fill}
        />
      )}
      {error && <StatusMessage tone="danger" {...error} />}
      {items.length > 0 && (
        <div className="flex justify-end gap-2">
          <Button
            variant="ghost"
            disabled={busy || itemsOfActiveType.length === 0}
            data-tooltip={text.skipAllHint}
            onClick={() => void runNew("skip", itemsOfActiveType, () => onSkipAll(itemsOfActiveType))}
          >
            {text.skipAll}
          </Button>
          <Button
            variant="primary"
            loading={busy}
            disabled={selected.length === 0}
            data-tooltip={text.downloadSelectedHint}
            onClick={() =>
              void runNew(
                "download",
                [...selected, ...watchedSkipTargets(itemsOfActiveType, selected)],
                () => onDownload(selected, watchedSkipTargets(itemsOfActiveType, selected)),
              )
            }
          >
            {text.downloadSelected(selected.length)}
          </Button>
        </div>
      )}
    </div>
  )
}

interface PlainItemPickerProps<Item extends WatchedItem> {
  scopeKey: string
  bucket: "locked" | "skipped"
  items: readonly Item[]
  /** Lets locked posts be ticked (Requires Subscription and Skipped Before). */
  allowLocked?: boolean
  showUploader: boolean
  extraMenuItems?: (item: Item) => readonly MenuItem[]
  /** The buttons under the items, given those shown (the type filter's) and which of them are ticked, a way to run an
   * action (which shows its error, and clears ticks for `acted` once done) and whether one runs. */
  actions: (
    shownItems: ShownItems<Item>,
    run: (action: () => Promise<unknown>, acted: readonly Item[]) => void,
    busy: boolean,
  ) => ReactNode
}

/** The items a picker shows, ticked or not. */
interface ShownItems<Item> {
  shown: readonly Item[]
  picked: Item[]
  unpicked: Item[]
}

/** Plain opt-in picker for Requires Subscription and Skipped Before on each source card. */
function PlainItemPicker<Item extends WatchedItem>({
  scopeKey,
  bucket,
  items,
  allowLocked = false,
  showUploader,
  extraMenuItems,
  actions,
}: PlainItemPickerProps<Item>) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const { layout } = usePickerLayout("watched")
  const types = useTypeFilter(items, {
    get: () => watchedMemory.types.get(scopeKey) ?? "all",
    set: (next) => watchedMemory.types.set(scopeKey, next),
  })
  const shown = types.shown
  const pickedState = useWatchedPickedSet(bucket, items, (caught) => setError(describeWatchedError(caught)))
  const isTicked = (item: Item) => isSelectable(item, allowLocked) && pickedState.pickedSet.has(itemKey(item))
  const picked = shown.filter(isTicked)
  const unpicked = shown.filter((item) => !isTicked(item))
  const selectAll = tabSelectAllState(shown, isTicked, allowLocked)
  const hidden = items.length - shown.length

  const tick = (item: Item, on: boolean) => {
    setError(null)
    pickedState.setPicked([item], on)
  }

  const run = (action: () => Promise<unknown>, acted: readonly Item[]) => {
    setBusy(true)
    setError(null)
    action()
      .then(() => pickedState.clearActed(acted))
      .catch((caught: unknown) => {
        if (!isCancelled(caught)) setError(describeWatchedError(caught))
      })
      .finally(() => setBusy(false))
  }

  return (
    <div className="flex flex-col gap-2">
      <PickerToolbar
        selectAll={{
          label: text.selectAll,
          checked: selectAll.allSelected,
          indeterminate: selectAll.indeterminate,
          disabled: busy || selectAll.selectable.length === 0,
          onChange: (ticked) => {
            setError(null)
            pickedState.setPicked(selectAll.selectable, ticked)
          },
        }}
        count={joinDetails([text.selected(picked.length, shown.length), hidden > 0 && strings.picker.hidden(hidden)])}
        typeFilter={{ counts: types.counts, value: types.type, onChange: types.choose, disabled: busy }}
      />
      <ListedItems
        items={shown}
        layout={layout}
        allowLocked={allowLocked}
        showUploader={showUploader}
        extraMenuItems={extraMenuItems}
        isSelected={isTicked}
        disabled={busy}
        onSelect={tick}
        onSelectMany={(batch, on) => {
          setError(null)
          pickedState.setPicked(batch, on)
        }}
      />
      {error && <StatusMessage tone="danger" {...error} />}
      <div className="flex justify-end gap-2">{actions({ shown, picked, unpicked }, run, busy)}</div>
    </div>
  )
}

function useWatchedQualityFlow() {
  const [state, setState] = useState<{
    queue: readonly WatchedItem[]
    presets: readonly (Preset | null)[]
    cookies: readonly (CookieSource | null)[]
    index: number
    qualities: ItemQuality[]
    includedKeys: Set<string>
    onDone: (qualities: ItemQuality[], includedKeys: ReadonlySet<string>) => Promise<unknown>
    resolve: () => void
    reject: (reason: unknown) => void
  } | null>(null)

  const prompt = <Item extends WatchedItem>(
    queue: readonly Item[],
    presetFor: (item: Item) => Preset | null,
    cookieFor: (item: Item) => CookieSource | null,
    onDone: (qualities: ItemQuality[], includedKeys: ReadonlySet<string>) => Promise<unknown>,
  ): Promise<void> => {
    if (queue.length === 0) return Promise.resolve()
    return new Promise((resolve, reject) => {
      setState({
        queue,
        presets: queue.map(presetFor),
        cookies: queue.map(cookieFor),
        index: 0,
        qualities: [],
        includedKeys: new Set(),
        onDone,
        resolve,
        reject,
      })
    })
  }

  const currentItem = state ? state.queue[state.index] : null
  const modal =
    state && currentItem ? (
      <QualityPickerModal
        video={currentItem.video}
        basePreset={state.presets[state.index] ?? null}
        cookieSource={state.cookies[state.index] ?? null}
        isOverwrite={currentItem.lastDownload !== null}
        batchProgress={state.queue.length > 1 ? { current: state.index + 1, total: state.queue.length } : null}
        onSkip={
          state.queue.length > 1
            ? () => {
                const next = state.index + 1
                if (next < state.queue.length) {
                  setState({ ...state, index: next })
                } else {
                  const { onDone, qualities, includedKeys, resolve, reject } = state
                  setState(null)
                  if (includedKeys.size > 0) {
                    void onDone(qualities, includedKeys).then(resolve, reject)
                  } else {
                    reject({ kind: "cancelled" })
                  }
                }
              }
            : undefined
        }
        onConfirm={async (selection: QualitySelection) => {
          const nextQualities = [
            ...state.qualities,
            { site: currentItem.video.site, videoId: currentItem.video.videoId, quality: selection },
          ]
          const nextIncluded = new Set(state.includedKeys)
          nextIncluded.add(itemKey(currentItem))
          const next = state.index + 1
          if (next < state.queue.length) {
            setState({ ...state, index: next, qualities: nextQualities, includedKeys: nextIncluded })
          } else {
            const { onDone, resolve } = state
            setState(null)
            await onDone(nextQualities, nextIncluded)
            resolve()
          }
        }}
        onClose={() => {
          const { reject } = state
          setState(null)
          reject({ kind: "cancelled" })
        }}
      />
    ) : null

  return { prompt, modal }
}

function keysOf(items: readonly WatchedItem[]): ItemKey[] {
  return items.map(({ video }) => ({ site: video.site, videoId: video.videoId }))
}
