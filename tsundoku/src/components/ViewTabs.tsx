import { useLayoutEffect, useRef, type ReactNode } from "react"
import { Check, Loader2 } from "lucide-react"
import { mainNavItems, settingsNavItem, type NavItem, type ViewId } from "../navigation"
import { viewKeys } from "../shortcuts"
import { strings } from "../strings"
import { classes } from "./styles"

interface ViewTabsProps {
  current: ViewId
  /** Opens a view, or takes the open one back to its top. */
  onSelect: (view: ViewId) => void
  /** A count shown beside a view's name, such as the downloads not done yet beside Downloads. */
  counts?: Partial<Record<ViewId, number>>
  /** Optional subtle amber attention indicator (and tooltip detail) on a view tab. */
  attention?: Partial<Record<ViewId, string>>
  /** Replaces a view's tab icon with an inline spinner while keeping width and count badges stable. */
  busy?: Partial<Record<ViewId, boolean>>
  /** Replaces a view's tab icon with a checkmark: its work ended while another view was open. */
  finished?: Partial<Record<ViewId, boolean>>
  /** Live override for a tab's tooltip text (e.g. active Feeds check progress). */
  tooltips?: Partial<Record<ViewId, string>>
  /** What right-clicking a view's tab does in its stead of a menu, such as Feeds' Check All. */
  contextActions?: Partial<Record<ViewId, () => void>>
  /** What stands just before Settings: the speeds and the Pause button. */
  beforeSettings?: ReactNode
}

/** How far in from each side of its tab the accent line starts and ends, in pixels (the tabs' padding). */
const UNDERLINE_INSET = 12
/** The accent line's own width, in pixels, which it's stretched or squeezed from to its tab's: moved and sized by a
 * transform alone, it glides on even while the view it opens is being drawn. */
const UNDERLINE_WIDTH = 100

/**
 * The views as tabs along the top of the window, over the content layer, Settings at the right end with
 * `beforeSettings` just before it. The open one is marked by an accent line under it, which glides to the next tab
 * opened (DESIGN.md → Motion). When they don't fit with their names (a narrow window), only their icons and counts
 * show, each name staying in its hover text and for screen readers.
 */
export function ViewTabs({
  current,
  onSelect,
  counts = {},
  attention = {},
  busy = {},
  finished = {},
  tooltips = {},
  contextActions = {},
  beforeSettings,
}: ViewTabsProps) {
  const nav = useRef<HTMLElement>(null)
  const line = useRef<HTMLSpanElement>(null)
  // The tab the line was last placed under, and where.
  const placedFor = useRef<ViewId | null>(null)
  const placedAt = useRef("")
  // Placed under the open tab before the first paint, and again whenever a tab's width changes (a count, the names
  // leaving or coming back), at once; only a change of tab glides.
  useLayoutEffect(() => {
    const tabs = nav.current
    const mark = line.current
    if (!tabs || !mark) return
    const place = () => {
      const tab = tabs.querySelector<HTMLElement>("[aria-current=page]")
      if (!tab) return
      const transform = `translateX(${tab.offsetLeft + UNDERLINE_INSET}px) scaleX(${(tab.offsetWidth - 2 * UNDERLINE_INSET) / UNDERLINE_WIDTH})`
      if (placedAt.current === transform) return
      const glides = placedFor.current !== null && placedFor.current !== current
      placedFor.current = current
      placedAt.current = transform
      mark.style.transition = glides ? "" : "none"
      mark.style.transform = transform
      mark.style.visibility = "visible"
    }
    place()
    const observer = new ResizeObserver(place)
    for (const tab of tabs.children) observer.observe(tab)
    return () => observer.disconnect()
  }, [current])

  const tab = (item: NavItem) => (
    <ViewTab
      key={item.id}
      item={item}
      selected={item.id === current}
      count={counts[item.id]}
      attention={attention[item.id]}
      busy={busy[item.id]}
      finished={finished[item.id]}
      tooltip={tooltips[item.id]}
      onContextAction={contextActions[item.id]}
      onSelect={onSelect}
    />
  )
  return (
    <nav ref={nav} aria-label={strings.nav.views} className="@container relative flex min-w-0 flex-1 items-center gap-1">
      {mainNavItems.map(tab)}
      <div className="flex-1" />
      {beforeSettings && <div className="flex shrink-0 items-center gap-2 pr-1">{beforeSettings}</div>}
      {tab(settingsNavItem)}
      <span
        ref={line}
        aria-hidden
        style={{ visibility: "hidden", width: UNDERLINE_WIDTH }}
        className="pointer-events-none absolute bottom-0 left-0 h-0.5 origin-left rounded-full bg-accent transition-transform duration-200 ease-decelerate motion-reduce:transition-none"
      />
    </nav>
  )
}

interface ViewTabProps {
  item: NavItem
  selected: boolean
  count?: number
  attention?: string
  busy?: boolean
  finished?: boolean
  tooltip?: string
  onContextAction?: () => void
  onSelect: (view: ViewId) => void
}

/** A tab, its icon then its name: a plain button rather than a `<Button>`, like the sidebar's chapters (DESIGN.md →
 * Buttons). */
function ViewTab({ item, selected, count, attention, busy, finished, tooltip, onContextAction, onSelect }: ViewTabProps) {
  const Icon = item.icon
  const baseTooltip = tooltip ?? item.label
  return (
    <button
      type="button"
      aria-current={selected ? "page" : undefined}
      data-tooltip={attention ? `${baseTooltip}\n${attention}` : baseTooltip}
      data-tooltip-keys={viewKeys(item.id)}
      onClick={() => onSelect(item.id)}
      onContextMenu={
        onContextAction &&
        ((event) => {
          event.preventDefault()
          onContextAction()
        })
      }
      className={classes(
        "flex h-9 shrink-0 items-center gap-2 rounded-md px-3 transition-colors focus-visible:outline-2 focus-visible:outline-accent",
        selected ? "text-fg" : "text-fg-secondary hover:bg-input hover:text-fg",
      )}
    >
      <span className="relative inline-flex shrink-0">
        {busy ? (
          <Loader2 size={16} className="motion-safe:animate-spin" aria-hidden />
        ) : finished ? (
          <Check size={16} strokeWidth={2.5} className="text-success" aria-hidden />
        ) : (
          <Icon size={16} />
        )}
        {attention && <span aria-hidden className="absolute -top-1 -right-1 size-2 rounded-full bg-warning" />}
      </span>
      {/* Every tab's name fits from about 66 rem, with two-digit counts and the speeds and Pause button before Settings;
          under 68 rem, the icons alone. */}
      <span className="@max-[68rem]:sr-only">{item.label}</span>
      {attention && <span className="sr-only"> — {attention}</span>}
      {count !== undefined && count > 0 && (
        <span className="min-w-5 rounded-full bg-accent-fill px-1.5 text-center text-xs font-medium text-on-accent tabular-nums">
          {count}
        </span>
      )}
    </button>
  )
}
