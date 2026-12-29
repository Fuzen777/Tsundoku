import { useEffect, useState, useSyncExternalStore } from "react"
import type { WatchedSource } from "./bindings/WatchedSource"
import { strings } from "./strings"
import { sourceName } from "./watchedSources"

const MAX_TOOLTIP_SOURCES = 8
const text = strings.watched.checkingWave

export interface CheckWaveSummary {
  total: number
  remaining: number
  current: number
  label: string
  tabTooltip: string
  tooltip: string
}

let waveIds: ReadonlySet<number> = new Set()
const listeners = new Set<() => void>()

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

function getWaveIds(): ReadonlySet<number> {
  return waveIds
}

function setsEqual(first: ReadonlySet<number>, second: ReadonlySet<number>): boolean {
  if (first === second) return true
  if (first.size !== second.size) return false
  for (const id of first) {
    if (!second.has(id)) return false
  }
  return true
}

/**
 * Advances the active contiguous check wave: collects every source observed with `checking: true` while at least one
 * source is checking, growing smoothly if extra sources are queued mid-wave and clearing once all checks finish.
 */
export function advanceCheckWave(
  seenIds: ReadonlySet<number>,
  sources: readonly Pick<WatchedSource, "id" | "checking">[],
): ReadonlySet<number> {
  const checkingIds: number[] = []
  for (const source of sources) {
    if (source.checking) checkingIds.push(source.id)
  }
  if (checkingIds.length === 0) {
    return seenIds.size === 0 ? seenIds : new Set()
  }
  if (checkingIds.every((id) => seenIds.has(id))) {
    return seenIds
  }
  const next = new Set(seenIds)
  for (const id of checkingIds) next.add(id)
  return next
}

/**
 * Summarizes the active Feeds check wave for both the top-bar tab tooltip and the Feeds view header indicator.
 */
export function describeCheckWave(
  seenIds: ReadonlySet<number>,
  sources: readonly Pick<WatchedSource, "id" | "checking" | "name" | "customName">[],
): CheckWaveSummary | null {
  const remainingSources = sources.filter((source) => source.checking)
  if (remainingSources.length === 0) return null

  const effectiveIds = advanceCheckWave(seenIds, sources)
  const total = effectiveIds.size
  const remaining = remainingSources.length
  const completed = total - remaining
  const current = Math.min(total, completed + 1)

  const label =
    total === 1 ? text.single(sourceName(remainingSources[0])) : text.many(current, total)
  const tabTooltip = text.tabTooltip(strings.nav.watched, label)

  let tooltip: string
  if (remainingSources.length === 1) {
    tooltip = text.single(sourceName(remainingSources[0]))
  } else {
    const names = remainingSources.map((source) => sourceName(source))
    const shown = names.slice(0, MAX_TOOLTIP_SOURCES)
    const overflow = names.length - shown.length
    tooltip = [text.tooltipHeader(names.length), ...shown, ...(overflow > 0 ? [text.andMore(overflow)] : [])].join(
      "\n",
    )
  }

  return {
    total,
    remaining,
    current,
    label,
    tabTooltip,
    tooltip,
  }
}

/** Updates app-wide check-wave tracking from a live `watched-changed` snapshot. */
export function syncCheckWave(sources: readonly Pick<WatchedSource, "id" | "checking">[]): void {
  const next = advanceCheckWave(waveIds, sources)
  if (setsEqual(waveIds, next)) return
  waveIds = next
  for (const listener of listeners) listener()
}

/** Clears shared check-wave state (used by unit tests). */
export function resetCheckWaveForTest(): void {
  waveIds = new Set()
  for (const listener of listeners) listener()
}

/** Reads the shared active check wave across top-level view switches and returns live spinner labels. */
export function useWatchedCheckWave(
  sources: readonly Pick<WatchedSource, "id" | "checking" | "name" | "customName">[],
): CheckWaveSummary | null {
  const trackedIds = useSyncExternalStore(subscribe, getWaveIds)
  useEffect(() => {
    syncCheckWave(sources)
  }, [sources])
  return describeCheckWave(trackedIds, sources)
}

/** Whether a check ended while Feeds wasn't open, until it's opened or the next check starts. */
export function useCheckFinished(checking: boolean, viewingFeeds: boolean): boolean {
  const [wasChecking, setWasChecking] = useState(checking)
  const [finished, setFinished] = useState(false)
  if (checking !== wasChecking) {
    setWasChecking(checking)
    setFinished(!checking && !viewingFeeds)
  } else if (finished && viewingFeeds) {
    setFinished(false)
  }
  return finished
}
