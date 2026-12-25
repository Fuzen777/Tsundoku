import { Fragment, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react"
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  ChevronDown,
  ChevronRight,
  Folder,
  type LucideIcon,
} from "lucide-react"
import { bundled, groupPath, sharedBundles, type GroupPlace, type ItemGroup, type ListEntry } from "../arrange"
import { useFoldedGroups, type FoldedGroups, type GroupedView } from "../foldedGroups"
import { ListKeysContext, useListKeys } from "../presence"
import { scrollWithin } from "../scrollWithin"
import { strings } from "../strings"
import { showTooltipNow } from "../tooltips"
import { useTwoStepConfirm } from "../twoStepConfirm"
import { useContextMenu } from "../useContextMenu"
import {
  resolveDomStickyBreadcrumb,
  STICKY_BREADCRUMB_HEIGHT,
  type DomGroupMeasure,
  type StickyBreadcrumbState,
} from "../virtualGroups"
import { usePageScrollElement } from "../virtualRows"
import type { ContextMenuItem } from "./ContextMenu"
import { ContextMenu } from "./ContextMenu"
import { SelectInput } from "./Field"
import { IconButton } from "./IconButton"
import { SegmentedControl, ToggleButton } from "./SegmentedControl"
import { Collapsible } from "./Collapsible"
import { PresentItem } from "./PresentItem"
import { SizeTotalLabel } from "./SizeTotalLabel"
import { StickyGroupBreadcrumb } from "./StickyGroupBreadcrumb"
import { classes, DANGER_ARMED_CLASSES } from "./styles"
import { Tooltip } from "./Tooltip"

const text = strings.lists

/** What a list can be grouped by, each named as the toolbar's buttons name it. */
type GroupName = keyof typeof text.groups

/** How a list is grouped and sorted, as its toolbar changes it. */
interface Arrangement<Group extends GroupName, Sort extends string> {
  group: Group
  sort: Sort
  descending: boolean
  /** Grouped by where each item stands first: a switch of its own, for the lists that have it. */
  byStatus?: boolean
}

interface ArrangeControlsProps<Group extends GroupName, Sort extends string> {
  arrangement: Arrangement<Group, Sort>
  /** The groupings offered, in order: None first. */
  groups: readonly Group[]
  sorts: readonly { value: Sort; label: string }[]
  onChange: (changes: Partial<Arrangement<Group, Sort>>) => void
  disabled?: boolean
}

/**
 * How the Pending, Downloads, History and Torrents views group and sort their lists: Status, a switch of its own, where
 * the list has it, then the groupings side by side, then the sort and its direction.
 */
export function ArrangeControls<Group extends GroupName, Sort extends string>({
  arrangement,
  groups,
  sorts,
  onChange,
  disabled = false,
}: ArrangeControlsProps<Group, Sort>) {
  const { descending, byStatus } = arrangement
  return (
    <div className="flex flex-wrap items-center gap-2">
      <span className="text-xs text-fg-secondary">{text.groupBy}</span>
      {byStatus !== undefined && (
        <ToggleButton
          label={text.byStatus}
          hint={text.byStatusHint}
          pressed={byStatus}
          disabled={disabled}
          onChange={(pressed) => onChange({ byStatus: pressed })}
        />
      )}
      <SegmentedControl
        label={text.groupBy}
        options={groups.map((group) => ({ value: group, label: text.groups[group] }))}
        value={arrangement.group}
        disabled={disabled}
        onChange={(group) => onChange({ group })}
      />
      <SelectInput
        aria-label={text.sortBy}
        data-tooltip={text.sortBy}
        value={arrangement.sort}
        disabled={disabled}
        onChange={(event) => onChange({ sort: event.target.value as Sort })}
      >
        {sorts.map((sort) => (
          <option key={sort.value} value={sort.value}>
            {sort.label}
          </option>
        ))}
      </SelectInput>
      <IconButton
        label={descending ? text.descending : text.ascending}
        icon={descending ? ArrowDownWideNarrow : ArrowUpNarrowWide}
        variant="secondary"
        disabled={disabled}
        onClick={() => onChange({ descending: !descending })}
      />
    </div>
  )
}

