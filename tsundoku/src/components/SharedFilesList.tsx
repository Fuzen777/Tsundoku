import {
  memo,
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react"
import { Check, ChevronDown, ChevronRight, Folder } from "lucide-react"
import type { FileType } from "../bindings/FileType"
import { typeOfFile } from "../fileTypes"
import { FileTypeIcon } from "./FileTypeIcon"
import { useFileTypes } from "../queries"
import { middleClickClearProps } from "../middleClickClear"
import { formatBytes } from "../format"
import {
  FOLDED_ABOVE,
  allSized,
  chunkGalleryBlocks,
  filesByType,
  folderPaths,
  folderState,
  galleryBlocks,
  matchingFiles,
  pickedBytes,
  pickState,
  sharedTree,
  typeTree,
  shownPaths,
  visibleRows,
  withFiles,
  type ListedFile,
  type SharedFolder,
  type SharedRow,
} from "../sharedFiles"
import { strings } from "../strings"
import { useMarqueeSelection } from "../marqueeSelection"
import { columnsFor, sizeStep, TILE_GAP, TILE_WIDTHS, tileWidthIn } from "../pickerLayout"
import { LINES_PER_BLOCK } from "../virtualGroups"
import { assignRef, useVirtualRows } from "../virtualRows"
import { TextInput } from "./Field"
import { MarqueeOverlay } from "./MarqueeOverlay"
import { TiledItems, type TileLabels } from "./MediaTiles"
import { Tooltip } from "./Tooltip"
import { classes, LIFTED_SHADOW, LIFTS_ON_HOVER } from "./styles"

const text = strings.sharedFiles

/** What each mark says, and its hover text. */
const markLabel: Record<Mark, string> = {
  downloaded: text.downloaded,
  notDownloaded: text.notDownloaded,
  notPicked: strings.postFiles.notPicked,
}
const markHint: Record<Mark, string> = {
  downloaded: text.downloadedHint,
  notDownloaded: text.notDownloadedHint,
  notPicked: strings.postFiles.notPickedHint,
}

/** The filter shows for a folder of more files than this. */
const FILTER_ABOVE = 10
/** How far each level of folders is indented, in pixels. */
const INDENT_PX = 16
/** Every row's height, in pixels (`h-7`): the list draws only the rows on screen, and stands in for the others. */
const ROW_HEIGHT_PX = 28
/** How far past each edge of the list rows are drawn, in pixels. */
const OVERSCAN_PX = 280

/** What a file says about a folder downloaded before: taken then, or not; a post's file says it wasn't picked. */
type Mark = "downloaded" | "notDownloaded" | "notPicked"

/** How far a file is downloaded (a torrent's, once it started): its words ("45%", Left Out), and its share for its
 * bar, null without one. */
export interface FileProgress {
  text: string
  fraction: number | null
}

interface SharedFilesListProps {
  files: readonly ListedFile[]
  /** The places of the files ticked, in `files`. */
  picked: ReadonlySet<number>
  /** For a folder downloaded before that left files out: those files, marked Not Downloaded (Not Picked for a post's),
   * the others Downloaded. */
  leftOut: readonly number[] | null
  /** Downloaded before: without `leftOut`, every file is marked Downloaded. */
  downloadedBefore: boolean
  /** A post's files (`postListFiles`), whose files left out say Not Picked, as the strip's tiles do. */
  ofPost?: boolean
  disabled?: boolean
  /** Only shows the files, and which are picked: no box ticks them, and there are no type boxes (a torrent's files
   * once it started). */
  readOnly?: boolean
  /** When `false`, hides per-file, folder, Select All, and type checkboxes completely (read-only preview for solid
   * remote archives that must download in full). History marks still show. Defaults to `true`. */
  selectable?: boolean
  /** List, a row per file in a tree of folders, or Gallery, a card per file under its folder's row (the files picker's
   * views). */
  view?: "list" | "gallery"
  /** Gallery's size: a step of `TILE_WIDTHS`. */
  size?: number
  /** The files take the height the column around them leaves (the files picker's card or full page), rather than at
   * most `min(24rem, 45vh)`. */
  fill?: boolean
  /** Files sit under their types instead of their folders, and the type boxes over the list go: each type's row has
   * one. */
  groupByType?: boolean
  /** At the end of the line over the files, after the filter: the files picker's view controls. */
  controls?: ReactNode
  /** Each file's progress (a torrent's, once it started), shown in place of a mark: its words after its size in List,
   * its bar along the bottom of its card and its words under it in Gallery. */
  progressOf?: (index: number) => FileProgress | null
  /** A file's right-click, with its place. */
  onFileMenu?: (index: number, event: MouseEvent<HTMLElement>) => void
  /** Triggered when double-clicking a file in read-only views (such as Torrents Show Files or ZIP Archive preview). */
  onFileOpen?: (index: number) => void
  /** Triggered via Spacebar or middle-click on a file in read-only views. */
  onFilePreview?: (index: number) => void
  onChange: (picked: Set<number>) => void
}

/**
 * A shared folder's files as a tree, or a post's files as a flat list with their numbers (`ofPost`), each file and
 * folder with a box to tick it, a folder's ticking everything under it. Above them, a box for all of them with how many
 * are ticked and their size, and a filter for a folder of many files; then, when they're of several types, a box for
 * each type (Videos, Images…) ticking all of its files. For a folder downloaded before, each file says whether it was
 * downloaded then. The list scrolls on its own and draws only the rows on screen (`useVirtualRows`), so a folder of
 * thousands of files ticks and scrolls smoothly. In Gallery (the files picker), each file is a card with its type's icon,
 * its name and size, under its folder's row, the folders folding and ticking as in List.
 */
export function SharedFilesList({
  files,
  picked,
  leftOut,
  downloadedBefore,
  ofPost = false,
  disabled: disabledByOwner,
  readOnly = false,
  selectable = true,
  view = "list",
  size = 2,
  fill = false,
  groupByType = false,
  controls,
  progressOf,
  onFileMenu,
  onFileOpen,
  onFilePreview,
  onChange,
}: SharedFilesListProps) {
  const showSelection = selectable
  const disabled = disabledByOwner || readOnly || !showSelection
  const fileTypes = useFileTypes()
  const tree = useMemo(
    () => (groupByType ? typeTree(files, fileTypes) : sharedTree(files)),
    [files, fileTypes, groupByType],
  )
  const paths = useMemo(() => shownPaths(files), [files])
  const [folded, setFolded] = useState<ReadonlySet<string>>(
    () => new Set(files.length > FOLDED_ABOVE ? folderPaths(tree) : []),
  )
  const [filter, setFilter] = useState("")
  const deferredFilter = useDeferredValue(filter)
  const matching = useMemo(() => matchingFiles(paths, deferredFilter), [paths, deferredFilter])
  const gallery = view === "gallery"
  const rows = useMemo(
    () => visibleRows(tree, files, folded, matching, gallery),
    [tree, files, folded, matching, gallery],
  )
  const leftOutSet = useMemo(() => (leftOut ? new Set(leftOut) : null), [leftOut])

  // The rows' handlers stay the same between renders, so ticking one file redraws only the rows it changes.
  const latest = useRef({ picked, onChange, matching, onFileMenu, onFileOpen, onFilePreview })
  useLayoutEffect(() => {
    latest.current = { picked, onChange, matching, onFileMenu, onFileOpen, onFilePreview }
  })
  const toggleFiles = useCallback((indices: readonly number[], on: boolean) => {
    const { picked, onChange } = latest.current
    onChange(withFiles(picked, indices, on))
  }, [])
  const toggleFile = useCallback((index: number, on: boolean) => {
    toggleFiles([index], on)
  }, [toggleFiles])
  const toggleFolder = useCallback((folder: SharedFolder, on: boolean) => {
    const { picked, onChange, matching } = latest.current
    // While filtering, a folder ticks the files shown under it.
    const files = matching ? folder.allFiles.filter((index) => matching.has(index)) : folder.allFiles
    onChange(withFiles(picked, files, on))
  }, [])
  const openFileMenu = useCallback((index: number, event: MouseEvent<HTMLElement>) => {
    latest.current.onFileMenu?.(index, event)
  }, [])
  const openFile = useCallback((index: number) => {
    latest.current.onFileOpen?.(index)
  }, [])
  const previewFile = useCallback((index: number) => {
    latest.current.onFilePreview?.(index)
  }, [])
  const fold = useCallback((path: string) => {
    setFolded((before) => {
      const next = new Set(before)
      if (next.has(path)) next.delete(path)
      else next.add(path)
      return next
    })
  }, [])

  // The box for all of them ticks the files shown while filtering, and every file otherwise.
  const scope = useMemo(() => (matching ? [...matching] : tree.allFiles), [matching, tree])
  const ticked = scope.filter((index) => picked.has(index)).length
  const allBox = useRef<HTMLInputElement>(null)
  const some = ticked > 0 && ticked < scope.length
  useEffect(() => {
    if (allBox.current) allBox.current.indeterminate = some
  }, [some])
  const allLabel = matching ? text.selectShown : text.selectAll
  const types = useMemo(() => filesByType(files, scope, fileTypes), [files, scope, fileTypes])

  const markOf = (index: number): Mark | null => {
    if (leftOutSet) return leftOutSet.has(index) ? (ofPost ? "notPicked" : "notDownloaded") : "downloaded"
    return downloadedBefore ? "downloaded" : null
  }
  // A post's files may come without sizes: the count then leaves the size out.
  const sized = useMemo(() => allSized(files), [files])
  const totalBytes = useMemo(() => files.reduce((sum, file) => sum + (file.size ?? 0), 0), [files])
  const filtered = files.length > FILTER_ABOVE
  const shown: ShownFiles = {
    files,
    paths,
    picked,
    sized,
    matching,
    disabled,
    showSelection,
    markOf,
    progressOf,
    onToggleFile: toggleFile,
    onToggleFiles: toggleFiles,
    onToggleFolder: toggleFolder,
    onFold: fold,
    onFileMenu: onFileMenu ? openFileMenu : undefined,
    onFileOpen: onFileOpen ? openFile : undefined,
    onFilePreview: onFilePreview ? previewFile : undefined,
  }
  const height = fill ? "min-h-0 flex-1" : "max-h-[min(24rem,45vh)]"

  return (
    <div className={classes("flex flex-col gap-2", fill && "min-h-0 flex-1")}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
        {showSelection ? (
          <label className="flex min-w-0 items-center gap-2 text-fg-secondary">
            {!readOnly && (
              <input
                ref={allBox}
                type="checkbox"
                className="size-4 shrink-0 accent-accent"
                aria-label={allLabel}
                data-tooltip={allLabel}
                checked={scope.length > 0 && ticked === scope.length}
                disabled={disabled || scope.length === 0}
                onChange={(event) => onChange(withFiles(picked, scope, event.target.checked))}
              />
            )}
            <span className="truncate tabular-nums">
              {sized
                ? text.count(picked.size, files.length, formatBytes(pickedBytes(files, picked)))
                : strings.postFiles.count(picked.size, files.length)}
            </span>
          </label>
        ) : (
          <div className="flex min-w-0 items-center gap-2 text-fg-secondary">
            <span className="truncate tabular-nums">
              {sized ? text.previewCount(files.length, formatBytes(totalBytes)) : text.previewCountUnsized(files.length)}
            </span>
          </div>
        )}
        {(filtered || controls) && (
          <div className="ml-auto flex flex-wrap items-center justify-end gap-2">
            {filtered && (
              <TextInput
                type="search"
                className="w-56"
                placeholder={text.filter}
                aria-label={text.filter}
                value={filter}
                onChange={(event) => setFilter(event.target.value)}
                {...middleClickClearProps(() => setFilter(""), { active: filter.length > 0 })}
              />
            )}
            {controls}
          </div>
        )}
      </div>
      {!readOnly && showSelection && !groupByType && types.length > 1 && (
        <div role="group" aria-label={text.types.label} className="flex flex-wrap items-center gap-x-4 gap-y-1">
          {types.map(({ type, files: ofType }) => (
            <TypeBox
              key={type.id}
              type={type}
              count={ofType.length}
              state={pickState(ofType, picked)}
              disabled={disabled}
              onChange={(on) => onChange(withFiles(picked, ofType, on))}
            />
          ))}
        </div>
      )}
      {rows.length === 0 ? (
        <p className="text-fg-muted">{text.noMatches}</p>
      ) : gallery ? (
        <FileCards rows={rows} shown={shown} size={size} className={height} />
      ) : (
        // A list of its own while there are rows, so its scrolling is followed from the moment it's drawn.
        <FileRows rows={rows} shown={shown} className={height} />
      )}
    </div>
  )
}

/** What the list's rows and cards draw from, and what they do. */
interface ShownFiles {
  files: readonly ListedFile[]
  /** Each file's path from the list's top: its box's name. */
  paths: readonly string[]
  picked: ReadonlySet<number>
  /** Every file's size is known. */
  sized: boolean
  /** While filtering, the files that match. */
  matching: ReadonlySet<number> | null
  disabled: boolean
  showSelection: boolean
  markOf: (index: number) => Mark | null
  progressOf?: (index: number) => FileProgress | null
  onToggleFile: (index: number, on: boolean) => void
  onToggleFiles: (indices: readonly number[], on: boolean) => void
  onToggleFolder: (folder: SharedFolder, on: boolean) => void
  onFold: (path: string) => void
  onFileMenu?: (index: number, event: MouseEvent<HTMLElement>) => void
  onFileOpen?: (index: number) => void
  onFilePreview?: (index: number) => void
}

/** List: a row per folder and file, only those on screen drawn. */
function FileRows({ rows, shown, className }: { rows: readonly SharedRow[]; shown: ShownFiles; className: string }) {
  const scroller = useRef<HTMLUListElement>(null)
  // Every row is as tall as the estimate, so the rows are never measured and their keys are only their places.
  const rowKeys = useMemo(() => rows.map((_, place) => place), [rows])
  const drawn = useVirtualRows({
    keys: rowKeys,
    scroller,
    offset: 0,
    estimate: ROW_HEIGHT_PX,
    overscan: OVERSCAN_PX,
  })
  const orderedKeys = useMemo(
    () =>
      rows.flatMap((row) => (row.kind === "file" ? [String(row.index)] : [])),
    [rows],
  )
  const { bindContainer, bindOverlay, handleToggle } = useMarqueeSelection({
    enabled: !shown.disabled,
    scrollRef: scroller,
    orderedKeys,
    isSelected: (key) => shown.picked.has(Number(key)),
    onCommit: (keys, on) => shown.onToggleFiles(keys.map(Number), on),
  })
  const setScrollerRef = useCallback(
    (node: HTMLUListElement | null) => {
      scroller.current = node
      bindContainer(node)
    },
    [bindContainer],
  )
  const toggleRow = useCallback(
    (index: number, on: boolean) => handleToggle(String(index), on),
    [handleToggle],
  )
  return (
    <>
      <ul ref={setScrollerRef} className={classes("-mx-2 overflow-y-auto", className)}>
        {drawn.before > 0 && <li aria-hidden style={{ height: drawn.before }} />}
        {rows.slice(drawn.first, drawn.last + 1).map((row) =>
          row.kind === "folder" ? (
            <ShownFolderRow key={`folder:${row.folder.path}`} row={row} shown={shown} />
          ) : (
            <FileRow
              key={`file:${row.index}`}
              index={row.index}
              name={row.name}
              shownPath={shown.paths[row.index]}
              path={shown.files[row.index].path}
              number={shown.files[row.index].number}
              size={shown.files[row.index].size}
              detail={shown.files[row.index].detail}
              depth={row.depth}
              picked={shown.picked.has(row.index)}
              mark={shown.markOf(row.index)}
              progress={shown.progressOf?.(row.index) ?? null}
              disabled={shown.disabled}
              showSelection={shown.showSelection}
              onToggle={toggleRow}
              onMenu={shown.onFileMenu}
              onOpen={shown.onFileOpen}
              onPreview={shown.onFilePreview}
            />
          ),
        )}
        {drawn.after > 0 && <li aria-hidden style={{ height: drawn.after }} />}
      </ul>
      <MarqueeOverlay boxRef={bindOverlay} />
    </>
  )
}

/** A folder's row, as List and Gallery both show it. */
function ShownFolderRow({ row, shown }: { row: Extract<SharedRow, { kind: "folder" }>; shown: ShownFiles }) {
  return (
    <FolderRow
      folder={row.folder}
      depth={row.depth}
      open={row.open}
      state={folderState(row.folder, shown.picked, shown.matching)}
      // While filtering, every folder is open and can't be folded.
      canFold={shown.matching === null}
      sized={shown.sized}
      disabled={shown.disabled}
      showSelection={shown.showSelection}
      onToggle={shown.onToggleFolder}
      onFold={shown.onFold}
    />
  )
}

const GALLERY_OVERSCAN_PX = 600
const GALLERY_CARD_META_PX = 42

/** Gallery: each folder's row, with its files as cards under it, virtualized in chunks of `LINES_PER_BLOCK` rows. */
function FileCards({
  rows,
  shown,
  size,
  className,
}: {
  rows: readonly SharedRow[]
  shown: ShownFiles
  size: number
  className: string
}) {
  const scrollerRef = useRef<HTMLDivElement | null>(null)
  const [scrollerEl, setScrollerEl] = useState<HTMLDivElement | null>(null)
  const [width, setWidth] = useState(0)

  useEffect(() => {
    if (!scrollerEl) return
    const update = () => {
      const next = Math.max(0, scrollerEl.clientWidth - 16)
      setWidth((current) => (current === next ? current : next))
    }
    const observer = new ResizeObserver(update)
    observer.observe(scrollerEl)
    return () => observer.disconnect()
  }, [scrollerEl])

  const columns = columnsFor(width, size)
  const perBlock = columns * LINES_PER_BLOCK
  const blocks = useMemo(() => galleryBlocks(rows), [rows])
  const entries = useMemo(() => chunkGalleryBlocks(blocks, perBlock), [blocks, perBlock])
  const entryKeys = useMemo(() => entries.map((entry) => entry.key), [entries])
  const tileWidth = width > 0 ? tileWidthIn(width, columns) : TILE_WIDTHS[sizeStep(size)]
  const lineHeight = tileWidth + GALLERY_CARD_META_PX + TILE_GAP
  const estimate = useCallback(
    (index: number) => {
      const entry = entries[index]
      if (!entry) return ROW_HEIGHT_PX
      if (entry.kind === "folder") return ROW_HEIGHT_PX
      const lines = Math.ceil(entry.files.length / columns)
      return lines * lineHeight + (entry.firstChunk ? 4 : 0) + (entry.lastChunk ? 12 : 8)
    },
    [entries, columns, lineHeight],
  )
  const drawn = useVirtualRows({
    keys: entryKeys,
    scrollElement: scrollerEl,
    offset: 0,
    estimate,
    overscan: GALLERY_OVERSCAN_PX,
  })

  const orderedKeys = useMemo(
    () => rows.flatMap((row) => (row.kind === "file" ? [String(row.index)] : [])),
    [rows],
  )
  const { bindContainer, bindOverlay, handleToggle } = useMarqueeSelection({
    enabled: !shown.disabled,
    scrollRef: scrollerRef,
    orderedKeys,
    isSelected: (key) => shown.picked.has(Number(key)),
    onCommit: (keys, on) => shown.onToggleFiles(keys.map(Number), on),
  })
  const setScrollerRef = useCallback(
    (node: HTMLDivElement | null) => {
      scrollerRef.current = node
      setScrollerEl((current) => (current === node ? current : node))
      return assignRef(bindContainer, node)
    },
    [bindContainer],
  )
  const toggleCard = useCallback(
    (index: number, on: boolean) => handleToggle(String(index), on),
    [handleToggle],
  )
  return (
    // The scrollbar's room is kept, so its coming and going never changes how many columns fit.
    <>
      <div ref={setScrollerRef} className={classes("-mx-2 overflow-y-auto [scrollbar-gutter:stable]", className)}>
        {drawn.before > 0 && <div style={{ height: drawn.before }} />}
        {entries.slice(drawn.first, drawn.last + 1).map((entry) =>
          entry.kind === "folder" ? (
            <ul key={entry.key} data-row-key={entry.key} ref={drawn.measure}>
              <ShownFolderRow row={entry.row} shown={shown} />
            </ul>
          ) : (
            <div
              key={entry.key}
              data-row-key={entry.key}
              ref={drawn.measure}
              className={classes("pr-2", entry.firstChunk && "pt-1", entry.lastChunk ? "pb-3" : "pb-2")}
              // In line with a folder's files in List: past the chevrons' column, one level in.
              style={{ paddingLeft: 8 + entry.depth * INDENT_PX + (entry.depth > 0 ? INDENT_PX + 4 : 0) }}
            >
              <TiledItems
                items={entry.files}
                view="gallery"
                size={size}
                width={Math.max(0, width - entry.depth * INDENT_PX - (entry.depth > 0 ? INDENT_PX + 4 : 0))}
                render={(file, labels) => (
                  <FileCard
                    key={file.index}
                    index={file.index}
                    name={file.name}
                    shownPath={shown.paths[file.index]}
                    path={shown.files[file.index].path}
                    size={shown.files[file.index].size}
                    picked={shown.picked.has(file.index)}
                    mark={shown.markOf(file.index)}
                    progress={shown.progressOf?.(file.index) ?? null}
                    labels={labels}
                    disabled={shown.disabled}
                    showSelection={shown.showSelection}
                    onToggle={toggleCard}
                    onMenu={shown.onFileMenu}
                    onOpen={shown.onFileOpen}
                    onPreview={shown.onFilePreview}
                  />
                )}
              />
            </div>
          ),
        )}
        {drawn.after > 0 && <div style={{ height: drawn.after }} />}
      </div>
      <MarqueeOverlay boxRef={bindOverlay} />
    </>
  )
}

interface TypeBoxProps {
  type: FileType
  /** How many files it has, among those shown. */
  count: number
  state: "all" | "some" | "none"
  disabled?: boolean
  onChange: (on: boolean) => void
}

/** A type's box: ticked when all of its files are, half when some are; it ticks or unticks them all. */
function TypeBox({ type, count, state, disabled, onChange }: TypeBoxProps) {
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (box.current) box.current.indeterminate = state === "some"
  }, [state])
  return (
    <label className="flex items-center gap-2 text-fg-secondary">
      <input
        ref={box}
        type="checkbox"
        className="size-4 shrink-0 accent-accent"
        checked={state === "all"}
        disabled={disabled}
        onChange={(event) => onChange(event.target.checked)}
      />
      <span>{type.name}</span>
      <span className="text-fg-muted tabular-nums">{count.toLocaleString()}</span>
    </label>
  )
}

