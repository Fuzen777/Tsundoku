import { useEffect, useRef, useState, type ReactNode } from "react"
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  Eye,
  FolderOpen,
  History,
  Link,
  Pencil,
  Play,
  RefreshCw,
  Trash2,
} from "lucide-react"
import {
  checkWatchedSource,
  checkWatchedSources,
  confirmWithUser,
  downloadLockedWatchedItems,
  downloadNewWatchedItems,
  downloadWatchedItems,
  editWatchedSource,
  keptThumbnailUrl,
  openDownload,
  openWebPage,
  pickFolder,
  removeWatchedSource,
  showDownloadInFolder,
  skipLockedAllWatchedItems,
  skipLockedWatchedItems,
  skipNewWatchedItems,
  skipWatchedItems,
} from "../api"
import { describeUnpacking, UNPACKING_CHOICES, type UnpackingChoice } from "../archives"
import type { HistoryVideo } from "../bindings/HistoryVideo"
import type { ItemKey } from "../bindings/ItemKey"
import type { NewItemsStart } from "../bindings/NewItemsStart"
import type { WatchedGroup } from "../bindings/WatchedGroup"
import type { WatchedItem } from "../bindings/WatchedItem"
import type { WatchedShow } from "../bindings/WatchedShow"
import type { WatchedSort } from "../bindings/WatchedSort"
import type { WatchedSource } from "../bindings/WatchedSource"
import { GroupedList } from "../components/ArrangedList"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { Collapsible } from "../components/Collapsible"
import { ContextMenu } from "../components/ContextMenu"
import { EmptyState } from "../components/EmptyState"
import { FailureFixes } from "../components/FailureFixes"
import { Field, SelectInput, TextInput } from "../components/Field"
import { IconButton } from "../components/IconButton"
import { ExpandToggle } from "../components/LinkButton"
import { ListedItems } from "../components/ListingPicker"
import { Menu, type MenuItem } from "../components/Menu"
import { Page } from "../components/Page"
import { PickerToolbar } from "../components/PickerToolbar"
import { PickerViewControls } from "../components/PickerViewControls"
import { PresentItem } from "../components/PresentItem"
import { ProgressBar } from "../components/ProgressBar"
import { SegmentedControl } from "../components/SegmentedControl"
import { SourcePicture } from "../components/SourcePicture"
import { SourcePictureField } from "../components/SourcePictureField"
import { StatusMessage } from "../components/StatusMessage"
import { classes } from "../components/styles"
import { Thumbnail } from "../components/Thumbnail"
import { useCopyLink } from "../copyLink"
import {
  describeHistoryError,
  describePreviewError,
  describeWatchedError,
  fixFor,
  type ErrorDescription,
} from "../errors"
import { useFoldedGroups } from "../foldedGroups"
import { formatDay, formatRoughAge, formatTimeAgo, joinDetails } from "../format"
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
import {
  useDoubleClickPreviews,
  useLatestWatchedDownloads,
  usePaused,
  usePickerLayout,
  usePresets,
  useWatchedArrangement,
  useWatchedOptions,
  useWatchedSources,
} from "../queries"
import { setViewingWatchedSources, useWatchedProgress } from "../queueEvents"
import { strings } from "../strings"
import { useContextMenu } from "../useContextMenu"
import { useTypeFilter } from "../useTypeFilter"
import { useWatchedScheduleStatus } from "../watchedSchedule"
import {
  allLockedItems,
  allNewItems,
  arrangeSources,
  isExpanded,
  NEW_ITEMS_STARTS,
  newCount,
  sourceName,
  stripShape,
  WATCHED_SORTS,
  type SourcedItem,
} from "../watchedSources"
import { useWatchedPickedSet, useWatchedTabTicks, watchedMemory } from "../watchedTicks"

const text = strings.watched

const SHOWS: readonly WatchedShow[] = ["sources", "allNew"]
const GROUP_OPTIONS = (["none", "site"] as const satisfies readonly WatchedGroup[]).map((group) => ({
  value: group,
  label: text.groups[group],
}))

const EMPTY_SEEN: ReadonlySet<string> = new Set()

