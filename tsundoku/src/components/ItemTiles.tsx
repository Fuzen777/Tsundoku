import { useRef, useState, type ReactNode } from "react"
import { TriangleAlert, type LucideIcon } from "lucide-react"
import { ownShape, tileAspectRatio } from "../pickerLayout"
import { ContextMenu, type ContextMenuItem } from "./ContextMenu"
import { TiledItems, type TileLabels } from "./MediaTiles"
import { PresentItem } from "./PresentItem"
import { classes, LIFTED_SHADOW, LIFTS_ON_HOVER } from "./styles"
import { useContextMenu } from "../useContextMenu"
import { sitePictureUrl } from "../api"
import { knownTileShapes } from "../masonryLayout"
import { useImageSource } from "../previewThumbnails"
import { VirtualMasonry } from "./VirtualMasonry"

/*
  A list's items as pictures, in Masonry or Gallery, a click opening an item's full row in the details panel along the
  bottom of the view (`DetailsDock`), so no picture moves: the Downloads, Pending and History views all show their items
  this way, so they look and behave alike. `ItemTile` is one picture, `ItemTiles` a run of them, and `useShownRow`
  (tileRows.ts) the row shown, one for the whole view.
*/

/** How one picture is drawn in its run. */
export interface TilePlace {
  /** Gallery's shape, or null for the picture's own (Masonry). */
  ratio: number | null
  labels: TileLabels
  /** Whether its row shows in the details panel. */
  shown: boolean
}

interface ItemTilesProps<Item> {
  items: readonly Item[]
  view: "masonry" | "gallery"
  /** The step of the size buttons (`TILE_WIDTHS`). */
  size: number
  keyOf: (item: Item) => number
  /** Gallery's one shape for every picture, as width over height. */
  galleryRatio: number
  /** The item whose row the details panel shows, if any. */
  shownId: number | null
  /** Optional height estimate for continuous virtualized Masonry before each tile is measured. */
  estimateHeight?: (item: Item, tileWidth: number) => number
  renderTile: (item: Item, place: TilePlace) => ReactNode
}

/** A run of items as pictures, the one whose row the details panel shows ringed. */
export function ItemTiles<Item>({
  items,
  view,
  size,
  keyOf,
  galleryRatio,
  shownId,
  estimateHeight,
  renderTile,
}: ItemTilesProps<Item>) {
  const fallbackEstimate = (item: Item, tileWidth: number) => (estimateHeight ? estimateHeight(item, tileWidth) : tileWidth / galleryRatio)

  return (
    // Padded for the focus outline.
    <div className="p-1">
      {view === "masonry" ? (
        <VirtualMasonry
          items={items}
          size={size}
          keyOf={keyOf}
          estimateHeight={fallbackEstimate}
          render={(item, labels) => (
            <PresentItem itemKey={keyOf(item)} as="div" className="min-w-0">
              {renderTile(item, {
                ratio: null,
                labels,
                shown: keyOf(item) === shownId,
              })}
            </PresentItem>
          )}
        />
      ) : (
        <TiledItems
          items={items}
          view={view}
          size={size}
          render={(item, labels) => (
            <PresentItem key={keyOf(item)} itemKey={keyOf(item)} as="li" className="min-w-0">
              {renderTile(item, {
                ratio: galleryRatio,
                labels,
                shown: keyOf(item) === shownId,
              })}
            </PresentItem>
          )}
        />
      )}
    </div>
  )
}

