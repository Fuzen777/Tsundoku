import { useEffect, useState } from "react"
import type { AutoCapOverride } from "./bindings/AutoCapOverride"
import type { ManualCheckSchedule } from "./bindings/ManualCheckSchedule"
import type { SourceScheduleOverride } from "./bindings/SourceScheduleOverride"
import type { WatchedSchedule } from "./bindings/WatchedSchedule"
import type { WatchedSource } from "./bindings/WatchedSource"
import type { WatchedSourceScheduleInfo } from "./bindings/WatchedSourceScheduleInfo"
import { formatClockTime } from "./format"
import { strings } from "./strings"
import { isSourceEffectivelyDisabled } from "./watchedSources"

export const DEFAULT_AUTO_MIN_HOURS = 1
export const DEFAULT_AUTO_MAX_HOURS = 168
export const MAX_SCHEDULE_HOURS = 720

export const AUTO_MIN_HOURS = [1, 3, 6, 12, 24] as const
export const AUTO_CAP_HOURS = [24, 48, 72, 168, 336, 720] as const
export const MANUAL_INTERVAL_HOURS = [1, 3, 6, 12, 24, 48, 72, 168, 336, 720] as const
export const DEFAULT_DAILY_TIME = { hour: 9, minute: 0 } as const

const DAY_MS = 24 * 60 * 60 * 1000
const TICK_INTERVAL_MS = 30_000

/** Compact duration label (`"1h"`, `"6h"`, `"24h"`, `"2d"`, `"7d"`, `"14d"`, `"30d"`). */
export function formatShortHours(hours: number): string {
  if (hours > 24 && hours % 24 === 0) return `${hours / 24}d`
  return `${hours}h`
}

/** Compact duration label from seconds (used for post gaps and effective intervals in tooltips). */
export function formatShortSeconds(seconds: number): string {
  const safe = Math.max(60, Math.round(seconds))
  if (safe >= 2 * 86_400) return `${Math.round(safe / 86_400)}d`
  if (safe >= 86_400) {
    const hours = Math.round(safe / 3600)
    return hours === 24 ? "24h" : `${Math.round(safe / 86_400)}d`
  }
  return `${Math.max(1, Math.round(safe / 3600))}h`
}

/** Serializes a `ManualCheckSchedule` for `<SelectInput>`. */
export function manualOptionValue(schedule: ManualCheckSchedule): string {
  return schedule.kind === "every" ? `every:${schedule.hours}` : "daily"
}

/** Parses `<SelectInput>` value back into `ManualCheckSchedule`, preserving an existing daily time. */
export function manualFromOptionValue(value: string, current?: ManualCheckSchedule): ManualCheckSchedule {
  if (value === "daily") {
    return current?.kind === "daily" ? current : { kind: "daily", ...DEFAULT_DAILY_TIME }
  }
  const match = /^every:(\d+)$/.exec(value)
  if (match) {
    const hours = Math.min(MAX_SCHEDULE_HOURS, Math.max(1, Number(match[1])))
    return { kind: "every", hours }
  }
  return { kind: "every", hours: 24 }
}

/** Serializes `AutoCapOverride` for `<SelectInput>`. */
export function capOverrideOptionValue(cap: AutoCapOverride): string {
  switch (cap.kind) {
    case "global":
      return "global"
    case "noCap":
      return "noCap"
    case "hours":
      return `hours:${cap.hours}`
  }
}