interface FolderRowProps {
  folder: SharedFolder
  depth: number
  open: boolean
  state: "all" | "some" | "none"
  canFold: boolean
  /** Its files' sizes are known, to say what they weigh together. */
  sized: boolean
  disabled?: boolean
  showSelection: boolean
  onToggle: (folder: SharedFolder, on: boolean) => void
  onFold: (path: string) => void
}

/** A folder: a chevron that folds it, its box, which ticks everything under it, its name and what it holds. */
const FolderRow = memo(function FolderRow({
  folder,
  depth,
  open,
  state,
  canFold,
  sized,
  disabled,
  showSelection,
  onToggle,
  onFold,
}: FolderRowProps) {
  const box = useRef<HTMLInputElement>(null)
  useEffect(() => {
    if (box.current) box.current.indeterminate = state === "some"
  }, [state])
  const Chevron = open ? ChevronDown : ChevronRight
  const foldLabel = open ? text.collapse(folder.name) : text.expand(folder.name)
  const RowBody = showSelection ? "label" : "div"
  return (
    <li>
      <div
        className="flex h-7 items-center gap-1 rounded-md pr-2 transition-colors hover:bg-input"
        style={{ paddingLeft: 8 + depth * INDENT_PX }}
      >
        <Tooltip label={foldLabel}>
          <button
            type="button"
            className="flex size-4 shrink-0 items-center justify-center rounded text-fg-secondary hover:text-fg disabled:opacity-40"
            aria-label={foldLabel}
            aria-expanded={open}
            disabled={!canFold}
            onClick={() => onFold(folder.path)}
          >
            <Chevron size={14} aria-hidden />
          </button>
        </Tooltip>
        <RowBody
          className={classes("flex min-w-0 flex-1 items-center gap-2", disabled ? "cursor-default" : "cursor-pointer")}
        >
          {showSelection && (
            <input
              ref={box}
              type="checkbox"
              className="size-4 shrink-0 accent-accent"
              // Its path from the list's top, since folders in different places may share a name.
              aria-label={folder.path}
              checked={state === "all"}
              disabled={disabled}
              onChange={(event) => onToggle(folder, event.target.checked)}
            />
          )}
          <Folder size={16} className="shrink-0 text-fg-muted" aria-hidden />
          <span className="min-w-0 flex-1 truncate font-medium" data-tooltip={folder.path}>
            {folder.name}
          </span>
          <span className="shrink-0 text-xs text-fg-secondary tabular-nums">
            {sized
              ? text.folderContents(folder.allFiles.length, formatBytes(folder.bytes))
              : folder.allFiles.length.toLocaleString()}
          </span>
        </RowBody>
      </div>
    </li>
  )
})

