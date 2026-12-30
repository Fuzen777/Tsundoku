import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react"
import {
  layoutMasonry,
  pruneMasonryHeights,
  tileLabelsFor,
  visibleMasonryPlacements,
  type MasonryLayout,
  type TileLabels,
} from "../masonryLayout"
import { DEFAULT_OVERSCAN } from "../virtualGroups"
import { usePageScrollElement } from "../virtualRows"

const EMPTY_HEIGHTS: ReadonlyMap<string, number> = new Map()
const INITIAL_WINDOW = { top: 0, bottom: 1200 }

interface VirtualMasonryProps<Item, Key extends string | number> {
  items: readonly Item[]
  size: number
  /** Pre-measured container width when provided by a parent (such as `MediaTiles`). */
  width?: number
  /** Explicit scroll element when the masonry renders inside its own scroller instead of `Page`. */
  scrollElement?: HTMLElement | null
  overscan?: number
  keyOf: (item: Item) => Key
  estimateHeight: (item: Item, tileWidth: number) => number
  render: (item: Item, labels: TileLabels) => ReactNode
  onLayout?: (layout: MasonryLayout<Key>) => void
  className?: string
}

/** The heights of the tiles drawn in `list` that `known` doesn't have yet, by key. */
function heightsOfNewTiles(list: HTMLElement, known: ReadonlyMap<string, number>): [string, number][] {
  const heights: [string, number][] = []
  for (const element of list.children) {
    const tile = element as HTMLElement
    const key = tile.dataset.masonryKey ?? ""
    if (key && !known.has(key) && tile.offsetHeight > 0) heights.push([key, tile.offsetHeight])
  }
  return heights
}

/**
 * Continuous shortest-column virtualized masonry: positions items absolutely from top to bottom with zero horizontal
 * block seams, rendering only items intersecting the visible scroll window plus overscan.
 */
