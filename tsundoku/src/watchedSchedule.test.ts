import { describe, expect, it } from "vitest"
import type { WatchedSchedule } from "./bindings/WatchedSchedule"
import type { WatchedSource } from "./bindings/WatchedSource"
import { formatClockTime } from "./format"
import { shouldSwitchToAllNew } from "./queueEvents"
import {
  capOverrideFromOptionValue,
  capOverrideOptionValue,
  computeStandInScheduleInfo,
  describeSourceTimer,
  describeWatchedSchedule,
  formatGlobalScheduleSummary,
  formatTimeInputValue,
  hasActiveWatchedSchedule,
  manualFromOptionValue,
  manualOptionValue,
  parseTimeInputValue,
} from "./watchedSchedule"

type SampleSource = Pick<WatchedSource, "disabled" | "dormant" | "siteName" | "scheduleOverride" | "scheduleInfo">

function makeSource(
  globalSchedule: WatchedSchedule,
  scheduleOverride: WatchedSource["scheduleOverride"],
  lastCheckedAt: number | null,
  medianPostGapSecs: number | null,
  nowSec: number,
  disabled = false,
): SampleSource {
  return {
    disabled,
    dormant: false,
    siteName: "youtube.com",
    scheduleOverride,
    scheduleInfo: computeStandInScheduleInfo(
      globalSchedule,
      scheduleOverride,
      lastCheckedAt,
      disabled,
      medianPostGapSecs,
      nowSec,
    ),
  }
}

describe("watchedSchedule helpers", () => {
  it("round-trips manual intervals, cap overrides, daily times, and global summaries", () => {
    expect(manualOptionValue({ kind: "every", hours: 72 })).toBe("every:72")
    expect(manualOptionValue({ kind: "daily", hour: 21, minute: 5 })).toBe("daily")
    expect(manualFromOptionValue("every:168")).toEqual({ kind: "every", hours: 168 })
    expect(manualFromOptionValue("daily")).toEqual({ kind: "daily", hour: 9, minute: 0 })

    expect(capOverrideOptionValue({ kind: "global" })).toBe("global")
    expect(capOverrideOptionValue({ kind: "hours", hours: 48 })).toBe("hours:48")
    expect(capOverrideOptionValue({ kind: "noCap" })).toBe("noCap")
    expect(capOverrideFromOptionValue("hours:72")).toEqual({ kind: "hours", hours: 72 })
    expect(capOverrideFromOptionValue("noCap")).toEqual({ kind: "noCap" })

    expect(formatTimeInputValue(7, 5)).toBe("07:05")
    expect(parseTimeInputValue("21:45")).toEqual({ hour: 21, minute: 45 })
    expect(parseTimeInputValue("25:00")).toBeNull()

    expect(formatGlobalScheduleSummary({ kind: "off" })).toBe("Off")
    expect(formatGlobalScheduleSummary({ kind: "auto", minHours: 1, maxHours: 168 })).toBe("Auto · 1h–7d")
    expect(formatGlobalScheduleSummary({ kind: "auto", minHours: 3, maxHours: null })).toBe("Auto · 3h+ (No Cap)")
    expect(formatGlobalScheduleSummary({ kind: "manual", schedule: { kind: "every", hours: 72 } })).toBe("Every 3 Days")
  })

  it("handles mixed global and per-source overrides and subtle card timer hints", () => {
    const now = new Date(2026, 11, 13, 8, 0, 0, 0).getTime()
    const nowSec = Math.floor(now / 1000)

    const off: WatchedSchedule = { kind: "off" }
    const globalAuto: WatchedSchedule = { kind: "auto", minHours: 1, maxHours: 168 }

    // Global Off with no overrides -> inactive
    const quiet = makeSource(off, null, nowSec - 3600, null, nowSec)
    expect(hasActiveWatchedSchedule(off, [quiet])).toBe(false)
    expect(describeWatchedSchedule(off, [quiet], false, now, "en-US")).toBeNull()
    expect(describeSourceTimer(quiet, off, false, now, "en-US")).toBeNull()

    // Global Off with one overridden Auto source -> active!
    const autoOverride = makeSource(off, { kind: "auto", cap: { kind: "global" } }, nowSec - 3600, 14 * 86_400, nowSec)
    expect(hasActiveWatchedSchedule(off, [quiet, autoOverride])).toBe(true)
    const hint = describeSourceTimer(autoOverride, off, false, now, "en-US")
    expect(hint?.text).toContain("Auto · next in")
    expect(hint?.tooltip).toContain("Posts ~every 14d → checking every 3d")

    // Learning Auto source (no median post gap yet)
    const learning = makeSource(globalAuto, null, nowSec - 3600, null, nowSec)
    const learningHint = describeSourceTimer(learning, globalAuto, false, now, "en-US")
    expect(learningHint?.tooltip).toContain("learning post pace")

    // Per-source Off overriding an active global schedule -> "Manual only"
    const manualOnly = makeSource(globalAuto, { kind: "off" }, nowSec - 3600, null, nowSec)
    expect(describeSourceTimer(manualOnly, globalAuto, false, now, "en-US")).toEqual({
      text: "Manual only",
      tooltip: "Automatic checks are turned off for this source. Use Check Now or Check All to check it.",
      muted: true,
    })

    // Non-overridden fixed manual schedule stays quiet on individual cards
    const globalManual: WatchedSchedule = { kind: "manual", schedule: { kind: "every", hours: 6 } }
    const inheritingManual = makeSource(globalManual, null, nowSec - 3600, null, nowSec)
    expect(describeSourceTimer(inheritingManual, globalManual, false, now, "en-US")).toBeNull()

    // Relative countdown within 24h + exact clock tooltip
    const status = describeWatchedSchedule(globalManual, [inheritingManual], false, now, "en-US")
    expect(status).toEqual({ text: "Next check in 5h", paused: false, tooltip: "Next check: 1:00 PM" })

    // Paused state
    expect(describeWatchedSchedule(globalManual, [inheritingManual], true, now, "en-US")?.paused).toBe(true)

    // Beyond 24h -> exact clock readout
    const manual3d = makeSource(
      off,
      { kind: "manual", schedule: { kind: "every", hours: 72 } },
      nowSec - 3600,
      null,
      nowSec,
    )
    const expectedMs = (nowSec + 71 * 3600) * 1000
    expect(describeWatchedSchedule(off, [manual3d], false, now, "en-US")).toEqual({
      text: `Next check: ${formatClockTime(expectedMs, "en-US", undefined, now)}`,
      paused: false,
    })
  })
})

describe("shouldSwitchToAllNew", () => {
  it("switches on manual finds, stays on Sources when scheduled checks finish while viewing Sources", () => {
    expect(shouldSwitchToAllNew(false, "sources", false, false)).toBe(false)
    expect(shouldSwitchToAllNew(true, "allNew", false, false)).toBe(false)
    expect(shouldSwitchToAllNew(true, "sources", false, true)).toBe(true)
    expect(shouldSwitchToAllNew(true, "sources", true, true)).toBe(false)
    expect(shouldSwitchToAllNew(true, "sources", true, false)).toBe(true)
  })
})
