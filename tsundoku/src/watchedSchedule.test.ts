import { describe, expect, it } from "vitest"
import type { WatchedSchedule } from "./bindings/WatchedSchedule"
import { formatClockTime } from "./format"
import { shouldSwitchToAllNew } from "./queueEvents"
import {
  describeWatchedSchedule,
  formatTimeInputValue,
  nextScheduledCheckMs,
  parseTimeInputValue,
  scheduleFromOptionValue,
  scheduleOptionValue,
} from "./watchedSchedule"

describe("watchedSchedule helpers", () => {
  it("round-trips schedule option values and daily time input strings", () => {
    const off: WatchedSchedule = { kind: "off" }
    const every6: WatchedSchedule = { kind: "every", hours: 6 }
    const daily: WatchedSchedule = { kind: "daily", hour: 21, minute: 5 }

    expect(scheduleOptionValue(off)).toBe("off")
    expect(scheduleOptionValue(every6)).toBe("every:6")
    expect(scheduleOptionValue(daily)).toBe("daily")

    expect(scheduleFromOptionValue("every:12", off)).toEqual({ kind: "every", hours: 12 })
    expect(scheduleFromOptionValue("daily", off)).toEqual({ kind: "daily", hour: 9, minute: 0 })
    expect(scheduleFromOptionValue("daily", daily)).toEqual(daily)
    expect(scheduleFromOptionValue("off", daily)).toEqual({ kind: "off" })

    expect(formatTimeInputValue(7, 5)).toBe("07:05")
    expect(parseTimeInputValue("21:45")).toEqual({ hour: 21, minute: 45 })
    expect(parseTimeInputValue("25:00")).toBeNull()
    expect(parseTimeInputValue("bad")).toBeNull()
  })

  it("computes next check timestamps and subtle status labels", () => {
    const now = new Date(2026, 11, 13, 8, 0, 0, 0).getTime()
    const nowSec = Math.floor(now / 1000)

    expect(describeWatchedSchedule({ kind: "off" }, [{ lastCheckedAt: null, checking: false }], false, now)).toBeNull()

    expect(
      describeWatchedSchedule({ kind: "every", hours: 3 }, [{ lastCheckedAt: nowSec, checking: false }], true, now),
    ).toEqual({
      text: "Scheduled checks paused",
      paused: true,
      tooltip: "Scheduled checks are paused. Resume them from the Pause button in the title bar.",
    })

    expect(describeWatchedSchedule({ kind: "every", hours: 3 }, [], false, now)).toEqual({
      text: "Starts once you follow a source.",
      paused: false,
    })

    // Within 60s -> Next check soon with no tooltip.
    expect(
      describeWatchedSchedule({ kind: "every", hours: 1 }, [{ lastCheckedAt: nowSec - 3570, checking: false }], false, now, "en-US"),
    ).toEqual({ text: "Next check soon", paused: false })

    // 45 minutes out -> relative countdown + exact clock time in tooltip.
    expect(
      describeWatchedSchedule({ kind: "every", hours: 1 }, [{ lastCheckedAt: nowSec - 900, checking: false }], false, now, "en-US"),
    ).toEqual({ text: "Next check in 45m", paused: false, tooltip: "Next check: 8:45 AM" })

    // Checked 1 hour ago on a 3h interval -> next check in 2 hours (10:00 AM).
    expect(nextScheduledCheckMs({ kind: "every", hours: 3 }, [{ lastCheckedAt: nowSec - 3600 }], now)).toBe(
      (nowSec + 2 * 3600) * 1000,
    )
    const status = describeWatchedSchedule(
      { kind: "every", hours: 3 },
      [{ lastCheckedAt: nowSec - 3600, checking: false }],
      false,
      now,
      "en-US",
    )
    expect(status).toEqual({ text: "Next check in 2h", paused: false, tooltip: "Next check: 10:00 AM" })

    // 2h 15m out -> combined hours + minutes countdown.
    expect(
      describeWatchedSchedule(
        { kind: "every", hours: 3 },
        [{ lastCheckedAt: nowSec - 45 * 60, checking: false }],
        false,
        now,
        "en-US",
      ),
    ).toEqual({ text: "Next check in 2h 15m", paused: false, tooltip: "Next check: 10:15 AM" })

    // Exactly 24h out -> relative countdown still applies with tooltip.
    const exact24h = now + 24 * 3600 * 1000
    expect(
      describeWatchedSchedule(
        { kind: "every", hours: 24 },
        [{ lastCheckedAt: nowSec, checking: false }],
        false,
        now,
        "en-US",
      ),
    ).toEqual({
      text: "Next check in 24h",
      paused: false,
      tooltip: `Next check: ${formatClockTime(exact24h, "en-US", undefined, now)}`,
    })

    // Beyond 24h (e.g. checked after today's 09:00 daily slot while currently 08:00? Simulate 09:30 -> tomorrow 09:00 is 23h 30m,
    // while checking against yesterday's future slot doesn't happen, so pass a daily schedule whose slot is >24h away via future check timestamp).
    const atMorning = new Date(2026, 11, 13, 8, 0, 0, 0).getTime()
    const next25h = atMorning + 25 * 3600 * 1000
    expect(
      describeWatchedSchedule(
        { kind: "every", hours: 24 },
        [{ lastCheckedAt: Math.floor((atMorning + 3600 * 1000) / 1000), checking: false }],
        false,
        atMorning,
        "en-US",
      ),
    ).toEqual({
      text: `Next check: ${formatClockTime(next25h, "en-US", undefined, atMorning)}`,
      paused: false,
    })

    // Daily at 09:00 while local time is 08:00 and source checked yesterday evening -> due at 09:00 today.
    const yesterdayEveningSec = nowSec - 12 * 3600
    expect(
      nextScheduledCheckMs({ kind: "daily", hour: 9, minute: 0 }, [{ lastCheckedAt: yesterdayEveningSec }], now),
    ).toBe(new Date(2026, 11, 13, 9, 0, 0, 0).getTime())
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