interface ItemTileProps {
  /** Its item's ID, which `useShownRow` finds it by. */
  id: number
  /** Internal drag-and-drop identifier when this tile supports dragging (Pending). */
  dragId?: string
  place: TilePlace
  title: string
  thumbnailUrl: string | null
  /** Shown if `thumbnailUrl` doesn't load (for instance a live URL behind an uncached preview). */
  fallbackThumbnailUrl?: string | null
  /** Drawn in place of `thumbnailUrl`, centered on a content-sized tile: a small picture of its own, such as a
   * channel's round one. */
  picture?: ReactNode
  /** Shown on a tiny tile without a picture, where its title wouldn't fit. */
  fallbackIcon: LucideIcon
  /** Without a picture: its site's icon (`SiteIcon`), above its title, or in place of `fallbackIcon` on a tiny tile. */
  siteIcon?: ReactNode
  /** Its shape in Masonry until its picture loads, as width over height. */
  shape: number
  /** Its hover text: its title, then what it is and where it stands, a line each. */
  hint: string
  /** What screen readers call it. */
  ariaLabel: string
  /** Faded, such as a download that waits or a link not read yet. */
  dimmed?: boolean
  /** A ring in the danger color, such as a failed download's. */
  failed?: boolean
  /** Inline warning ring and compact bottom banner, such as confirming launch of an executable. */
  warning?: string | null
  /** A label in its top corner, such as where it stands: at the top right when it has a tick box, else the top left. */
  corner?: ReactNode
  /** Interactive badges pinned bottom-right outside the tile button (mirrors, multi-image gallery count). */
  bottomRight?: ReactNode
  /** Across its bottom, such as a download's progress. */
  bottom?: ReactNode
  /** Its tick box at the top left, for acting on several items at once: shown while it's ticked, while any is
   * (`showing`), or while the pointer or the focus is on the picture. */
  selection?: { selected: boolean; showing: boolean; label: string; onSelect: (selected: boolean) => void }
  menuLabel: string
  /** Its actions, read when its menu opens: what its row's buttons do. */
  menuItems: () => ContextMenuItem[]
  /** A click (Enter or Space): shows or hides its row. */
  onToggle: () => void
  /** A double-click, such as opening a download's file. */
  onOpen?: () => void
  /** Spacebar when focused or middle-click: opens the built-in file previewer. */
  onPreview?: () => void
}

/**
 * One item as its picture alone (its title when it has none), its row's actions in its right-click menu (or the menu
 * key's, or Shift+F10's), a click showing its row and a double-click doing `onOpen`. Cards without a full-bleed picture
 * (imageless icon + title/link cards and centered `picture` avatars) shrink to their content in Masonry and on
 * all-imageless Gallery rows, while stretching to match pictured neighbors on mixed Gallery rows; pictured cards keep
 * `shape` until their image loads.
 */
