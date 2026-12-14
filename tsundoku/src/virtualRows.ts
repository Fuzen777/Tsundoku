import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type Ref,
  type RefObject,
} from "react"

export const PageScrollContext = createContext<HTMLElement | null>(null)

/** Returns the enclosing `Page`'s scrollable element once mounted, or `null` outside `Page`. */
export function usePageScrollElement(): HTMLElement | null {
  return useContext(PageScrollContext)
}

/*
  A long list that draws only the rows on screen and a few around them. The rows not drawn are stood in for by two
  spacers, above and below, so the rows drawn stay in the page's normal flow: each is measured as it's drawn, so rows of
  any height work (one expanded, say), and when a row above the screen changes height, the browser's scroll anchoring
  keeps what's on screen still.
*/

/** Where each row starts, from the list's top, and the height of them all: measured heights where known, else the
 * estimate. */
export interface RowLayout {
  starts: number[]
  total: number
}

/** A row's key: an item's ID, or any text that names it. */
export type RowKey = string | number

/** A row's height until it's drawn and measured: one for every row, or one for each. */
export type RowEstimate = number | ((index: number) => number)

export function layOutRows(
  keys: readonly RowKey[],
  heights: ReadonlyMap<string, number>,
  estimate: RowEstimate,
): RowLayout {
  const starts: number[] = []
  let total = 0
  keys.forEach((key, index) => {
    starts.push(total)
    total += heights.get(String(key)) ?? (typeof estimate === "number" ? estimate : estimate(index))
  })
  return { starts, total }
}

/** Evicts stale row keys from `heights` while preserving the Map reference if every entry is still active. */
export function pruneHeights(heights: ReadonlyMap<string, number>, keys: readonly RowKey[]): ReadonlyMap<string, number> {
  if (heights.size === 0) return heights
  const active = new Set(keys.map(String))
  let allActive = true
  for (const key of heights.keys()) {
    if (!active.has(key)) {
      allActive = false
      break
    }
  }
  if (allActive) return heights
  const kept = new Map<string, number>()
  for (const [key, height] of heights) {
    if (active.has(key)) kept.set(key, height)
  }
  return kept
}

/** The rows to draw: from `first` to `last`, both drawn (none when `last` is below `first`), and the space the rows
 * above and below them take. */
export interface RowRange {
  first: number
  last: number
  before: number
  after: number
}

const EMPTY_LAYOUT: RowLayout = { starts: [], total: 0 }
const EMPTY_RANGE: RowRange = { first: 0, last: -1, before: 0, after: 0 }

/** The rows that are, even partly, between `from` and `to`, in pixels from the list's top. */
export function rowsBetween({ starts, total }: RowLayout, from: number, to: number): RowRange {
  if (starts.length === 0) return EMPTY_RANGE
  const first = Math.max(0, startingAfter(starts, from) - 1)
  const last = Math.max(first, Math.min(starts.length - 1, startingAfter(starts, to) - 1))
  const end = last + 1 < starts.length ? starts[last + 1] : total
  return { first, last, before: starts[first], after: total - end }
}

/** The first row starting below `position`, or the number of rows if none does. */
function startingAfter(starts: readonly number[], position: number): number {
  let low = 0
  let high = starts.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (starts[middle] <= position) low = middle + 1
    else high = middle
  }
  return low
}

interface VirtualRowsOptions {
  /** Each row's key, in order: what its measured height is kept by. Keep the same array while the rows don't change. */
  keys: readonly RowKey[]
  /** The element that scrolls, as a ref object (used when `scrollElement` isn't passed). */
  scroller?: RefObject<HTMLElement | null>
  /** State-backed scrolling element for scrollers that mount or swap conditionally. */
  scrollElement?: HTMLElement | null
  /** Where the list starts in the scrolled content, in pixels. */
  offset: number
  /** A row's height until it's drawn and measured, with the space after it. A function of the row's place must stay
   * the same function while its answers don't change. */
  estimate: RowEstimate
  /** How far past each edge of the screen rows are drawn, in pixels. */
  overscan: number
  /** Disables observers and returns an empty range when false. Defaults to true. */
  enabled?: boolean
}

export interface VirtualRows extends RowRange {
  /** Where each row starts, from the list's top, measured or estimated: where a row not drawn would be. */
  layout: RowLayout
  /** Current `scrollTop` of `scroller` inside `useVirtualRows`. */
  scrollTop: number
  /** Current `clientHeight` of `scroller` inside `useVirtualRows`. */
  viewportHeight: number
  /** The ref of each row drawn, which also needs its key in `data-row-key`: it measures the row whenever its size
   * changes. The space between rows belongs inside it, as padding, so it's measured too. */
  measure: (element: HTMLElement | null) => (() => void) | undefined
}

