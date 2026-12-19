import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useRef, type RefObject } from "react"
import type { ViewId } from "./navigation"
import { scrollWithin } from "./scrollWithin"

/*
  A view's chapters: the parts the sidebar lists under the view while it's open, to jump to, marking the one at the top
  as the view scrolls. Settings' sections, Rules' lists, the Downloads, Pending and History views' groups (Torrents lists
  its filters instead, its groups under the one picked: `useFilterChapters`). A view lists them with `useChapters`, each
  chapter's element marked with `data-chapter` (or placed by `place`, for a list that draws only what's on screen), and
  passes `scrollRef` and `markShown` to its `Page`; the app passes them to the sidebar (`ChaptersContext`). Clicking the
  open view in the sidebar takes it back to its top the same way.
*/

/** A part of a view, as the sidebar lists it. */
export interface Chapter {
  /** Its element's `data-chapter`. */
  id: string
  title: string
  /** Optional internal drag-and-drop target identifier when the sidebar chapter accepts Pending drops. */
  dropId?: string
  /** Its hover text, when the title is cut short or leaves something out (a folder's whole path). */
  hint?: string
  /** How many things it holds, after its title. */
  count?: number
  /** Filter ID to select on middle-click (`null` when already at the default filter; `undefined` for non-filters). */
  resetTo?: string | null
  /** Its own parts, listed under it. */
  subchapters?: readonly Chapter[]
}

/** The open view's chapters, as the sidebar lists them. */
export interface ShownChapters {
  view: ViewId
  chapters: readonly Chapter[]
  /** The chapter at the top of the view (a subchapter when one has reached it), which the sidebar marks. */
  shown: string | null
}

/** A chapter the sidebar asked a view to go to, or its top (`id` null, the open view clicked again): a new object each
 * time, so asking again goes there again. */
export interface ChapterTarget {
  view: ViewId
  id: string | null
}

interface ChaptersLink {
  /** Tells the sidebar the open view's chapters. */
  publish: (chapters: ShownChapters) => void
  /** Takes a view's chapters back as it closes, unless the next view's have already taken their place: the next view
   * lists its own before the closing one's effects are cleaned up. */
  withdraw: (view: ViewId) => void
  /** The chapter the sidebar asked for last, if any since the view opened. */
  target: ChapterTarget | null
}

export const ChaptersContext = createContext<ChaptersLink>({ publish: () => {}, withdraw: () => {}, target: null })

/** How far below the top of the scrolling area a chapter's heading counts as having reached it, in pixels. */
const REACHED_TOP = 48

interface ChaptersOptions {
  view: ViewId
  chapters: readonly Chapter[]
  /** Makes a chapter drawn before going to it, such as unfolding the group that holds it. */
  reveal?: (id: string) => void
  /** For a list that draws only what's on screen: where a chapter starts in the scrolling area's content, in pixels,
   * drawn or not, or null while it isn't known yet (not read yet). Without it, chapters are found by `data-chapter`. */
  place?: (id: string) => number | null
}

/**
 * Lists a view's chapters in the sidebar, under the view, and goes to one when the sidebar asks: its element comes to the
 * top of the scrolling area (`scrollRef`, for `Page`'s), smoothly, or at once in a list that draws only what's on
 * screen (`place`), whose rows passed on the way would change its place as they're drawn. The one at the top is marked
 * as the view scrolls (`markShown`, for `Page`'s `onScroll`), but one gone to stays marked until the user scrolls
 * themselves, since the end of the view can keep it from reaching the top. Asked for the top (the open view clicked
 * again in the sidebar), it scrolls there smoothly. `goTo` goes to one for the view itself, such as a section another
 * view sent the user to.
 */