export function ItemTile({
  id,
  dragId,
  place,
  title,
  thumbnailUrl,
  fallbackThumbnailUrl = null,
  picture,
  fallbackIcon: FallbackIcon,
  siteIcon,
  shape,
  hint,
  ariaLabel,
  dimmed = false,
  failed: inDanger = false,
  warning = null,
  corner,
  bottomRight,
  bottom,
  selection,
  menuLabel,
  menuItems,
  onToggle,
  onOpen,
  onPreview,
}: ItemTileProps) {
  const { ratio, labels, shown } = place
  const tile = useRef<HTMLDivElement>(null)
  const menu = useContextMenu(tile)
  const { source, advance } = useImageSource(thumbnailUrl, fallbackThumbnailUrl, { skipFailed: true })
  const [ownRatio, setOwnRatio] = useState<number | null>(() =>
    thumbnailUrl === null ? null : (knownTileShapes.get(thumbnailUrl) ?? null),
  )
  const pictured = !picture && source !== null
  const aspectRatio = tileAspectRatio({ pictured, galleryRatio: ratio, ownRatio, fallbackShape: shape })
  const inGallery = ratio !== null

  return (
    <div
      data-select-key={selection ? String(id) : undefined}
      data-pending-drag-id={dragId}
      className={classes("relative rounded-md", inGallery && "h-full", LIFTS_ON_HOVER)}
    >
      <div
        ref={tile}
        data-tile={id}
        role="button"
        tabIndex={0}
        aria-label={ariaLabel}
        aria-haspopup="menu"
        aria-pressed={shown}
        data-tooltip={hint}
        // The second click of a double-click leaves the row shown by the first.
        onClick={(event) => {
          if (event.detail < 2) onToggle()
        }}
        onDoubleClick={onOpen}
        onMouseDown={(event) => {
          if (event.button === 1 && onPreview) event.preventDefault()
        }}
        onAuxClick={(event) => {
          if (event.button === 1 && onPreview) {
            event.preventDefault()
            onPreview()
          }
        }}
        onContextMenu={menu.onContextMenu}
        onKeyDown={(event) => {
          if (menu.openFromKey(event)) return
          if (event.key === " " && onPreview) {
            event.preventDefault()
            onPreview()
            return
          }
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault()
            onToggle()
          }
        }}
        style={aspectRatio !== undefined ? { aspectRatio } : undefined}
        className={classes(
          "relative block w-full cursor-pointer overflow-hidden rounded-md bg-input",
          inGallery && "h-full",
          LIFTED_SHADOW,
          "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent",
          shown ? "ring-2 ring-accent" : warning ? "ring-2 ring-warning" : inDanger && "ring-2 ring-danger",
        )}
      >
        {picture ? (
          <span className={classes("flex size-full items-center justify-center px-1 py-5", dimmed && "opacity-50")}>
            {picture}
          </span>
        ) : pictured ? (
          <img
            key={source}
            src={sitePictureUrl(source)}
            alt=""
            draggable={false}
            loading="lazy"
            referrerPolicy="no-referrer"
            className={classes("size-full object-cover transition-opacity", dimmed && "opacity-50")}
            onLoad={(event) => {
              const loaded = ownShape(event.currentTarget)
              setOwnRatio(loaded)
              if (loaded !== null && thumbnailUrl !== null) knownTileShapes.set(thumbnailUrl, loaded)
            }}
            onError={advance}
          />
        ) : labels === "hidden" ? (
          <span className="flex size-full min-h-11 items-center justify-center px-2 py-3 text-fg-muted">
            {siteIcon ?? <FallbackIcon size={16} />}
          </span>
        ) : (
          // Without a picture, its title stands in for it, under its site's icon.
          <span
            className={classes(
              "flex size-full flex-col items-center justify-center gap-1.5 overflow-hidden px-2 pt-6",
              // Room for the badges, which would cover the title.
              bottomRight ? "pb-7" : "pb-3",
            )}
          >
            {siteIcon}
            <span
              className={classes(
                // Breaks anywhere, a long link included, so it never sets the width and spills out of the tile.
                "line-clamp-3 max-w-full text-center text-xs font-medium wrap-anywhere",
                dimmed ? "text-fg-muted" : "text-fg-secondary",
              )}
            >
              {title}
            </span>
          </span>
        )}
        {corner && (
          <span
            className={classes(
              "absolute top-1",
              selection ? "right-1 origin-top-right" : "left-1 origin-top-left",
              labels !== "full" && "scale-75",
            )}
          >
            {corner}
          </span>
        )}
        {warning ? (
          <span
            role="status"
            data-tooltip={warning}
            className="absolute inset-x-1 bottom-1 flex items-center gap-1 rounded bg-tooltip px-1.5 py-0.5 text-[11px] leading-tight text-on-tooltip shadow"
          >
            <TriangleAlert size={12} className="shrink-0 text-warning" />
            <span className="truncate">{warning}</span>
          </span>
        ) : (
          bottom
        )}
      </div>
      {bottomRight && labels !== "hidden" && (
        <span
          className={classes(
            "absolute right-1 z-10 flex origin-bottom-right items-center gap-1",
            bottom ? "bottom-[calc(0.25rem+var(--progress-bar-height,4px))]" : "bottom-1",
            labels !== "full" && "scale-75",
          )}
        >
          {bottomRight}
        </span>
      )}
      {selection && (
        // Beside the picture's button rather than inside it, so it's a control of its own.
        <input
          type="checkbox"
          className={classes(
            "absolute top-1.5 left-1.5 size-4 accent-accent transition-opacity",
            !selection.selected &&
              !selection.showing &&
              "opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 focus-visible:opacity-100",
          )}
          aria-label={selection.label}
          data-tooltip={selection.label}
          checked={selection.selected}
          onChange={(event) => selection.onSelect(event.target.checked)}
        />
      )}
      {menu.at && <ContextMenu label={menuLabel} items={menuItems()} at={menu.at} onClose={menu.close} />}
    </div>
  )
}