interface FileRowProps {
  index: number
  name: string
  /** Its path from the list's top: its box's name, since several folders may hold a file of the same name. */
  shownPath: string
  /** Its whole path in the share, for its hover text. */
  path: string
  /** A post's file's number in the post. */
  number?: number
  size: number | null
  /** What it says in place of its size (`ListedFile.detail`). */
  detail?: string
  depth: number
  picked: boolean
  mark: Mark | null
  /** How far it's downloaded (a torrent's file, once it started), after its size. */
  progress?: FileProgress | null
  disabled?: boolean
  showSelection: boolean
  onToggle: (index: number, on: boolean) => void
  onMenu?: (index: number, event: MouseEvent<HTMLElement>) => void
  onOpen?: (index: number) => void
  onPreview?: (index: number) => void
}

/** A file: its box, a post's file's number, its name (muted while unticked), whether it was downloaded before, its size
 * when known, and how far it's downloaded, for a torrent's once it started. */
const FileRow = memo(function FileRow({
  index,
  name,
  shownPath,
  path,
  number,
  size,
  detail,
  depth,
  picked,
  mark,
  progress = null,
  disabled,
  showSelection,
  onToggle,
  onMenu,
  onOpen,
  onPreview,
}: FileRowProps) {
  const interactiveReadOnly = Boolean(disabled && (onOpen || onPreview))
  const triggerDoubleClick = onOpen ?? onPreview
  const Container = !showSelection || interactiveReadOnly ? "div" : "label"
  return (
    <li
      data-select-key={disabled ? undefined : String(index)}
      tabIndex={interactiveReadOnly ? 0 : undefined}
      className="rounded-md focus-visible:outline-2 focus-visible:outline-accent"
      onContextMenu={onMenu && ((event) => onMenu(index, event))}
      onDoubleClick={triggerDoubleClick ? () => triggerDoubleClick(index) : undefined}
      onMouseDown={(event) => {
        if (event.button === 1 && onPreview) event.preventDefault()
      }}
      onAuxClick={(event) => {
        if (event.button === 1 && onPreview) {
          event.preventDefault()
          onPreview(index)
        }
      }}
      onKeyDown={
        interactiveReadOnly && onPreview
          ? (event) => {
              if (event.key === " ") {
                event.preventDefault()
                onPreview(index)
              }
            }
          : undefined
      }
    >
      <Container
        className={classes(
          "flex h-7 items-center gap-2 rounded-md pr-2 transition-colors",
          disabled && !interactiveReadOnly ? "cursor-default" : "cursor-pointer hover:bg-input",
        )}
        // The chevrons' column, then the box, so a folder's files sit one level in from its box.
        style={{ paddingLeft: 8 + depth * INDENT_PX + INDENT_PX + 4 }}
        data-tooltip={path}
      >
        {showSelection && (
          <input
            type="checkbox"
            className="size-4 shrink-0 accent-accent"
            aria-label={shownPath}
            checked={picked}
            disabled={disabled}
            onChange={(event) => onToggle(index, event.target.checked)}
          />
        )}
        {number !== undefined && (
          <span className="w-6 shrink-0 text-right text-xs text-fg-muted tabular-nums">{number}</span>
        )}
        <span className={classes("min-w-0 flex-1 truncate", showSelection && !picked && "text-fg-muted")}>{name}</span>
        {mark && (
          <span
            className={classes(
              "flex shrink-0 items-center gap-1 text-xs",
              mark === "downloaded" ? "text-fg-muted" : "font-medium text-accent",
            )}
            data-tooltip={markHint[mark]}
          >
            {mark === "downloaded" && <Check size={12} className="text-success" aria-hidden />}
            {markLabel[mark]}
          </span>
        )}
        {detail !== undefined ? (
          <span className="max-w-1/3 shrink-0 truncate text-right text-xs text-fg-secondary tabular-nums">{detail}</span>
        ) : (
          <span className="w-18 shrink-0 text-right text-xs text-fg-secondary tabular-nums">
            {size !== null && formatBytes(size)}
          </span>
        )}
        {progress && (
          <span className="w-16 shrink-0 text-right text-xs text-fg-secondary tabular-nums">{progress.text}</span>
        )}
      </Container>
    </li>
  )
})