export function useChapters({ view, chapters, reveal, place }: ChaptersOptions) {
  const { publish, withdraw, target } = useContext(ChaptersContext)
  const scrollRef = useRef<HTMLDivElement>(null)
  // The latest chapters, reveal and place, for the handlers and effects, which shouldn't run again for each render.
  const latest = useRef({ chapters, reveal, place })
  useLayoutEffect(() => {
    latest.current = { chapters, reveal, place }
  })
  const shown = useRef<string | null>(null)
  // The chapter gone to last, marked until the user scrolls.
  const asked = useRef<string | null>(null)
  // A chapter gone to that isn't drawn yet (its group unfolds first): scrolled to once it is.
  const pending = useRef<string | null>(null)

  const tell = useCallback(
    () => publish({ view, chapters: latest.current.chapters, shown: shown.current }),
    [publish, view],
  )
  const atTop = useCallback((): string | null => {
    const area = scrollRef.current
    if (asked.current !== null || !area) return asked.current
    const ids = everyId(latest.current.chapters)
    const placed = latest.current.place
    if (placed) return placedChapterAtTop(area, ids, placed)
    return chapterAtTop(area, ids)
  }, [])
  const markShown = useCallback(() => {
    const now = atTop()
    if (now === shown.current) return
    shown.current = now
    tell()
  }, [atTop, tell])

  const scrollToPending = useCallback(() => {
    const area = scrollRef.current
    if (!area || pending.current === null) return
    const placed = latest.current.place
    if (placed) {
      const top = placed(pending.current)
      if (top === null) return
      pending.current = null
      area.scrollTo({ top })
      return
    }
    const element = chapterElement(area, pending.current)
    if (!element) return
    pending.current = null
    scrollWithin(element, "start", "smooth")
  }, [])
  const goTo = useCallback(
    (id: string) => {
      asked.current = id
      pending.current = id
      latest.current.reveal?.(id)
      scrollToPending()
      markShown()
    },
    [scrollToPending, markShown],
  )
  const goToTop = useCallback(() => {
    asked.current = null
    pending.current = null
    scrollRef.current?.scrollTo({ top: 0, behavior: "smooth" })
  }, [])

  // A chapter unfolded by `reveal` is drawn now.
  useLayoutEffect(scrollToPending)

  // The sidebar's chapters follow the view's, and the one at the top with them.
  const listed = JSON.stringify(chapters)
  useLayoutEffect(() => {
    if (asked.current !== null && !everyId(latest.current.chapters).includes(asked.current)) {
      asked.current = null
    }
    shown.current = atTop()
    tell()
  }, [listed, atTop, tell])
  useEffect(() => () => withdraw(view), [withdraw, view])

  useEffect(() => {
    if (target?.view !== view) return
    if (target.id === null) goToTop()
    else goTo(target.id)
  }, [target, view, goTo, goToTop])

  useForgetOnScrollByHand(scrollRef, asked)

  return { scrollRef, markShown, goTo }
}

/** Scrolling by hand (the wheel, a drag on the scrollbar, the keyboard) forgets the chapter gone to (`asked`), so the
 * one at the top is marked again. */
function useForgetOnScrollByHand(scrollRef: RefObject<HTMLDivElement | null>, asked: RefObject<string | null>) {
  useEffect(() => {
    const area = scrollRef.current
    if (!area) return
    const scrolledByHand = () => {
      asked.current = null
    }
    const inputs = ["wheel", "pointerdown", "keydown", "touchstart"] as const
    for (const input of inputs) area.addEventListener(input, scrolledByHand, { passive: true })
    return () => {
      for (const input of inputs) area.removeEventListener(input, scrolledByHand)
    }
  }, [scrollRef, asked])
}

interface FilterChaptersOptions {
  view: ViewId
  /** The view's filters, as chapters: each with its count. */
  filters: readonly Chapter[]
  /** The filter picked, which the sidebar marks. */
  picked: string
  /** Optional default filter ID that middle-clicking the active filter chapter resets to. */
  defaultFilterId?: string
  /** Picks a filter the sidebar asked for. */
  onPick: (id: string) => void
  /** The view's scrolling area, which goes back to its top when the open view is clicked again. */
  scrollRef: RefObject<HTMLDivElement | null>
  /** While the list is grouped, its groups, listed under the filter picked: each gone to as `useChapters` goes to a
   * chapter (its heading's `data-chapter`), and the one at the top marked as the view scrolls. None can share a
   * filter's ID. */
  groups?: readonly Chapter[]
  /** Makes a group drawn before scrolling to it, such as unfolding a section holding it. */
  reveal?: (id: string) => void
  /** For virtualized grouped lists: pixel top of a group heading inside `scrollRef`, or null if absent. */
  place?: (id: string) => number | null
  /** Height in pixels of sticky bars pinned at the top of `scrollRef` (e.g. Compact's column header). */
  topOffset?: number
}

const NO_GROUPS: readonly Chapter[] = []

/**
 * Lists a view's filters in the sidebar where other views list their chapters, for a view that shows part of its list
 * rather than scrolling to it (Torrents): each with its count, the one picked marked, and a click picking it. While the
 * list is grouped, the filter picked has its groups under it, which the sidebar goes to as it goes to other views'
 * chapters, marking the one at the top as the view scrolls (`markShown`, for `Page`'s `onScroll`). The open view
 * clicked again takes it back to its top, as other views do.
 */
/** Computes the middle-click reset target for a sidebar filter chapter. */
export function filterChapterResetTarget(
  filterId: string,
  pickedId: string,
  defaultFilterId?: string,
): string | null | undefined {
  if (defaultFilterId === undefined || filterId !== pickedId) return undefined
  return filterId !== defaultFilterId ? defaultFilterId : null
}