interface GroupedListProps<Item> {
  /** Which view's list it is: each remembers the groups folded away in it. */
  view: GroupedView
  /** Separate presence-tracking key when a view renders multiple `GroupedList`s (e.g. Needs Attention and Other Links). */
  listKey?: string
  groups: readonly ItemGroup<Item>[]
  /** Whether to show the groups' headings: off when the list isn't grouped. */
  grouped: boolean
  keyOf: (item: Item) => number
  renderItem: (item: Item) => ReactNode
  /** With it, the items that follow one another outside a source's heading are drawn together, and so are a source's
   * (the Downloads view's pictures); without it, each is `renderItem`'s. */
  renderItems?: (items: readonly Item[]) => ReactNode
  /** With it, each heading has a box that ticks or unticks every item in its group (Pending). */
  selection?: GroupSelection<Item>
  /** What a heading shows after its count, such as a group's new items (Watched). */
  headingExtra?: (group: ItemGroup<Item>) => ReactNode
  /** Optional internal drag-and-drop target ID assigned to a group heading. */
  dropTargetId?: (group: ItemGroup<Item>, path: string) => string | undefined
  /** What can be done to a group's items at once: every action in its heading's right-click menu, the obvious ones
   * also as small icons after it. `path` names the heading as the sidebar's chapters do (`groupPath`), so a view whose
   * list shows only some of its items can act on the whole group. */
  groupActions?: (group: ItemGroup<Item>, path: string) => readonly HeadingAction[]
  /** The view's folded groups, when the view changes them too (Watched's Expand All); else the list keeps its own. */
  folds?: FoldedGroups
  /** With it, the items from one source sit together under a heading of their own wherever they fall (the Queue's
   * downloads picked from one channel). */
  bundles?: Bundling<Item>
  /** Pins group and nested subgroup headings under `stickyTop` while scrolling through their items (Torrents). */
  stickyHeaders?: boolean
  /** Sticky `top` offset in pixels for top-level headings (e.g. `COMPACT_COLUMNS_HEIGHT` in Compact). */
  stickyTop?: number
}

/** How a list keeps the items from one source together. */
export interface Bundling<Item> {
  /** The bundle key an item belongs to, or null for an item added on its own. */
  keyOf: (item: Item) => string | null
  /** Optional predicate keeping a single-item bundle grouped under its own header (used by Packages). */
  keepSingle?: (key: string) => boolean
  /** Draws a bundle's items in one part of the list: its heading, then `rows` unless it's folded. */
  render: (bundle: ShownBundle<Item>) => ReactNode
}

/** A source's items as a list shows them, with whether they're folded away. */
export interface ShownBundle<Item> {
  items: readonly Item[]
  folded: boolean
  onFold: () => void
  /** Its items' rows (or `renderItems`'). */
  rows: ReactNode
}

/** A direct action on every item of a group, or those it fits, from the group's heading. */
export interface HeadingDirectAction {
  /** What it does, with how many it does it to ("Remove 12 Links"): the menu item's text, and the icon's tooltip. */
  label: string
  icon: LucideIcon
  onSelect: () => void
  /** A destructive action, in the danger color in the menu. */
  danger?: boolean
  /** When set, first click arms the icon and menu item in danger red with `confirmLabel`; second click confirms. */
  confirmLabel?: string
  /** Optional target identity for two-step confirmation so changing the group's items disarms it automatically. */
  confirmTarget?: string
  /** One of the group's obvious actions, also shown as a small icon after the heading, so it takes one click. */
  inline?: boolean
  /** Can't be done now (an action of the view's is running): its icon is off, and without `tooltip` the menu leaves it out. */
  disabled?: boolean
  /** Tooltip shown on the inline icon and menu item (for instance, why the action is disabled). */
  tooltip?: string
}

/** A submenu action in a group heading's right-click menu. */
export interface HeadingSubmenuAction {
  label: string
  icon: LucideIcon
  items: readonly ContextMenuItem[]
  inline?: false
  disabled?: boolean
}