/**
 * The watched channels, playlists and accounts: a card each, as many side by side as the width fits, grouped by site and
 * sorted as the toolbar says, the ones whose last check failed first under Needs Attention. A card folds to its summary,
 * and starts open while it has new items. All New Items shows every source's new items in one picker instead, across
 * the whole width.
 */
export function WatchedView() {
  const { data: sources = [] } = useWatchedSources()
  const { arrangement, ready, change, error: arrangeError } = useWatchedArrangement()
  const { layout: watchedLayout, change: changeWatchedLayout } = usePickerLayout("watched")
  const [expansion, setExpansion] = useState(watchedMemory.expansion)
  const folds = useFoldedGroups("watched")
  const [error, setError] = useState<ErrorDescription | null>(null)
  const { groups, headings } = arrangeSources(sources, arrangement)
  const shown = groups.flatMap((group) => group.items)
  const { data: watchedOptions } = useWatchedOptions()
  const { data: paused = NOTHING_PAUSED } = usePaused()
  const waiting = allNewItems(sources).length
  const showingAll = arrangement.show === "allNew"
  const scheduleStatus = useWatchedScheduleStatus(watchedOptions?.schedule, sources, paused.watched)

  useEffect(() => {
    setViewingWatchedSources(!showingAll)
    return () => setViewingWatchedSources(false)
  }, [showingAll])

  const choose = (update: (current: ReadonlyMap<number, boolean>) => ReadonlyMap<number, boolean>) =>
    setExpansion((current) => {
      const next = update(current)
      watchedMemory.expansion = next
      return next
    })
  const toggle = (source: WatchedSource) =>
    choose((current) => new Map(current).set(source.id, !isExpanded(source, current)))
  // Expand All also unfolds the folded headings, so every card it opens shows; Collapse All folds the cards only.
  const anyFolded =
    shown.some((source) => !isExpanded(source, expansion)) ||
    (headings && groups.some((group) => folds.isFolded(group.key)))
  const setAll = (open: boolean) => {
    choose(() => new Map(shown.map((source) => [source.id, open])))
    if (open) folds.unfoldAll()
  }

  const check = (ids: number[]) => {
    setError(null)
    checkWatchedSources(ids).catch((caught: unknown) => setError(describeWatchedError(caught)))
  }
  const allChecking = sources.every((source) => source.checking)
  const card = (source: WatchedSource) => (
    <SourceCard source={source} expanded={isExpanded(source, expansion)} onToggle={() => toggle(source)} />
  )

  const actions = sources.length > 0 && (
    <>
      {scheduleStatus && (
        <span
          className={classes("text-xs tabular-nums", scheduleStatus.paused ? "text-warning" : "text-fg-muted")}
          data-tooltip={scheduleStatus.paused ? text.schedule.pausedHint : undefined}
        >
          {scheduleStatus.text}
        </span>
      )}
      <Button
        size="sm"
        variant="secondary"
        disabled={allChecking}
        data-tooltip={text.checkAllHint}
        onClick={() => check(shown.map((source) => source.id))}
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
    >
      {sources.length === 0 ? (
        <EmptyState icon={Eye} title={text.emptyTitle} body={text.emptyBody} />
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
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => setAll(anyFolded)}>
                  {anyFolded ? text.expandAll : text.collapseAll}
                </Button>
              </>
            )}
          </div>
          {arrangeError && <StatusMessage tone="danger" {...arrangeError} />}
          {error && <StatusMessage tone="danger" {...error} />}
          {showingAll ? (
            <AllNewItems sources={sources} />
          ) : (
            <GroupedList
              view="watched"
              groups={groups}
              grouped={headings}
              folds={folds}
              keyOf={(source) => source.id}
              headingExtra={(group) => <GroupNewCount sources={group.items} />}
              groupActions={(group) => [
                {
                  label: text.checkGroup(group.label),
                  icon: RefreshCw,
                  inline: true,
                  disabled: group.items.every((source) => source.checking),
                  onSelect: () => check(group.items.map((source) => source.id)),
                },
              ]}
              renderItem={card}
              // As many columns as fit at 40 rem or more each, so every group's cards are as wide; an opened card grows
              // taller in its place, the cards beside it keeping their height.
              renderItems={(items) => (
                <div className="grid grid-cols-[repeat(auto-fill,minmax(min(40rem,100%),1fr))] items-start gap-3">
                  {items.map((source) => (
                    <PresentItem key={source.id} itemKey={source.id}>
                      {card(source)}
                    </PresentItem>
                  ))}
                </div>
              )}
            />
          )}
        </div>
      )}
    </Page>
  )
}

