import { useRef, type ReactNode } from "react"
import { ChevronDown, ChevronRight, Folder } from "lucide-react"
import type { GroupPlace } from "../arrange"
import { strings } from "../strings"
import { useContextMenu } from "../useContextMenu"
import { STICKY_BREADCRUMB_HEIGHT } from "../virtualGroups"
import { HeadingActionButton, type HeadingAction, type HeadingDirectAction } from "./ArrangedList"
import { ContextMenu } from "./ContextMenu"
import { SizeTotalLabel } from "./SizeTotalLabel"

const text = strings.lists

function isInlineAction(action: HeadingAction): action is HeadingDirectAction {
  return !("items" in action) && Boolean(action.inline)
}

export interface BreadcrumbSegment {
  group: GroupPlace
  path: string
  count: number
  items?: readonly unknown[]
}

interface StickyGroupBreadcrumbProps {
  top: BreadcrumbSegment
  nested?: BreadcrumbSegment | null
  pushY?: number
  stickyTop?: number
  onFold: () => void
  onJumpTo?: (path: string) => void
  before?: ReactNode
  after?: ReactNode
  actions?: readonly HeadingAction[]
  dropId?: string
}

/**
 * Single-line (28 px) surface-matched sticky breadcrumb shared by `GroupedList`, `VirtualGroupedListBody`, and
 * `HistoryView`. Renders 1-level headings (`Group N`) and 2-level nested headings (`Top › Subgroup N`) inside a
 * zero-height sticky overlay so pinning causes no layout shift, with smooth push-off as the next group scrolls up.
 */
export function StickyGroupBreadcrumb({
  top,
  nested = null,
  pushY = 0,
  stickyTop = 0,
  onFold,
  onJumpTo,
  before,
  after,
  actions = [],
  dropId,
}: StickyGroupBreadcrumbProps) {
  const deepest = nested ?? top
  const foldButton = useRef<HTMLButtonElement>(null)
  const menu = useContextMenu(foldButton)
  const menuItems = actions.filter((action) => !action.disabled || ("tooltip" in action && action.tooltip !== undefined))
  const inline = actions.filter(isInlineAction)

  return (
    <div className="sticky z-20 h-0 overflow-visible" style={{ top: stickyTop }} data-sticky-overlay>
      <div
        className="pointer-events-none absolute -inset-x-1 top-0 overflow-hidden"
        style={{ height: STICKY_BREADCRUMB_HEIGHT + 8 }}
      >
        <div
          data-sticky-breadcrumb
          data-pending-drop-id={dropId}
          style={pushY ? { transform: `translateY(${pushY}px)` } : undefined}
          className="pointer-events-auto flex h-7 min-w-0 items-center gap-2 border-b border-line bg-surface-solid px-1 shadow-xs"
          onContextMenu={menuItems.length > 0 ? menu.onContextMenu : undefined}
        >
          {before}
          {!nested ? (
            <button
              ref={foldButton}
              type="button"
              aria-expanded
              aria-label={text.collapse(top.group.label)}
              aria-haspopup={menuItems.length > 0 ? "menu" : undefined}
              onClick={onFold}
              onKeyDown={(event) => {
                if (menuItems.length > 0) menu.openFromKey(event)
              }}
              className="flex min-w-0 items-center gap-1.5 rounded text-left text-xs font-semibold text-fg-secondary hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
            >
              <ChevronDown size={14} className="shrink-0" aria-hidden />
              {top.group.folder && <Folder size={14} className="shrink-0" aria-hidden />}
              <span className="truncate" data-tooltip={top.group.label}>
                {top.group.label}
              </span>
              <span className="shrink-0 font-normal text-fg-muted tabular-nums">{top.count}</span>
              {top.items && <SizeTotalLabel items={top.items} separated className="font-normal text-fg-muted" />}
            </button>
          ) : (
            <div className="flex min-w-0 items-center gap-1">
              <button
                ref={foldButton}
                type="button"
                aria-expanded
                aria-label={text.collapse(nested.group.label)}
                aria-haspopup={menuItems.length > 0 ? "menu" : undefined}
                onClick={onFold}
                onKeyDown={(event) => {
                  if (menuItems.length > 0) menu.openFromKey(event)
                }}
                className="flex size-5 shrink-0 items-center justify-center rounded text-fg-secondary hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
              >
                <ChevronDown size={14} aria-hidden />
              </button>
              <button
                type="button"
                onClick={() => onJumpTo?.(top.path)}
                data-tooltip={top.group.label}
                className="min-w-0 shrink truncate rounded text-xs font-medium text-fg-muted hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
              >
                {top.group.label}
              </button>
              <ChevronRight size={12} className="shrink-0 text-fg-muted" aria-hidden />
              <button
                type="button"
                onClick={() => onJumpTo?.(nested.path)}
                className="flex min-w-0 items-center gap-1.5 rounded text-left text-xs font-semibold text-fg-secondary hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
              >
                {nested.group.folder && <Folder size={14} className="shrink-0" aria-hidden />}
                <span className="truncate" data-tooltip={nested.group.label}>
                  {nested.group.label}
                </span>
                <span className="shrink-0 font-normal text-fg-muted tabular-nums">{nested.count}</span>
                {nested.items && (
                  <SizeTotalLabel items={nested.items} separated className="font-normal text-fg-muted" />
                )}
              </button>
            </div>
          )}
          {after}
          {inline.length > 0 && (
            <span className="ml-auto flex shrink-0 items-center gap-0.5">
              {inline.map((action) => (
                <HeadingActionButton key={action.label} action={action} />
              ))}
            </span>
          )}
          {menu.at && (
            <ContextMenu
              label={text.groupActions(deepest.group.label)}
              items={menuItems}
              at={menu.at}
              onClose={menu.close}
            />
          )}
        </div>
      </div>
    </div>
  )
}