interface FileCardProps {
  index: number
  name: string
  /** Its path from the list's top: its box's name. */
  shownPath: string
  /** Its whole path, for its hover text. */
  path: string
  size: number | null
  picked: boolean
  mark: Mark | null
  progress: FileProgress | null
  /** Its words as they fit at the size the cards came to. */
  labels: TileLabels
  disabled: boolean
  showSelection: boolean
  onToggle: (index: number, on: boolean) => void
  onMenu?: (index: number, event: MouseEvent<HTMLElement>) => void
  onOpen?: (index: number) => void
  onPreview?: (index: number) => void
}

/** A file in Gallery: a 4:3 card (square once too small for its words) with its box at the top left, its type's icon (`FileTypeIcon`), its name (three lines
 * at most) and its size, dimmed while unticked; on a small card two lines and no size, on a tiny one the icon alone. A
 * torrent's file once started has its bar along the card's bottom; its mark, or how far it's downloaded, goes under the
 * card. Its whole path, size and mark are its hover text. */
const FileCard = memo(function FileCard({
  index,
  name,
  shownPath,
  path,
  size,
  picked,
  mark,
  progress,
  labels,
  disabled,
  showSelection,
  onToggle,
  onMenu,
  onOpen,
  onPreview,
}: FileCardProps) {
  const typeId = typeOfFile(useFileTypes(), path)
  const note = progress?.text ?? (mark && markLabel[mark])
  const sizeText = size !== null ? formatBytes(size) : null
  const interactiveReadOnly = Boolean(disabled && (onOpen || onPreview))
  const triggerDoubleClick = onOpen ?? onPreview
  const Container = !showSelection || interactiveReadOnly ? "div" : "label"
  return (
    <li
      data-file={index}
      data-select-key={disabled ? undefined : String(index)}
      tabIndex={interactiveReadOnly ? 0 : undefined}
      className={classes(
        "min-w-0 rounded-md focus-visible:outline-2 focus-visible:outline-accent",
        (!disabled || interactiveReadOnly) && LIFTS_ON_HOVER,
      )}
      onContextMenu={onMenu && ((event) => onMenu(index, event))}
      onDoubleClick={triggerDoubleClick ? () => triggerDoubleClick(index) : undefined}
      onMouseDown={(event) => {
        if (event.button === 1 && onPreview) event.preventDefault()
      }}
      onAuxClick={(event) => {
        if (event.button === 1 && onPreview) {
          event.preventDefault()
          onPreview(index)
        }
      }}
      onKeyDown={
        interactiveReadOnly && onPreview
          ? (event) => {
              if (event.key === " ") {
                event.preventDefault()
                onPreview(index)
              }
            }
          : undefined
      }
    >
      <Container
        data-tooltip={[path, sizeText, progress?.text ?? (mark && markHint[mark])].filter(Boolean).join("\n")}
        className={classes(
          "relative flex w-full flex-col items-center justify-center overflow-hidden rounded-md bg-input p-2 text-center",
          // Wider than tall while it has its words, as a file has no picture to fill it.
          labels === "full" ? "aspect-[4/3]" : "aspect-square",
          (!disabled || interactiveReadOnly) && LIFTED_SHADOW,
          "has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-accent",
          disabled && !interactiveReadOnly ? "cursor-default" : "cursor-pointer",
        )}
      >
        <span
          className={classes(
            "flex w-full min-w-0 flex-col items-center gap-1 transition-opacity",
            showSelection && !picked && "opacity-35",
          )}
        >
          <FileTypeIcon
            id={typeId}
            size={labels === "full" ? 28 : 20}
            strokeWidth={1.5}
            className="shrink-0 text-fg-muted"
            aria-hidden
          />
          {labels !== "hidden" && (
            <span
              className={classes(
                "w-full text-xs font-medium wrap-anywhere text-fg-secondary",
                labels === "full" ? "line-clamp-3" : "line-clamp-2",
              )}
            >
              {name}
            </span>
          )}
          {labels === "full" && sizeText && <span className="text-xs text-fg-muted tabular-nums">{sizeText}</span>}
        </span>
        {showSelection && (
          <input
            type="checkbox"
            className="absolute top-1.5 left-1.5 size-4 accent-accent"
            aria-label={shownPath}
            checked={picked}
            disabled={disabled}
            onChange={(event) => onToggle(index, event.target.checked)}
          />
        )}
        {progress && progress.fraction !== null && (
          <span className="absolute inset-x-0 bottom-0 h-1 bg-line" aria-hidden>
            <span
              className="block h-full bg-accent transition-[width]"
              style={{ width: `${Math.min(Math.max(progress.fraction, 0), 1) * 100}%` }}
            />
          </span>
        )}
      </Container>
      {note && (
        <p
          className={classes(
            "mt-1 flex items-center gap-1 text-xs tabular-nums",
            mark === "notDownloaded" || mark === "notPicked" ? "font-medium text-accent" : "text-fg-muted",
          )}
        >
          {!progress && mark === "downloaded" && <Check size={12} className="shrink-0 text-success" aria-hidden />}
          <span className="min-w-0 truncate">{note}</span>
        </p>
      )}
    </li>
  )
})
