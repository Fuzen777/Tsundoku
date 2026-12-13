import { useCallback, useState } from "react"

/** The views with a grouped list (`components/ArrangedList.tsx`): each remembers the groups folded away in it. */
export type GroupedView = "pending" | "queue" | "watched" | "history" | "torrents"

/** The groups folded away in each view, by heading, kept while the app runs so leaving a view doesn't unfold them. */
const collapsedByView: Record<GroupedView, ReadonlySet<string>> = {
  pending: new Set(),
  queue: new Set(),
  watched: new Set(),
  history: new Set(),
  torrents: new Set(),
}

/** A view's folded groups: the headings' keys (`/<group key>`, a subgroup's after its group's). */
export interface FoldedGroups {
  collapsed: ReadonlySet<string>
  /** Folds or unfolds a heading, by its key. */
  toggle: (key: string) => void
  /** Explicitly folds or unfolds a top-level group, by its `ItemGroup.key`. */
  setFolded: (groupKey: string, folded: boolean) => void
  /** Whether a top-level group is folded, by its `ItemGroup.key`. */
  isFolded: (groupKey: string) => boolean
  /** Unfolds every group. */
  unfoldAll: () => void
}

/** The groups folded away in a view, remembered while the app runs. */
export function useFoldedGroups(view: GroupedView): FoldedGroups {
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(collapsedByView[view])
  const update = useCallback(
    (change: (current: ReadonlySet<string>) => ReadonlySet<string>) =>
      setCollapsed((current) => {
        const next = change(current)
        collapsedByView[view] = next
        return next
      }),
    [view],
  )
  const toggle = useCallback(
    (key: string) =>
      update((current) => {
        const next = new Set(current)
        if (!next.delete(key)) next.add(key)
        return next
      }),
    [update],
  )
  const setFolded = useCallback(
    (groupKey: string, folded: boolean) =>
      update((current) => {
        const key = `/${groupKey}`
        if (current.has(key) === folded) return current
        const next = new Set(current)
        if (folded) next.add(key)
        else next.delete(key)
        return next
      }),
    [update],
  )
  const isFolded = useCallback((groupKey: string) => collapsed.has(`/${groupKey}`), [collapsed])
  const unfoldAll = useCallback(() => update(() => new Set()), [update])
  return {
    collapsed,
    toggle,
    setFolded,
    isFolded,
    unfoldAll,
  }
}