/** After a group's name and count: how many new items wait in it. Check All Under it follows as its icon. */
function GroupNewCount({ sources }: { sources: readonly WatchedSource[] }) {
  const waiting = newCount(sources)
  return (
    waiting > 0 && <span className="shrink-0 text-xs font-medium text-accent tabular-nums">{text.groupNew(waiting)}</span>
  )
}

interface SourceCardProps {
  source: WatchedSource
  expanded: boolean
  onToggle: () => void
}

/**
 * A source: its chevron, picture, name, kind and site, and what checks found, with its actions on the right. Open, it
 * shows where it saves, its new items and what was skipped before. A failed check's message and the editor show either
 * way.
 */
function SourceCard({ source, expanded, onToggle }: SourceCardProps) {
  const { data: presets } = usePresets()
  const { showWatchedDownloads } = useAppActions()
  const copyLink = useCopyLink()
  const menu = useContextMenu()
  const [editing, setEditing] = useState<false | "edit" | "rename">(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const presetName = presets?.presets.find((preset) => preset.id === source.presetId)?.name
  const Chevron = expanded ? ChevronDown : ChevronRight
  const hasItems =
    source.newItems.length > 0 || source.lockedItems.length > 0 || source.skippedItems.length > 0
  const name = sourceName(source)

  const act = (action: () => Promise<unknown>) => {
    setError(null)
    action().catch((caught: unknown) => setError(describeWatchedError(caught)))
  }

  async function remove() {
    const confirmed = await confirmWithUser({
      title: text.removeTitle,
      message: text.removeMessage(name),
      confirmLabel: text.removeConfirm,
      cancelLabel: strings.dialogs.cancel,
    })
    if (confirmed) await removeWatchedSource(source.id)
  }

  const check = () => act(() => checkWatchedSource(source.id))
  const moreItems: MenuItem[] = [
    { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(source.url)) },
    { label: text.rename, icon: Pencil, onSelect: () => setEditing("rename") },
    { label: text.remove, icon: Trash2, danger: true, onSelect: () => act(remove) },
  ]
  const cardMenuItems = (): MenuItem[] => [
    ...(!source.checking ? [{ label: text.checkNow, icon: RefreshCw, onSelect: check }] : []),
    ...(source.downloadedCount > 0
      ? [{ label: text.showInHistory, icon: History, onSelect: () => showWatchedDownloads(source.id) }]
      : []),
    { label: strings.openLink, icon: ExternalLink, onSelect: () => act(() => openWebPage(source.url)) },
    { label: strings.copyLink.label, icon: Link, onSelect: () => copyLink(source.url) },
    { label: text.edit, icon: Pencil, onSelect: () => setEditing("edit") },
    { label: text.rename, icon: Pencil, onSelect: () => setEditing("rename") },
    { label: text.remove, icon: Trash2, danger: true, onSelect: () => act(remove) },
  ]
  const checkProgress = useWatchedProgress(source)
  const checkingDisplay = useListingProgressDisplay(checkProgress, source.kind, text.checking)
  return (
    <Card className="flex flex-col gap-3 p-4">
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
            <span className="truncate font-semibold" data-tooltip={name}>
              {name}
            </span>
            <span className="truncate text-xs text-fg-secondary">
              {joinDetails([strings.picker.kinds[source.kind], source.siteName])}
            </span>
            <SourceSummary source={source} checkingLabel={checkingDisplay.text} />
            {expanded && (
              <span className="truncate text-xs text-fg-muted" data-tooltip={source.folder ?? undefined}>
                {joinDetails([
                  source.folder ? text.savesIn(source.folder) : text.savesByRules,
                  presetName && text.startsAs(presetName),
                  source.newItemsStart && text.newItemsStartLine[source.newItemsStart],
                  source.unpack && describeUnpacking(source.unpack),
                ])}
              </span>
            )}
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-1">
          <IconButton
            label={source.checking ? text.checking : text.checkNow}
            icon={RefreshCw}
            variant="secondary"
            disabled={source.checking}
            onClick={check}
          />
          <IconButton
            label={text.showInHistory}
            icon={History}
            disabled={source.downloadedCount === 0}
            onClick={() => showWatchedDownloads(source.id)}
          />
          <IconButton label={text.edit} icon={Pencil} onClick={() => setEditing((shown) => (shown ? false : "edit"))} />
          <Menu label={text.moreActions} items={moreItems} />
        </div>
      </div>
      {source.checking && <ProgressBar value={checkingDisplay.fraction} label={checkingDisplay.text} />}
      {menu.at && (
        <ContextMenu label={strings.tiles.menu(name)} items={cardMenuItems()} at={menu.at} onClose={menu.close} />
      )}
      {/* Folding and unfolding slide (Collapsible). */}
      <Collapsible open={!expanded && source.downloadedCount > 0} gap={3}>
        {/* Under the name, past the chevron and the picture (a playlist's is wider). */}
        <LatestDownloads sourceId={source.id} className={source.kind === "playlist" ? "pl-34" : "pl-24"} />
      </Collapsible>
      {source.lastError && !source.checking && (
        <StatusMessage tone="danger" {...describePreviewError(source.lastError)}>
          {fixFor(source.lastError) && <FailureFixes error={source.lastError} onRetry={check} />}
        </StatusMessage>
      )}
      {error && <StatusMessage tone="danger" {...error} />}
      {editing && <SourceEditor source={source} focusName={editing === "rename"} onDone={() => setEditing(false)} />}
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
  const [error, setError] = useState<ErrorDescription | null>(null)
  const open = (downloadId: number) => {
    setError(null)
    openDownload(downloadId).catch((caught: unknown) => setError(describeHistoryError(caught)))
  }
  const showInFolder = (downloadId: number) => {
    setError(null)
    showDownloadInFolder(downloadId).catch((caught: unknown) => setError(describeHistoryError(caught)))
  }
  return (
    <>
      <ul
        aria-label={text.latestDownloads}
        className={classes("flex h-12 flex-wrap gap-x-1.5 gap-y-4 overflow-hidden", className)}
      >
        {videos.map((video) => (
          <LatestDownload key={video.id} video={video} onOpen={open} onShowInFolder={showInFolder} />
        ))}
      </ul>
      {error && <StatusMessage tone="danger" {...error} />}
    </>
  )
}

/** A picture in the strip: the thumbnail kept in the data folder, else the site's; dimmed when its file is gone. */
function LatestDownload({
  video,
  onOpen,
  onShowInFolder,
}: {
  video: HistoryVideo
  onOpen: (downloadId: number) => void
  onShowInFolder: (downloadId: number) => void
}) {
  const { lastDownload } = video
  const { previewFile } = useAppActions()
  const doubleClickPreview = useDoubleClickPreviews()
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
        onClick={() => (doubleClickPreview ? openBuiltInPreview() : onOpen(lastDownload.id))}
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

/** "Checked 2 hours ago · 3 new · 12 downloaded · 2 skipped · Last post 3 weeks ago", the new items in the accent. */
function SourceSummary({ source, checkingLabel }: { source: WatchedSource; checkingLabel: string }) {
  const waiting = source.newItems.length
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
          <span className={waiting > 0 ? "font-medium text-accent" : undefined}>{text.newCount(waiting)}</span>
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
  const nameInput = useRef<HTMLInputElement>(null)
  const [customName, setCustomName] = useState(source.customName ?? "")
  const [picture, setPicture] = useState(() => pictureDraftOf(source))
  const [folder, setFolder] = useState(source.folder ?? "")
  const [presetId, setPresetId] = useState(source.presetId ?? "")
  const [newItemsStart, setNewItemsStart] = useState<NewItemsChoice>(source.newItemsStart ?? "default")
  const [unpack, setUnpack] = useState<UnpackingChoice>(source.unpack ?? "default")
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)

  useEffect(() => {
    if (!focusName) return
    nameInput.current?.focus()
    nameInput.current?.select()
  }, [focusName])

  async function chooseFolder() {
    const chosen = await pickFolder(text.chooseFolderTitle)
    if (chosen) setFolder(chosen)
  }

  async function save() {
    setSaving(true)
    setError(null)
    try {
      // The picture first: reading it from its site is what may fail.
      await savePictureDraft(source, picture)
      await editWatchedSource(
        source.id,
        customName.trim() || null,
        folder.trim() || null,
        presetId || null,
        newItemsStart === "default" ? null : newItemsStart,
        unpack === "default" ? null : unpack,
      )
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
      <Field label={text.saveIn} hint={text.saveInHint} htmlFor={`watched-folder-${source.id}`}>
        <div className="flex gap-2">
          <TextInput
            id={`watched-folder-${source.id}`}
            className="flex-1 font-mono"
            placeholder={text.rulesDecide}
            value={folder}
            disabled={saving}
            onChange={(event) => setFolder(event.target.value)}
          />
          <Button tabIndex={-1} disabled={saving} onClick={() => void chooseFolder()}>
            {text.chooseFolder}
          </Button>
        </div>
      </Field>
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
  return (
    <TabbedWatchedPicker
      scopeKey={`source:${source.id}`}
      items={source.newItems}
      startsUnreviewed={(item) => itemStartsUnreviewed(item, source, options?.newItemsStart)}
      optionsReady={options !== undefined}
      noun={strings.picker.nouns[nounOf(source)]}
      showUploader={source.kind === "playlist"}
      onDownload={(picked, skipped) => downloadWatchedItems(source.id, keysOf(picked), keysOf(skipped))}
      onSkipAll={(skipped) => skipWatchedItems(source.id, keysOf(skipped))}
    />
  )
}

/** Requires Subscription, folded to start with: locked posts behind a plan, selectable anytime and kept until
 * downloaded, skipped or unlocked by a later check. */
function LockedItems({ source }: { source: WatchedSource }) {
  const sectionKey = `locked:${source.id}`
  const [shown, setShown] = useState(() => watchedMemory.unfoldedSections.get(sectionKey) ?? false)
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
                onClick={() => run(() => downloadWatchedItems(source.id, keysOf(picked), []), picked)}
              >
                {text.downloadSelected(picked.length)}
              </Button>
            </>
          )}
        />
      )}
    </div>
  )
}

