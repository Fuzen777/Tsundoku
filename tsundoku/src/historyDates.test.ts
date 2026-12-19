import { describe, expect, it } from "vitest"
import {
  applyCalendarDayClick,
  calendarMonthDays,
  dateBounds,
  formatCustomDateSummary,
  parseIsoDate,
  toIsoDate,
} from "./historyDates"

/** Seconds since 1970 at a local date and time. */
const at = (year: number, month: number, day: number, hours = 0) =>
  Math.floor(new Date(year, month - 1, day, hours).getTime() / 1000)

describe("dateBounds", () => {
  const now = new Date(2026, 10, 6, 15, 30)

  it("starts each range at a midnight, counting today and this year", () => {
    expect(dateBounds("any", now)).toEqual({ from: null, until: null })
    expect(dateBounds("today", now)).toEqual({ from: at(2026, 11, 6), until: null })
    expect(dateBounds("week", now)).toEqual({ from: at(2026, 10, 31), until: null })
    expect(dateBounds("month", now)).toEqual({ from: at(2026, 10, 8), until: null })
    expect(dateBounds("thisYear", now)).toEqual({ from: at(2026, 1, 1), until: null })
    expect(dateBounds("year", now)).toEqual({ from: at(2025, 11, 6), until: null })
  })

  it("takes both days of a custom range", () => {
    expect(dateBounds("custom", now, "2026-01-01", "2026-01-31")).toEqual({
      from: at(2026, 1, 1),
      until: at(2026, 2, 1),
    })
  })

  it("leaves an empty custom date unbounded and rejects overflow calendar dates", () => {
    expect(dateBounds("custom", now, "", "2026-01-31")).toEqual({ from: null, until: at(2026, 2, 1) })
    expect(dateBounds("custom", now, "2026-01-01", "")).toEqual({ from: at(2026, 1, 1), until: null })
    expect(dateBounds("custom", now, "not a date", "")).toEqual({ from: null, until: null })
    expect(parseIsoDate("2026-02-30")).toBeNull()
    expect(toIsoDate(2026, 0, 5)).toBe("2026-01-05")
  })
})

describe("calendar helpers", () => {
  it("builds a 42-cell Sunday-first month grid", () => {
    const cells = calendarMonthDays(2026, 10) // November 2026 starts on Sunday Nov 1
    expect(cells.length).toBe(42)
    expect(cells[0]).toEqual({ iso: "2026-11-01", day: 1, inMonth: true })
    expect(cells[29]).toEqual({ iso: "2026-11-30", day: 30, inMonth: true })
    expect(cells[30]).toEqual({ iso: "2026-12-01", day: 1, inMonth: false })
  })

  it("selects and orders custom calendar endpoints on clicks", () => {
    expect(applyCalendarDayClick("", "", "2026-11-05")).toEqual({ from: "2026-11-05", to: "" })
    expect(applyCalendarDayClick("2026-11-05", "", "2026-11-12")).toEqual({
      from: "2026-11-05",
      to: "2026-11-12",
    })
    expect(applyCalendarDayClick("2026-11-12", "", "2026-11-05")).toEqual({
      from: "2026-11-05",
      to: "2026-11-12",
    })
    expect(applyCalendarDayClick("2026-11-05", "2026-11-12", "2026-11-20")).toEqual({
      from: "2026-11-20",
      to: "",
    })
  })

  it("formats compact custom range summaries", () => {
    const labels = {
      custom: "Custom Range",
      fromDate: (d: string) => `From ${d}`,
      untilDate: (d: string) => `Until ${d}`,
    }
    expect(formatCustomDateSummary("2026-11-01", "2026-11-15", labels)).toBe("2026-11-01 – 2026-11-15")
    expect(formatCustomDateSummary("2026-11-08", "2026-11-08", labels)).toBe("2026-11-08")
    expect(formatCustomDateSummary("2026-11-01", "", labels)).toBe("From 2026-11-01")
    expect(formatCustomDateSummary("", "2026-11-15", labels)).toBe("Until 2026-11-15")
    expect(formatCustomDateSummary("", "", labels)).toBe("Custom Range")
  })
})