/** An action on every item of a group, or those it fits, from the group's heading. */
export type HeadingAction = HeadingDirectAction | HeadingSubmenuAction

function isInlineAction(action: HeadingAction): action is HeadingDirectAction {
  return !("items" in action) && Boolean(action.inline)
}

/** A list's ticked items, for the boxes on its groups' headings. */
export interface GroupSelection<Item> {
  isSelected: (item: Item) => boolean
  /** Ticks (`selected`) or unticks every item of a group. */
  onSelect: (items: readonly Item[], selected: boolean) => void
}

/**
 * A list of cards, under a heading per group when it's grouped: the group's name (a folder's path with its icon) and
 * how many it holds. A status's group holds the other grouping's groups under smaller headings. Clicking a heading
 * folds its group away; each view remembers which while the app runs. With `selection`, a box before each heading
 * ticks its whole group. With `bundles`, the items of a source two or more share sit together under its own heading in
 * each group they're in, where the first of them comes; it folds the same way. Each heading's section is marked with its
 * key as `data-chapter`, which the sidebar's chapters go to (`chaptersOf`). With `groupActions`, a right-click on a
 * heading opens what can be done to its group, the obvious actions also shown as icons after it.
 */
export function GroupedList<Item>({
  view,
  listKey,
  groups,
  grouped,
  keyOf,
  renderItem,
  renderItems,
  selection,
  headingExtra,
  dropTargetId,
  groupActions,
  folds,
  bundles,
  stickyHeaders = true,
  stickyTop = 0,
}: GroupedListProps<Item>) {
  const ownFolds = useFoldedGroups(view)
  const { collapsed, toggle } = folds ?? ownFolds
  const scrollEl = usePageScrollElement()
  const containerRef = useRef<HTMLDivElement>(null)
  const sectionsRef = useRef<HTMLDivElement>(null)
  const [pinned, setPinned] = useState<StickyBreadcrumbState | null>(null)
  // A new item fades in, one that left collapses away (presence.ts).
  const listKeys = useListKeys(listKey ?? view, groups.flatMap((group) => group.items).map(keyOf))

  const groupByPath = useMemo(() => {
    const map = new Map<string, ItemGroup<Item>>()
    const walk = (group: ItemGroup<Item>, prefix: string, nested: boolean) => {
      const key = groupPath(prefix, group.key)
      if (nested && group.key === "") return
      map.set(key, group)
      if (group.subgroups) {
        for (const sub of group.subgroups) walk(sub, key, true)
      }
    }
    for (const group of groups) walk(group, "", false)
    return map
  }, [groups])

  useEffect(() => {
    if (!grouped || !stickyHeaders || !scrollEl || !containerRef.current || !sectionsRef.current) {
      return
    }
    const container = containerRef.current
    const sectionsEl = sectionsRef.current
    const measure = () => {
      const scrollerTop = scrollEl.getBoundingClientRect().top + stickyTop
      const containerRect = container.getBoundingClientRect()
      const topSections = [...sectionsEl.children].filter(
        (node): node is HTMLElement => node instanceof HTMLElement && node.dataset.chapter !== undefined,
      )
      const measures: DomGroupMeasure[] = topSections.map((sectionEl) => {
        const rect = sectionEl.getBoundingClientRect()
        const path = sectionEl.dataset.chapter ?? ""
        const nestedSections = [...sectionEl.querySelectorAll<HTMLElement>("section[data-chapter]")].filter(
          (node) => node !== sectionEl,
        )
        return {
          path,
          top: rect.top,
          bottom: rect.bottom,
          collapsed: collapsed.has(path),
          nested: nestedSections.map((nestedEl) => {
            const nestedRect = nestedEl.getBoundingClientRect()
            const nestedPath = nestedEl.dataset.chapter ?? ""
            return {
              path: nestedPath,
              top: nestedRect.top,
              bottom: nestedRect.bottom,
              collapsed: collapsed.has(nestedPath),
            }
          }),
        }
      })
      const next = resolveDomStickyBreadcrumb(measures, containerRect.bottom, scrollerTop)
      setPinned((current) => {
        if (current === null && next === null) return current
        if (
          current !== null &&
          next !== null &&
          current.topPath === next.topPath &&
          current.nestedPath === next.nestedPath &&
          current.pushY === next.pushY
        ) {
          return current
        }
        return next
      })
    }
    measure()
    scrollEl.addEventListener("scroll", measure, { passive: true })
    const observer = new ResizeObserver(measure)
    observer.observe(scrollEl)
    observer.observe(container)
    return () => {
      scrollEl.removeEventListener("scroll", measure)
      observer.disconnect()
    }
  }, [grouped, stickyHeaders, scrollEl, stickyTop, groups, collapsed])
  const row = (item: Item) => (
    <PresentItem key={keyOf(item)} itemKey={keyOf(item)}>
      {renderItem(item)}
    </PresentItem>
  )
  // A source with one item in the whole list shows it on its own; one with more shows each under its heading, even one
  // alone in its group (grouped by status, say).
  const shared = bundles ? sharedBundles(groups.flatMap((group) => group.items), bundles.keyOf) : null
  // `path` names the group the items are in, so a source's items folded in one group stay unfolded in another.
  const rows = (items: readonly Item[], path: string) => {
    const sharedKeyOf = (item: Item) => {
      const key = bundles?.keyOf(item) ?? null
      return key !== null && (shared?.has(key) || bundles?.keepSingle?.(key)) ? key : null
    }
    const entries: ListEntry<Item>[] = bundles && shared ? bundled(items, sharedKeyOf) : items.map((item) => ({ item }))
    const drawn: ReactNode[] = []
    // Items outside a source's heading that follow one another, drawn together by `renderItems`.
    let run: Item[] = []
    const endRun = () => {
      if (run.length === 0) return
      drawn.push(<Fragment key={`${path}/run:${drawn.length}`}>{renderItems?.(run)}</Fragment>)
      run = []
    }
    for (const entry of entries) {
      if (!entry.bundle) {
        if (renderItems) run.push(entry.item)
        else drawn.push(row(entry.item))
        continue
      }
      endRun()
      const key = `${path}/bundle:${entry.bundle.key}`
      drawn.push(
        <Fragment key={key}>
          {bundles?.render({
            items: entry.bundle.items,
            folded: collapsed.has(key),
            onFold: () => toggle(key),
            rows: renderItems ? renderItems(entry.bundle.items) : entry.bundle.items.map(row),
          })}
        </Fragment>,
      )
    }
    endRun()
    return drawn
  }
  if (!grouped) {
    return (
      <ListKeysContext value={listKeys}>
        <div className="flex flex-col gap-2">{rows(groups.flatMap((group) => group.items), "")}</div>
      </ListKeysContext>
    )
  }

  const section = (group: ItemGroup<Item>, path: string, nested: boolean): ReactNode => {
    const key = groupPath(path, group.key)
    // Items in no group of the second grouping sit under their status's heading without one of their own.
    if (nested && group.key === "") return <Fragment key={key}>{rows(group.items, key)}</Fragment>
    const isCollapsed = collapsed.has(key)
    const headingTop = nested ? stickyTop + STICKY_BREADCRUMB_HEIGHT : stickyTop
    const dropId = dropTargetId?.(group, key)
    return (
      <section
        key={key}
        data-chapter={key}
        data-pending-drop-id={dropId}
        style={stickyHeaders ? { scrollMarginTop: headingTop } : undefined}
        className={classes(
          "flex flex-col",
          !stickyHeaders && "scroll-mt-2",
          nested ? "gap-2" : "gap-3",
          dropId && "-mx-1.5 rounded-lg p-1.5 transition-colors",
        )}
      >
        <GroupHeading
          group={group}
          count={group.items.length}
          items={group.items}
          folded={isCollapsed}
          onFold={() => toggle(key)}
          nested={nested}
          before={selection && <GroupCheckbox items={group.items} selection={selection} label={group.label} />}
          after={headingExtra?.(group)}
          actions={groupActions?.(group, key)}
        />
        {/* Folding and unfolding slide (Collapsible); what's folded away isn't drawn. */}
        <Collapsible
          open={!isCollapsed}
          gap={nested ? 2 : 3}
          className={classes("flex flex-col", group.subgroups || !nested ? "gap-3" : "gap-2")}
        >
          {group.subgroups ? group.subgroups.map((subgroup) => section(subgroup, key, true)) : rows(group.items, key)}
        </Collapsible>
      </section>
    )
  }
  const activeTopGroup = stickyHeaders && pinned ? groupByPath.get(pinned.topPath) : undefined
  const activeNestedGroup =
    stickyHeaders && pinned?.nestedPath ? groupByPath.get(pinned.nestedPath) : undefined
  const deepestPath = activeNestedGroup && pinned?.nestedPath ? pinned.nestedPath : pinned?.topPath
  const deepestGroup = activeNestedGroup ?? activeTopGroup

  return (
    <ListKeysContext value={listKeys}>
      <div ref={containerRef}>
        {activeTopGroup && pinned && deepestGroup && deepestPath && (
          <StickyGroupBreadcrumb
            top={{
              group: activeTopGroup,
              path: pinned.topPath,
              count: activeTopGroup.items.length,
              items: activeTopGroup.items,
            }}
            nested={
              activeNestedGroup && pinned.nestedPath
                ? {
                    group: activeNestedGroup,
                    path: pinned.nestedPath,
                    count: activeNestedGroup.items.length,
                    items: activeNestedGroup.items,
                  }
                : null
            }
            pushY={pinned.pushY}
            stickyTop={stickyTop}
            onFold={() => toggle(deepestPath)}
            onJumpTo={(path) => {
              const target = sectionsRef.current?.querySelector<HTMLElement>(
                `[data-chapter="${CSS.escape(path)}"]`,
              )
              if (target) scrollWithin(target, "start", "smooth")
            }}
            before={
              selection && (
                <GroupCheckbox items={deepestGroup.items} selection={selection} label={deepestGroup.label} />
              )
            }
            after={headingExtra?.(deepestGroup)}
            actions={groupActions?.(deepestGroup, deepestPath)}
            dropId={dropTargetId?.(deepestGroup, deepestPath)}
          />
        )}
        <div ref={sectionsRef} className="flex flex-col gap-4">
          {groups.map((group) => section(group, "", false))}
        </div>
      </div>
    </ListKeysContext>
  )
}