export function useVirtualRows({
  keys,
  scroller,
  scrollElement,
  offset,
  estimate,
  overscan,
  enabled = true,
}: VirtualRowsOptions): VirtualRows {
  const [heights, setHeights] = useState<ReadonlyMap<string, number>>(new Map())
  const activeKeysRef = useRef<ReadonlySet<string>>(new Set())
  useLayoutEffect(() => {
    activeKeysRef.current = new Set(keys.map(String))
  }, [keys])

  const prunedHeights = useMemo(() => (enabled ? pruneHeights(heights, keys) : heights), [enabled, heights, keys])
  if (prunedHeights !== heights) setHeights(prunedHeights)

  const [rowObserver] = useState(
    () =>
      new ResizeObserver((entries) => {
        setHeights((current) => {
          const active = activeKeysRef.current
          let changed: Map<string, number> | null = null
          for (const entry of entries) {
            const element = entry.target as HTMLElement
            const key = element.dataset.rowKey ?? ""
            if (!key || !active.has(key)) continue
            const height = entry.borderBoxSize[0]?.blockSize ?? element.offsetHeight
            if (current.get(key) !== height) {
              changed ??= new Map(current)
              changed.set(key, height)
            }
          }
          return changed ?? current
        })
      }),
  )
  useEffect(() => () => rowObserver.disconnect(), [rowObserver])

  // How far the scroller is scrolled, and how tall it is: read when it scrolls, and when it's resized, which also
  // happens once as soon as it's observed.
  const [view, setView] = useState({ top: 0, height: 0 })
  useEffect(() => {
    if (!enabled) return
    const element = scrollElement ?? scroller?.current ?? null
    if (!element) return
    const update = () => {
      const top = element.scrollTop
      const height = element.clientHeight
      setView((current) => (current.top === top && current.height === height ? current : { top, height }))
    }
    element.addEventListener("scroll", update, { passive: true })
    const resizeObserver = new ResizeObserver(update)
    resizeObserver.observe(element)
    return () => {
      element.removeEventListener("scroll", update)
      resizeObserver.disconnect()
    }
  }, [scroller, scrollElement, enabled])

  const layout = useMemo(
    () => (enabled ? layOutRows(keys, prunedHeights, estimate) : EMPTY_LAYOUT),
    [enabled, keys, prunedHeights, estimate],
  )
  const range = enabled
    ? rowsBetween(layout, view.top - offset - overscan, view.top - offset + view.height + overscan)
    : EMPTY_RANGE

  const measure = useCallback(
    (element: HTMLElement | null) => {
      if (!enabled || !element) return
      rowObserver.observe(element)
      return () => rowObserver.unobserve(element)
    },
    [enabled, rowObserver],
  )
  return { ...range, layout, scrollTop: view.top, viewportHeight: view.height, measure }
}

/**
 * Tracks a conditionally mounted virtual list's top offset inside `scroller` and its width, re-measuring whenever the
 * header above it, the list itself, or `measureKey` changes.
 */
export function useListBox(scroller: RefObject<HTMLElement | null>, enabled = true, measureKey?: string | number) {
  const [headEl, setHeadEl] = useState<HTMLElement | null>(null)
  const [listEl, setListEl] = useState<HTMLElement | null>(null)
  const [listBox, setListBox] = useState({ top: 0, width: 0 })

  useEffect(() => {
    if (!enabled || !listEl) return
    const measure = () => {
      const area = scroller.current
      if (!area) return
      const box = listEl.getBoundingClientRect()
      const top = Math.round(box.top - area.getBoundingClientRect().top + area.scrollTop)
      const width = box.width
      setListBox((current) => (current.top === top && current.width === width ? current : { top, width }))
    }
    const observer = new ResizeObserver(measure)
    if (headEl) observer.observe(headEl)
    observer.observe(listEl)
    return () => observer.disconnect()
  }, [scroller, headEl, listEl, enabled, measureKey])

  const bindHead = useCallback((node: HTMLElement | null) => {
    setHeadEl((current) => (current === node ? current : node))
  }, [])
  const bindList = useCallback((node: HTMLElement | null) => {
    setListEl((current) => (current === node ? current : node))
  }, [])

  return { bindHead, bindList, listBox }
}

/** Assigns a DOM node to a ref object or callback ref, returning its cleanup function if any. */
export function assignRef<T>(ref: Ref<T> | undefined, node: T | null): (() => void) | undefined {
  if (!ref) return undefined
  if (typeof ref === "function") {
    const cleanup = ref(node)
    return typeof cleanup === "function" ? cleanup : undefined
  }
  ref.current = node
  return undefined
}

/** Tracks expanded/open row IDs at the view level so unmounting offscreen rows preserves user-toggled state. */
export function useToggledIds(): [
  ReadonlySet<number>,
  (id: number) => void,
  (id: number, on: boolean) => void,
] {
  const [ids, setIds] = useState<ReadonlySet<number>>(new Set())
  const toggle = useCallback((id: number) => {
    setIds((current) => {
      const next = new Set(current)
      if (!next.delete(id)) next.add(id)
      return next
    })
  }, [])
  const set = useCallback((id: number, on: boolean) => {
    setIds((current) => {
      if (current.has(id) === on) return current
      const next = new Set(current)
      if (on) next.add(id)
      else next.delete(id)
      return next
    })
  }, [])
  return [ids, toggle, set]
}