/** Parses `<SelectInput>` value back into `AutoCapOverride`. */
export function capOverrideFromOptionValue(value: string): AutoCapOverride {
  if (value === "noCap") return { kind: "noCap" }
  const match = /^hours:(\d+)$/.exec(value)
  if (match) {
    const hours = Math.min(MAX_SCHEDULE_HOURS, Math.max(1, Number(match[1])))
    return { kind: "hours", hours }
  }
  return { kind: "global" }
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

/** Concise human-readable summary of the global check schedule (used in `Follow Global` hints). */
export function formatGlobalScheduleSummary(schedule: WatchedSchedule, locale?: string): string {
  const text = strings.settings.watchedSchedule
  switch (schedule.kind) {
    case "off":
      return text.off
    case "auto":
      return text.autoRangeSummary(
        formatShortHours(schedule.minHours),
        schedule.maxHours === null ? null : formatShortHours(schedule.maxHours),
      )
    case "manual":
      if (schedule.schedule.kind === "every") return text.every(schedule.schedule.hours)
      return text.dailyAtSummary(formatTimeLabel(schedule.schedule.hour, schedule.schedule.minute, locale))
  }
}

function formatTimeLabel(hour: number, minute: number, locale?: string): string {
  const date = new Date(2026, 0, 1, hour, minute, 0, 0)
  return new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit" }).format(date)
}

/** Switches global check schedule mode while keeping existing Auto/Manual settings when already in that mode. */
export function switchWatchedScheduleMode(
  current: WatchedSchedule,
  nextMode: WatchedSchedule["kind"],
): WatchedSchedule {
  if (nextMode === "off") return { kind: "off" }
  if (nextMode === "auto") {
    return current.kind === "auto"
      ? current
      : { kind: "auto", minHours: DEFAULT_AUTO_MIN_HOURS, maxHours: DEFAULT_AUTO_MAX_HOURS }
  }
  return current.kind === "manual"
    ? current
    : { kind: "manual", schedule: { kind: "every", hours: 6 } }
}

/** True when automatic checks are enabled globally OR on any non-disabled source via an override. */
export function hasActiveWatchedSchedule(
  globalSchedule: WatchedSchedule | undefined,
  sources: readonly Pick<WatchedSource, "disabled" | "siteName" | "scheduleOverride" | "scheduleInfo">[],
  disabledSites: readonly string[] = [],
): boolean {
  if (globalSchedule && globalSchedule.kind !== "off") return true
  return sources.some(
    (source) =>
      !isSourceEffectivelyDisabled(source, disabledSites) &&
      (source.scheduleInfo?.effectiveMode !== "off" ||
        (source.scheduleOverride !== null && source.scheduleOverride.kind !== "off")),
  )
}

/** Computes a local fallback `WatchedSourceScheduleInfo` for stand-ins and unit tests. */
export function computeStandInScheduleInfo(
  globalSchedule: WatchedSchedule,
  overrideOpt: SourceScheduleOverride | null,
  lastCheckedAt: number | null,
  disabled: boolean,
  medianPostGapSecs: number | null = null,
  nowSec = Math.floor(Date.now() / 1000),
): WatchedSourceScheduleInfo {
  const overridden = overrideOpt !== null
  let effective: WatchedSchedule = globalSchedule
  if (overrideOpt) {
    if (overrideOpt.kind === "off") effective = { kind: "off" }
    else if (overrideOpt.kind === "manual") effective = { kind: "manual", schedule: overrideOpt.schedule }
    else {
      const minHours = globalSchedule.kind === "auto" ? globalSchedule.minHours : DEFAULT_AUTO_MIN_HOURS
      const maxHours =
        overrideOpt.cap.kind === "global"
          ? globalSchedule.kind === "auto"
            ? globalSchedule.maxHours
            : DEFAULT_AUTO_MAX_HOURS
          : overrideOpt.cap.kind === "hours"
            ? overrideOpt.cap.hours
            : null
      effective = { kind: "auto", minHours, maxHours }
    }
  }

  if (effective.kind === "off") {
    return {
      effectiveMode: "off",
      overridden,
      effectiveIntervalSecs: null,
      nextCheckAt: null,
      medianPostGapSecs: null,
      dailyHour: null,
      dailyMinute: null,
    }
  }

  if (effective.kind === "auto") {
    const rawHours = medianPostGapSecs !== null ? medianPostGapSecs / 3 / 3600 : 24
    const steps = [1, 3, 6, 12, 24, 48, 72, 168, 336, 720]
    let snapped = steps[0]
    let bestDiff = Math.abs(snapped - rawHours)
    for (const step of steps.slice(1)) {
      const diff = Math.abs(step - rawHours)
      if (diff < bestDiff) {
        snapped = step
        bestDiff = diff
      }
    }
    const clamped =
      effective.maxHours === null
        ? Math.max(effective.minHours, snapped)
        : Math.min(Math.max(effective.minHours, effective.maxHours), Math.max(effective.minHours, snapped))
    const intervalSecs = clamped * 3600
    const nextCheckAt = disabled
      ? null
      : lastCheckedAt === null
        ? nowSec
        : Math.max(nowSec, lastCheckedAt + intervalSecs)
    return {
      effectiveMode: "auto",
      overridden,
      effectiveIntervalSecs: intervalSecs,
      nextCheckAt,
      medianPostGapSecs,
      dailyHour: null,
      dailyMinute: null,
    }
  }

  if (effective.schedule.kind === "every") {
    const intervalSecs = effective.schedule.hours * 3600
    const nextCheckAt = disabled
      ? null
      : lastCheckedAt === null
        ? nowSec
        : Math.max(nowSec, lastCheckedAt + intervalSecs)
    return {
      effectiveMode: "manual",
      overridden,
      effectiveIntervalSecs: intervalSecs,
      nextCheckAt,
      medianPostGapSecs: null,
      dailyHour: null,
      dailyMinute: null,
    }
  }

  const nowDate = new Date(nowSec * 1000)
  const slot = new Date(
    nowDate.getFullYear(),
    nowDate.getMonth(),
    nowDate.getDate(),
    effective.schedule.hour,
    effective.schedule.minute,
    0,
    0,
  )
  const slotSec = Math.floor(slot.getTime() / 1000)
  const lastSlotSec = slotSec <= nowSec ? slotSec : slotSec - 86_400
  const overdue = lastCheckedAt === null || lastCheckedAt < lastSlotSec
  return {
    effectiveMode: "manual",
    overridden,
    effectiveIntervalSecs: 86_400,
    nextCheckAt: disabled ? null : overdue ? nowSec : lastSlotSec + 86_400,
    medianPostGapSecs: null,
    dailyHour: effective.schedule.hour,
    dailyMinute: effective.schedule.minute,
  }
}

/** Earliest due timestamp (ms since 1970) across eligible sources using each source's core-computed `scheduleInfo`. */
export function nextScheduledCheckMs(
  sources: readonly Pick<WatchedSource, "scheduleInfo">[],
): number | null {
  let earliest: number | null = null
  for (const source of sources) {
    const nextSec = source.scheduleInfo?.nextCheckAt
    if (nextSec === null || nextSec === undefined) continue
    const nextMs = nextSec * 1000
    if (earliest === null || nextMs < earliest) earliest = nextMs
  }
  return earliest
}

export interface WatchedScheduleStatus {
  text: string
  paused: boolean
  tooltip?: string
}

/** Compact relative countdown (e.g. `"2d 4h"`, `"2h 15m"`, `"45m"`, `"24h"`). */
export function formatRelativeCountdown(deltaMs: number): string {
  const totalMinutes = Math.max(1, Math.round(deltaMs / 60_000))
  const text = strings.watched.schedule
  if (totalMinutes > 24 * 60) {
    const totalHours = Math.round(totalMinutes / 60)
    const days = Math.floor(totalHours / 24)
    const hours = totalHours % 24
    return hours > 0 ? text.countdownDaysHours(days, hours) : text.countdownDays(days)
  }
  const hours = Math.floor(totalMinutes / 60)
  const minutes = totalMinutes % 60
  if (hours > 0 && minutes > 0) return text.countdownHoursMinutes(hours, minutes)
  if (hours > 0) return text.countdownHours(hours)
  return text.countdownMinutes(minutes)
}

/** Subtle status label shown in Settings → Feeds and the Feeds header while global OR any per-source timer is active. */
export function describeWatchedSchedule(
  globalSchedule: WatchedSchedule,
  sources: readonly Pick<WatchedSource, "scheduleInfo" | "disabled" | "dormant" | "siteName" | "scheduleOverride">[],
  paused: boolean,
  nowMs = Date.now(),
  locale?: string,
  disabledSites: readonly string[] = [],
): WatchedScheduleStatus | null {
  const active = hasActiveWatchedSchedule(globalSchedule, sources, disabledSites)
  if (!active) return null
  const text = strings.watched.schedule
  if (paused) return { text: text.paused, paused: true, tooltip: text.pausedHint }
  const eligible = sources.filter(
    (source) => !source.dormant && !isSourceEffectivelyDisabled(source, disabledSites),
  )
  if (eligible.length === 0) return { text: text.noSources, paused: false }
  const nextMs = nextScheduledCheckMs(eligible)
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

export interface SourceTimerHint {
  text: string
  tooltip: string
  muted?: boolean
}

/**
 * Compact subtle timer hint shown on **Feeds → Sources** cards whenever `Auto` OR a custom per-source override
 * (`Manual`, or `Off` overriding an active global schedule) is in effect.
 */
export function describeSourceTimer(
  source: Pick<WatchedSource, "scheduleInfo" | "scheduleOverride" | "disabled" | "siteName">,
  globalSchedule: WatchedSchedule,
  paused: boolean,
  nowMs = Date.now(),
  locale?: string,
): SourceTimerHint | null {
  const info = source.scheduleInfo
  if (!info) return null
  const text = strings.watched.schedule

  if (info.effectiveMode === "off") {
    if (info.overridden && globalSchedule.kind !== "off") {
      return { text: text.manualOnly, tooltip: text.manualOnlyTooltip, muted: true }
    }
    return null
  }

  // Non-overridden fixed manual schedule stays quiet on individual cards (global header already shows it).
  if (info.effectiveMode === "manual" && !info.overridden) return null

  const nextMs = info.nextCheckAt === null ? null : info.nextCheckAt * 1000
  const deltaMs = nextMs === null ? null : nextMs - nowMs
  const nextShort = paused
    ? text.pausedShort
    : deltaMs === null
      ? text.dueSoon
      : deltaMs <= 60_000
        ? text.dueSoon
        : text.nextIn(formatRelativeCountdown(deltaMs))
  const nextClock = nextMs === null ? "—" : formatClockTime(nextMs, locale, undefined, nowMs)

  if (info.effectiveMode === "auto") {
    const intervalText = formatShortSeconds(info.effectiveIntervalSecs ?? 24 * 3600)
    const tooltip =
      info.medianPostGapSecs !== null
        ? text.autoTooltip(formatShortSeconds(info.medianPostGapSecs), intervalText, nextClock)
        : text.autoLearningTooltip(intervalText, nextClock)
    return {
      text: text.autoShort(nextShort),
      tooltip,
      muted: paused,
    }
  }

  const cadence =
    info.dailyHour !== null && info.dailyMinute !== null
      ? strings.settings.watchedSchedule.dailyAtSummary(formatTimeLabel(info.dailyHour, info.dailyMinute, locale))
      : `Every ${formatShortSeconds(info.effectiveIntervalSecs ?? 24 * 3600)}`
  return {
    text: text.manualShort(cadence, nextShort),
    tooltip: text.manualTooltip(cadence.toLowerCase(), nextClock),
    muted: paused,
  }
}

/** Subscribes to live 30-second refreshes so schedule countdowns stay accurate. */
export function useScheduleNow(active: boolean): number {
  const [nowMs, setNowMs] = useState(() => Date.now())
  useEffect(() => {
    if (!active) return
    const timer = setInterval(() => setNowMs(Date.now()), TICK_INTERVAL_MS)
    return () => clearInterval(timer)
  }, [active])
  return nowMs
}

/** Subscribes to live 30-second refreshes so the subtle "Next check…" hint stays accurate. */
export function useWatchedScheduleStatus(
  schedule: WatchedSchedule | undefined,
  sources: readonly Pick<WatchedSource, "scheduleInfo" | "disabled" | "dormant" | "siteName" | "scheduleOverride">[],
  paused: boolean,
  disabledSites: readonly string[] = [],
): WatchedScheduleStatus | null {
  const resolved = schedule ?? { kind: "off" }
  const active = hasActiveWatchedSchedule(resolved, sources, disabledSites) && !paused
  const nowMs = useScheduleNow(active)
  return describeWatchedSchedule(resolved, sources, paused, nowMs, undefined, disabledSites)
}
