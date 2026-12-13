import { Pause, Play, type LucideIcon } from "lucide-react"
import type { Paused } from "./bindings/Paused"
import { strings } from "./strings"

/** A part Pause Everything pauses on its own (`tsundoku_core::pause`). */
export type PausePart = keyof Paused

const PARTS: readonly PausePart[] = ["downloads", "torrents", "seeding", "clipboard", "watched"]

/** Nothing paused. */
export const NOTHING_PAUSED: Paused = {
  downloads: false,
  torrents: false,
  seeding: false,
  clipboard: false,
  watched: false,
}

/** The parts the button and its menu offer: the clipboard watcher only while Watch Clipboard is on (or still paused),
 * and scheduled Watched checks only while a schedule is enabled (or still paused). */
export function shownParts(paused: Paused, watching: boolean, scheduledWatched = false): PausePart[] {
  return PARTS.filter(
    (part) =>
      (part !== "clipboard" || watching || paused.clipboard) &&
      (part !== "watched" || scheduledWatched || paused.watched),
  )
}

export function anyPaused(paused: Paused): boolean {
  return PARTS.some((part) => paused[part])
}

/** The button's tooltip: what a click does, what's paused, and that a right-click chooses. */
export function pauseButtonLabel(paused: Paused, watching: boolean, scheduledWatched = false): string {
  const text = strings.pauseButton
  const pausedParts = shownParts(paused, watching, scheduledWatched).filter((part) => paused[part])
  return [
    pausedParts.length > 0 ? text.resumeEverything : text.pauseEverything,
    pausedParts.length > 0 && text.paused(pausedParts.map((part) => text.parts[part])),
    text.rightClickToChoose,
  ]
    .filter(Boolean)
    .join("\n")
}

/** An item of the button's right-click menu: what it says, its icon, and what's paused once it's picked. */
export interface PauseChoice {
  label: string
  icon: LucideIcon
  paused: Paused
}

/** The right-click menu: Pause Everything while a part runs, Resume Everything while one is paused, then each part's
 * Pause or Resume. */
export function pauseChoices(paused: Paused, watching: boolean, scheduledWatched = false): PauseChoice[] {
  const text = strings.pauseButton
  const parts = shownParts(paused, watching, scheduledWatched)
  const everything = { ...NOTHING_PAUSED, ...Object.fromEntries(parts.map((part) => [part, true])) }
  return [
    ...(parts.some((part) => !paused[part])
      ? [{ label: text.pauseEverything, icon: Pause, paused: everything }]
      : []),
    ...(anyPaused(paused) ? [{ label: text.resumeEverything, icon: Play, paused: NOTHING_PAUSED }] : []),
    ...parts.map((part) => ({
      label: paused[part] ? text.resume(text.parts[part]) : text.pause(text.parts[part]),
      icon: paused[part] ? Play : Pause,
      paused: { ...paused, [part]: !paused[part] },
    })),
  ]
}