interface GroupHeadingProps {
  group: GroupPlace
  /** How many items it holds. */
  count: number
  /** Its items, whose size together follows the count while the list weighs them (`SizeOfContext`). */
  items?: readonly unknown[]
  folded: boolean
  onFold: () => void
  /** A heading inside a status's group: smaller, and indented. */
  nested?: boolean
  /** Before it, such as the box that ticks the whole group. */
  before?: ReactNode
  /** After it, such as the group's new items. */
  after?: ReactNode
  /** What can be done to the group's items: its right-click menu (or the menu key's on the heading), the `inline`
   * ones also as small icons after it, after `after`. */
  actions?: readonly HeadingAction[]
  dropId?: string
  style?: CSSProperties
  className?: string
}

/** A group's heading, which folds it away or back: its name (a folder's path with its icon) and how many it holds.
 * Every view's grouped list draws this one, so they look alike. In-flow headings always stay plain and borderless;
 * pinned scrolling state renders in `StickyGroupBreadcrumb`. */
export function GroupHeading({
  group,
  count,
  items,
  folded,
  onFold,
  nested = false,
  before,
  after,
  actions = [],
  dropId,
  style,
  className,
}: GroupHeadingProps) {
  const Chevron = folded ? ChevronRight : ChevronDown
  const foldButton = useRef<HTMLButtonElement>(null)
  const menu = useContextMenu(foldButton)
  const menuItems = actions.filter((action) => !action.disabled || ("tooltip" in action && action.tooltip !== undefined))
  const inline = actions.filter(isInlineAction)
  return (
    <div
      style={style}
      data-pending-drop-id={dropId}
      className={classes(
        "flex min-w-0 items-center gap-2",
        nested && "pl-4",
        dropId && "-mx-1.5 rounded-md px-1.5 py-0.5",
        className,
      )}
      onContextMenu={menuItems.length > 0 ? menu.onContextMenu : undefined}
    >
      {before}
      <button
        ref={foldButton}
        type="button"
        aria-expanded={!folded}
        aria-label={folded ? text.expand(group.label) : text.collapse(group.label)}
        aria-haspopup={menuItems.length > 0 ? "menu" : undefined}
        onClick={onFold}
        onKeyDown={(event) => {
          if (menuItems.length > 0) menu.openFromKey(event)
        }}
        className={classes(
          "flex min-w-0 items-center gap-1.5 rounded text-left text-xs text-fg-secondary hover:text-fg focus-visible:outline-2 focus-visible:outline-accent",
          nested ? "font-medium" : "font-semibold",
        )}
      >
        <Chevron size={14} className="shrink-0" aria-hidden />
        {group.folder && <Folder size={14} className="shrink-0" aria-hidden />}
        <span className="truncate" data-tooltip={group.label}>
          {group.label}
        </span>
        <span className="shrink-0 font-normal text-fg-muted tabular-nums">{count}</span>
        {items && <SizeTotalLabel items={items} separated className="font-normal text-fg-muted" />}
      </button>
      {after}
      {inline.length > 0 && (
        <span className="flex shrink-0 items-center gap-0.5">
          {inline.map((action) => (
            <HeadingActionButton key={action.label} action={action} />
          ))}
        </span>
      )}
      {menu.at && (
        <ContextMenu label={text.groupActions(group.label)} items={menuItems} at={menu.at} onClose={menu.close} />
      )}
    </div>
  )
}

