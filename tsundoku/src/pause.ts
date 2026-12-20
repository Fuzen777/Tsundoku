import { Pause, Play, type LucideIcon } from "lucide-react"
import type { Paused } from "./bindings/Paused"
import { strings } from "./strings"

/** A part Pause Everything pauses on its own (`tsundoku_core::pause`). */
export type PausePart = keyof Paused

const TRANSFER_PARTS: readonly PausePart[] = ["downloads", "torrents", "seeding"]
const AUTOMATION_PARTS: readonly PausePart[] = ["clipboard", "watched"]
const PARTS: readonly PausePart[] = [...TRANSFER_PARTS, ...AUTOMATION_PARTS]

/** Nothing paused. */
export const NOTHING_PAUSED: Paused = {
  downloads: false,
  torrents: false,
  seeding: false,
  clipboard: false,
  watched: false,
}

/** The active or paused automation monitors: clipboard watcher only while Watch Clipboard is on (or still paused),
 * and scheduled Feeds checks only while a schedule is enabled (or still paused). */
export function shownAutomationParts(paused: Paused, watching: boolean, scheduledWatched = false): PausePart[] {
  return AUTOMATION_PARTS.filter(
    (part) =>
      (part !== "clipboard" || watching || paused.clipboard) &&
      (part !== "watched" || scheduledWatched || paused.watched),
  )
}

/** The parts the button and its menu offer: always Transfers, plus any active or paused automation monitors. */
export function shownParts(paused: Paused, watching: boolean, scheduledWatched = false): PausePart[] {
  return [...TRANSFER_PARTS, ...shownAutomationParts(paused, watching, scheduledWatched)]
}

export function anyTransfersPaused(paused: Paused): boolean {
  return TRANSFER_PARTS.some((part) => paused[part])
}

export function allTransfersPaused(paused: Paused): boolean {
  return TRANSFER_PARTS.every((part) => paused[part])
}

export function anyPaused(paused: Paused): boolean {
  return PARTS.some((part) => paused[part])
}

/** The button's tooltip: what a left-click does (transfers only), every paused part, and that a right-click chooses. */
export function pauseButtonLabel(paused: Paused, watching: boolean, scheduledWatched = false): string {
  const text = strings.pauseButton
  const pausedParts = shownParts(paused, watching, scheduledWatched).filter((part) => paused[part])
  return [
    anyTransfersPaused(paused) ? text.resumeTransfers : text.pauseTransfers,
    pausedParts.length > 0 && text.paused(pausedParts.map((part) => text.parts[part])),
    text.rightClickToChoose,
  ]
    .filter(Boolean)
    .join("\n")
}

/** An item of the button's right-click menu: what it says, its icon, optional section heading, and what's paused once
 * it's picked. */
export interface PauseChoice {
  label: string
  icon: LucideIcon
  paused: Paused
  group?: string
}

/** The right-click menu: quick actions (deduplicated when no automation monitor is active or paused), then grouped
 * Transfers and Automation sections. */
export function pauseChoices(paused: Paused, watching: boolean, scheduledWatched = false): PauseChoice[] {
  const text = strings.pauseButton
  const automationParts = shownAutomationParts(paused, watching, scheduledWatched)
  const parts = [...TRANSFER_PARTS, ...automationParts]
  const transfersPausedState: Paused = {
    ...paused,
    downloads: true,
    torrents: true,
    seeding: true,
  }
  const transfersResumedState: Paused = {
    ...paused,
    downloads: false,
    torrents: false,
    seeding: false,
  }
  const everything: Paused = { ...NOTHING_PAUSED, ...Object.fromEntries(parts.map((part) => [part, true])) }
  return [
    ...(!allTransfersPaused(paused)
      ? [{ label: text.pauseTransfers, icon: Pause, paused: transfersPausedState }]
      : []),
    ...(anyTransfersPaused(paused)
      ? [{ label: text.resumeTransfers, icon: Play, paused: transfersResumedState }]
      : []),
    ...(automationParts.some((part) => !paused[part])
      ? [{ label: text.pauseEverything, icon: Pause, paused: everything }]
      : []),
    ...(automationParts.some((part) => paused[part])
      ? [{ label: text.resumeEverything, icon: Play, paused: NOTHING_PAUSED }]
      : []),
    ...TRANSFER_PARTS.map((part) => ({
      label: paused[part] ? text.resume(text.parts[part]) : text.pause(text.parts[part]),
      icon: paused[part] ? Play : Pause,
      group: text.groups.transfers,
      paused: { ...paused, [part]: !paused[part] },
    })),
    ...automationParts.map((part) => ({
      label: paused[part] ? text.resume(text.parts[part]) : text.pause(text.parts[part]),
      icon: paused[part] ? Play : Pause,
      group: text.groups.automation,
      paused: { ...paused, [part]: !paused[part] },
    })),
  ]
}
