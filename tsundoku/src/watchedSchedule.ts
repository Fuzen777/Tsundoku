import { useEffect, useState } from "react"
import type { WatchedSchedule } from "./bindings/WatchedSchedule"
import type { WatchedSource } from "./bindings/WatchedSource"
import { formatClockTime } from "./format"
import { strings } from "./strings"

export const SCHEDULE_INTERVAL_HOURS = [1, 3, 6, 12, 24] as const
export const DEFAULT_DAILY_TIME = { hour: 9, minute: 0 } as const

const DAY_MS = 24 * 60 * 60 * 1000
const TICK_INTERVAL_MS = 30_000

/** Serializes `schedule` for `<SelectInput>`. */
export function scheduleOptionValue(schedule: WatchedSchedule): string {
  switch (schedule.kind) {
    case "off":
      return "off"
    case "every":
      return `every:${schedule.hours}`
    case "daily":
      return "daily"
  }
}

/** Parses `<SelectInput>`'s value back into `WatchedSchedule`, preserving any existing daily time. */
export function scheduleFromOptionValue(value: string, current: WatchedSchedule): WatchedSchedule {
  if (value === "off") return { kind: "off" }
  if (value === "daily") {
    return current.kind === "daily" ? current : { kind: "daily", ...DEFAULT_DAILY_TIME }
  }
  const match = /^every:(\d+)$/.exec(value)
  if (match) {
    const hours = Math.min(24, Math.max(1, Number(match[1])))
    return { kind: "every", hours }
  }
  return { kind: "off" }
}

/** Formats local `{ hour, minute }` as `"HH:MM"` for `<input type="time">`. */
export function formatTimeInputValue(hour: number, minute: number): string {
  return `${String(Math.min(23, Math.max(0, Math.trunc(hour)))).padStart(2, "0")}:${String(
    Math.min(59, Math.max(0, Math.trunc(minute))),
  ).padStart(2, "0")}`
}

/** Parses `"HH:MM"` from `<input type="time">` into `{ hour, minute }`, or `null` if invalid. */
export function parseTimeInputValue(value: string): { hour: number; minute: number } | null {
  const match = /^(\d{2}):(\d{2})$/.exec(value.trim())
  if (!match) return null
  const hour = Number(match[1])
  const minute = Number(match[2])
  if (hour < 0 || hour > 23 || minute < 0 || minute > 59) return null
  return { hour, minute }
}

/**
 * Computes the timestamp (ms since 1970) of the most recent local `hour:minute` slot at or before `nowMs`.
 */
function lastDailySlotMs(nowMs: number, hour: number, minute: number): number {
  const now = new Date(nowMs)
  const target = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
    Math.min(23, Math.max(0, hour)),
    Math.min(59, Math.max(0, minute)),
    0,
    0,
  )
  const targetMs = target.getTime()
  return targetMs <= nowMs ? targetMs : targetMs - DAY_MS
}

/**
 * Earliest timestamp (ms since 1970) at which any source is due under `schedule`, or `null` if off / no sources.
 */
export function nextScheduledCheckMs(
  schedule: WatchedSchedule,
  sources: readonly Pick<WatchedSource, "lastCheckedAt">[],
  nowMs = Date.now(),
): number | null {
  if (schedule.kind === "off" || sources.length === 0) return null
  if (schedule.kind === "every") {
    const intervalMs = Math.min(24, Math.max(1, schedule.hours)) * 3600 * 1000
    let earliest: number | null = null
    for (const source of sources) {
      const dueAt = source.lastCheckedAt === null ? nowMs : Math.max(nowMs, source.lastCheckedAt * 1000 + intervalMs)
      if (earliest === null || dueAt < earliest) earliest = dueAt
    }
    return earliest
  }
  const slotMs = lastDailySlotMs(nowMs, schedule.hour, schedule.minute)
  const anyDue = sources.some((source) => source.lastCheckedAt === null || source.lastCheckedAt * 1000 < slotMs)
  return anyDue ? nowMs : slotMs + DAY_MS
}

export interface WatchedScheduleStatus {
  text: string
  paused: boolean
  tooltip?: string
}

/** Compact relative countdown for `deltaMs > 60_000` (e.g. `"2h 15m"`, `"45m"`, `"24h"`). */
function formatRelativeCountdown(deltaMs: number): string {
  const totalMinutes = Math.max(1, Math.round(deltaMs / 60_000))
  const hours = Math.floor(totalMinutes / 60)
  const minutes = totalMinutes % 60
  const text = strings.watched.schedule
  if (hours > 0 && minutes > 0) return text.countdownHoursMinutes(hours, minutes)
  if (hours > 0) return text.countdownHours(hours)
  return text.countdownMinutes(minutes)
}

/** Subtle status label shown in Settings → Watched and the Watched view header while a schedule is enabled. */
export function describeWatchedSchedule(
  schedule: WatchedSchedule,
  sources: readonly Pick<WatchedSource, "lastCheckedAt" | "checking">[],
  paused: boolean,
  nowMs = Date.now(),
  locale?: string,
): WatchedScheduleStatus | null {
  if (schedule.kind === "off") return null
  const text = strings.watched.schedule
  if (paused) return { text: text.paused, paused: true, tooltip: text.pausedHint }
  if (sources.length === 0) return { text: text.noSources, paused: false }
  const nextMs = nextScheduledCheckMs(schedule, sources, nowMs)
  if (nextMs === null) return null
  const deltaMs = nextMs - nowMs
  if (deltaMs <= 60_000) {
    return { text: text.nextCheckSoon, paused: false }
  }
  const exactClock = text.nextCheck(formatClockTime(nextMs, locale, undefined, nowMs))
  if (deltaMs <= DAY_MS) {
    return {
      text: text.nextCheckIn(formatRelativeCountdown(deltaMs)),
      paused: false,
      tooltip: exactClock,
    }
  }
  return { text: exactClock, paused: false }
}

/** Subscribes to live 30-second refreshes so the subtle "Next check…" hint stays accurate. */
export function useWatchedScheduleStatus(
  schedule: WatchedSchedule | undefined,
  sources: readonly Pick<WatchedSource, "lastCheckedAt" | "checking">[],
  paused: boolean,
): WatchedScheduleStatus | null {
  const [nowMs, setNowMs] = useState(() => Date.now())
  const active = schedule !== undefined && schedule.kind !== "off" && !paused
  useEffect(() => {
    if (!active) return
    const timer = setInterval(() => setNowMs(Date.now()), TICK_INTERVAL_MS)
    return () => clearInterval(timer)
  }, [active])
  if (!schedule || schedule.kind === "off") return null
  return describeWatchedSchedule(schedule, sources, paused, nowMs)
}