/** Skipped Before, folded to start with: the picker again, keeping any persisted ticks across tab switches and restarts. */
function SkippedItems({ source }: { source: WatchedSource }) {
  const sectionKey = `skipped:${source.id}`
  const [shown, setShown] = useState(() => watchedMemory.unfoldedSections.get(sectionKey) ?? false)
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
          actions={({ picked }, run, busy) => (
            <Button
              variant="secondary"
              loading={busy}
              disabled={picked.length === 0}
              onClick={() => run(() => downloadWatchedItems(source.id, keysOf(picked), []), picked)}
            >
              {text.downloadSelected(picked.length)}
            </Button>
          )}
        />
      )}
    </div>
  )
}

/** All New Items: every source's new items in one tabbed picker (plus a Requires Subscription tab in the same tab bar
 * when locked posts exist), each named with its source, taking what the view's height leaves it. */
function AllNewItems({ sources }: { sources: readonly WatchedSource[] }) {
  const { data: options } = useWatchedOptions()
  const newItems = allNewItems(sources)
  const lockedItems = allLockedItems(sources)
  if (newItems.length === 0 && lockedItems.length === 0) {
    return <p className="text-fg-secondary">{text.allNewNone}</p>
  }
  const byId = new Map(sources.map((source) => [source.id, source]))
  return (
    <Card className="flex min-h-0 flex-col p-4">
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
        lockedTab={
          lockedItems.length > 0
            ? {
                items: lockedItems,
                onDownload: (picked) => downloadLockedWatchedItems(keysOf(picked)),
                onSkipSelected: (picked) => skipLockedAllWatchedItems(keysOf(picked)),
              }
            : undefined
        }
        onDownload={(picked, skipped) => downloadNewWatchedItems(keysOf(picked), keysOf(skipped))}
        onSkipAll={(skipped) => skipNewWatchedItems(keysOf(skipped))}
      />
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
    hasNew: items.length > 0,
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
      setError(describeWatchedError(caught))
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
      setError(describeWatchedError(caught))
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
      .catch((caught: unknown) => setError(describeWatchedError(caught)))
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

function keysOf(items: readonly WatchedItem[]): ItemKey[] {
  return items.map(({ video }) => ({ site: video.site, videoId: video.videoId }))
}