export function VirtualMasonry<Item, Key extends string | number>({
  items,
  size,
  width: providedWidth,
  scrollElement,
  overscan = DEFAULT_OVERSCAN,
  keyOf,
  estimateHeight,
  render,
  onLayout,
  className,
}: VirtualMasonryProps<Item, Key>) {
  const pageScroll = usePageScrollElement()
  const resolvedScroll = scrollElement === undefined ? pageScroll : scrollElement

  const [boxEl, setBoxEl] = useState<HTMLDivElement | null>(null)
  const [measuredWidth, setMeasuredWidth] = useState(0)
  const usesOwnObserver = providedWidth === undefined || providedWidth <= 0

  // This and the two measures below also run before the first paint: an observer alone answers after it, so the tiles
  // showed in one column, then at their estimated heights, before settling (TSUN-210).
  useLayoutEffect(() => {
    if (!usesOwnObserver || !boxEl) return
    const update = () => {
      const next = Math.max(0, Math.round(boxEl.getBoundingClientRect().width))
      setMeasuredWidth((current) => (current === next ? current : next))
    }
    update()
    const observer = new ResizeObserver(update)
    observer.observe(boxEl)
    return () => observer.disconnect()
  }, [usesOwnObserver, boxEl])

  const width = !usesOwnObserver ? providedWidth : measuredWidth
  const [viewWindow, setViewWindow] = useState(INITIAL_WINDOW)

  useLayoutEffect(() => {
    if (!boxEl || !resolvedScroll) return
    const updateWindow = () => {
      const scrollerRect = resolvedScroll.getBoundingClientRect()
      if (scrollerRect.height === 0) return
      const boxRect = boxEl.getBoundingClientRect()
      const nextTop = Math.max(0, scrollerRect.top - boxRect.top)
      const nextBottom = Math.max(nextTop, scrollerRect.bottom - boxRect.top)
      setViewWindow((current) =>
        Math.abs(current.top - nextTop) < 1 && Math.abs(current.bottom - nextBottom) < 1
          ? current
          : { top: nextTop, bottom: nextBottom },
      )
    }
    updateWindow()
    resolvedScroll.addEventListener("scroll", updateWindow, { passive: true })
    const observer = new ResizeObserver(updateWindow)
    observer.observe(resolvedScroll)
    observer.observe(boxEl)
    if (resolvedScroll !== boxEl && resolvedScroll.firstElementChild) {
      observer.observe(resolvedScroll.firstElementChild)
    }
    return () => {
      resolvedScroll.removeEventListener("scroll", updateWindow)
      observer.disconnect()
    }
  }, [boxEl, resolvedScroll])

  const keys = useMemo(() => items.map(keyOf), [items, keyOf])

  const provisional = useMemo(
    () =>
      layoutMasonry({
        items,
        width,
        size,
        keyOf,
        measuredHeights: EMPTY_HEIGHTS,
        estimateHeight,
      }),
    [items, width, size, keyOf, estimateHeight],
  )
  const widthKey = Math.round(provisional.tileWidth)
  const widthKeyRef = useRef(widthKey)
  const activeKeysRef = useRef<ReadonlySet<string>>(new Set())

  useLayoutEffect(() => {
    widthKeyRef.current = widthKey
    activeKeysRef.current = new Set(keys.map(String))
  }, [widthKey, keys])

  const [measured, setMeasured] = useState<{ widthKey: number; heights: ReadonlyMap<string, number> }>({
    widthKey: 0,
    heights: EMPTY_HEIGHTS,
  })
  const rawHeights = measured.widthKey === widthKey ? measured.heights : EMPTY_HEIGHTS
  const activeHeights = useMemo(() => pruneMasonryHeights(rawHeights, keys), [rawHeights, keys])

  const [tileObserver] = useState(
    () =>
      new ResizeObserver((entries) => {
        setMeasured((current) => {
          const currentWidth = widthKeyRef.current
          const active = activeKeysRef.current
          const base = current.widthKey === currentWidth ? current.heights : EMPTY_HEIGHTS
          let nextMap: Map<string, number> | null = null
          for (const entry of entries) {
            const element = entry.target as HTMLElement
            const key = element.dataset.masonryKey ?? ""
            if (!key || !active.has(key)) continue
            const rawHeight = entry.borderBoxSize[0]?.blockSize ?? element.offsetHeight
            const height = Math.max(1, Math.round(rawHeight))
            const prev = (nextMap ?? base).get(key)
            if (prev !== undefined && Math.abs(prev - height) < 1) continue
            nextMap ??= new Map(base)
            nextMap.set(key, height)
          }
          if (!nextMap) return current
          return { widthKey: currentWidth, heights: nextMap }
        })
      }),
  )
  useEffect(() => () => tileObserver.disconnect(), [tileObserver])

  const measureTile = useCallback(
    (element: HTMLElement | null) => {
      if (!element) return
      tileObserver.observe(element)
      return () => tileObserver.unobserve(element)
    },
    [tileObserver],
  )

  const layout = useMemo(
    () =>
      activeHeights.size === 0
        ? provisional
        : layoutMasonry({
            items,
            width,
            size,
            keyOf,
            measuredHeights: activeHeights,
            estimateHeight,
          }),
    [provisional, activeHeights, items, width, size, keyOf, estimateHeight],
  )

  useLayoutEffect(() => {
    onLayout?.(layout)
  }, [layout, onLayout])

  const labels = tileLabelsFor(layout.tileWidth)
  const visible = useMemo(
    () => visibleMasonryPlacements(layout.placements, viewWindow.top - overscan, viewWindow.bottom + overscan),
    [layout.placements, viewWindow.top, viewWindow.bottom, overscan],
  )

  const listRef = useRef<HTMLUListElement>(null)
  // Tiles drawn for the first time at this width: the observer above follows their later changes.
  useLayoutEffect(() => {
    const list = listRef.current
    if (width <= 0 || !list) return
    const added = heightsOfNewTiles(list, activeHeights)
    if (added.length === 0) return
    setMeasured((current) => ({
      widthKey,
      heights: new Map([...(current.widthKey === widthKey ? current.heights : EMPTY_HEIGHTS), ...added]),
    }))
  }, [visible, width, widthKey, activeHeights])

  return (
    <div ref={setBoxEl} className={className}>
      <ul ref={listRef} className="relative" style={{ height: layout.totalHeight }}>
        {visible.map((placement) => (
          <li
            key={placement.key}
            data-masonry-key={String(placement.key)}
            ref={measureTile}
            className="min-w-0"
            style={{ position: "absolute", left: placement.left, top: placement.top, width: placement.width }}
          >
            {render(items[placement.index], labels)}
          </li>
        ))}
      </ul>
    </div>
  )
}
