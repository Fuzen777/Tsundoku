import { describe, expect, it } from "vitest"
import type { WatchedSchedule } from "./bindings/WatchedSchedule"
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
    })

    expect(describeWatchedSchedule({ kind: "every", hours: 3 }, [], false, now)).toEqual({
      text: "Starts once you follow a source.",
      paused: false,
    })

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
    expect(status).toEqual({ text: "Next check: 10:00 AM", paused: false })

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