/** One of a heading's obvious actions: its icon alone, as small as the heading's chevron and without a button's box,
 * in muted text until the pointer is on it, its label as its tooltip. With `confirmLabel`, the first click arms it in
 * danger red and shows `confirmLabel` until clicked again or reset. */
export function HeadingActionButton({ action }: { action: HeadingDirectAction }) {
  const { label, tooltip, icon: Icon, onSelect, disabled, confirmLabel, confirmTarget } = action
  const buttonRef = useRef<HTMLButtonElement>(null)
  const confirm = useTwoStepConfirm({
    targetKey: confirmTarget ?? label,
    enabled: Boolean(confirmLabel) && !disabled,
    containerRef: buttonRef,
  })
  useEffect(() => {
    if (confirm.armed) showTooltipNow(buttonRef.current)
  }, [confirm.armed])
  const shownLabel = confirm.armed && confirmLabel ? confirmLabel : label
  return (
    <Tooltip label={confirm.armed && confirmLabel ? confirmLabel : (tooltip ?? label)}>
      <button
        ref={buttonRef}
        type="button"
        aria-label={shownLabel}
        disabled={disabled}
        onClick={() => (confirmLabel ? confirm.trigger(onSelect) : onSelect())}
        className={classes(
          "flex size-5 items-center justify-center rounded transition-colors",
          confirm.armed ? DANGER_ARMED_CLASSES : "text-fg-muted hover:text-fg",
          "focus-visible:outline-2 focus-visible:outline-accent disabled:pointer-events-none disabled:opacity-40",
        )}
      >
        <Icon size={14} aria-hidden />
      </button>
    </Tooltip>
  )
}

/** A group heading's box: ticked when all its items are, part-ticked when some are; it ticks or unticks them all. */
export function GroupCheckbox<Item>({
  items,
  selection,
  label,
}: {
  items: readonly Item[]
  selection: GroupSelection<Item>
  label: string
}) {
  const selectedCount = items.filter(selection.isSelected).length
  const all = items.length > 0 && selectedCount === items.length
  return (
    <input
      type="checkbox"
      className="size-4 shrink-0 accent-accent"
      aria-label={text.selectGroup(label)}
      data-tooltip={text.selectGroup(label)}
      checked={all}
      ref={(box) => {
        if (box) box.indeterminate = selectedCount > 0 && !all
      }}
      onChange={() => selection.onSelect(items, !all)}
    />
  )
}