export function useFilterChapters({
  view,
  filters,
  picked,
  defaultFilterId,
  onPick,
  scrollRef,
  groups = NO_GROUPS,
  reveal,
  place,
  topOffset = 0,
}: FilterChaptersOptions) {
  const { publish, withdraw, target } = useContext(ChaptersContext)
  const latest = useRef({ filters, groups, picked, defaultFilterId, onPick, reveal, place, topOffset })
  useLayoutEffect(() => {
    latest.current = { filters, groups, picked, defaultFilterId, onPick, reveal, place, topOffset }
  })
  // The group at the top of the view, null when the list isn't grouped.
  const shown = useRef<string | null>(null)
  // The group gone to last, marked until the user scrolls.
  const asked = useRef<string | null>(null)
  // A group gone to that isn't drawn yet (its section unfolds first): scrolled to once it is.
  const pending = useRef<string | null>(null)

  const tell = useCallback(() => {
    const current = latest.current
    publish({
      view,
      chapters: current.filters.map((filter) => {
        const resetTo = filterChapterResetTarget(filter.id, current.picked, current.defaultFilterId)
        const base = resetTo !== undefined ? { ...filter, resetTo } : filter
        return filter.id === current.picked && current.groups.length > 0 ? { ...base, subchapters: current.groups } : base
      }),
      shown: shown.current ?? current.picked,
    })
  }, [publish, view])
  const groupAtTop = useCallback((): string | null => {
    const area = scrollRef.current
    if (asked.current !== null || !area) return asked.current
    const ids = latest.current.groups.map((group) => group.id)
    const placed = latest.current.place
    if (placed) return placedChapterAtTop(area, ids, placed)
    return chapterAtTop(area, ids, latest.current.topOffset)
  }, [scrollRef])
  const markShown = useCallback(() => {
    const now = groupAtTop()
    if (now === shown.current) return
    shown.current = now
    tell()
  }, [groupAtTop, tell])

  const scrollToPending = useCallback(() => {
    const area = scrollRef.current
    if (!area || pending.current === null) return
    const placed = latest.current.place
    if (placed) {
      const top = placed(pending.current)
      if (top === null) return
      pending.current = null
      area.scrollTo({ top })
      return
    }
    const element = chapterElement(area, pending.current)
    if (!element) return
    pending.current = null
    scrollWithin(element, "start", "smooth")
  }, [scrollRef])

  useLayoutEffect(scrollToPending)

  // The sidebar's filters and groups follow the view's, and the group at the top with them.
  const listed = JSON.stringify([filters, groups])
  useLayoutEffect(() => {
    if (asked.current !== null && !latest.current.groups.some((group) => group.id === asked.current)) {
      asked.current = null
    }
    shown.current = groupAtTop()
    tell()
  }, [listed, picked, groupAtTop, tell])
  useEffect(() => () => withdraw(view), [withdraw, view])

  useEffect(() => {
    if (target?.view !== view) return
    const area = scrollRef.current
    if (target.id === null) {
      asked.current = null
      pending.current = null
      area?.scrollTo({ top: 0, behavior: "smooth" })
      return
    }
    if (latest.current.filters.some((filter) => filter.id === target.id)) {
      asked.current = null
      pending.current = null
      latest.current.onPick(target.id)
      return
    }
    asked.current = target.id
    pending.current = target.id
    latest.current.reveal?.(target.id)
    scrollToPending()
    markShown()
  }, [target, view, scrollRef, scrollToPending, markShown])

  useForgetOnScrollByHand(scrollRef, asked)

  return { markShown }
}

/** Of `ids`, the last chapter whose placed heading has reached the top of `area`, else the first; null for none. */
function placedChapterAtTop(
  area: HTMLElement,
  ids: readonly string[],
  place: (id: string) => number | null,
): string | null {
  let found = ids[0] ?? null
  for (const id of ids) {
    const top = place(id)
    if (top !== null && top <= area.scrollTop + REACHED_TOP) found = id
  }
  return found
}

/** Every chapter's ID in the order they come, each one's subchapters after it. */
function everyId(chapters: readonly Chapter[]): string[] {
  return chapters.flatMap((chapter) => [chapter.id, ...everyId(chapter.subchapters ?? [])])
}

/** Of these chapters, the last whose heading has reached the top of the scrolling area, else the first; null for
 * none. */
function chapterAtTop(area: HTMLElement, ids: readonly string[], topOffset = 0): string | null {
  const reached = area.getBoundingClientRect().top + topOffset + REACHED_TOP
  let found = ids[0] ?? null
  for (const id of ids) {
    const element = chapterElement(area, id)
    if (element && element.getBoundingClientRect().top <= reached) found = id
  }
  return found
}

function chapterElement(area: HTMLElement, id: string): HTMLElement | null {
  return area.querySelector<HTMLElement>(`[data-chapter="${CSS.escape(id)}"]`)
}

/** The chapter holding the one shown, so the sidebar marks it too, or null when the one shown is a chapter itself. */
export function chapterHolding(chapters: readonly Chapter[], id: string | null): string | null {
  if (id === null) return null
  return chapters.find((chapter) => chapter.subchapters?.some((subchapter) => subchapter.id === id))?.id ?? null
}
