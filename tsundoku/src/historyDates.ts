/** How far back the history view looks, by its last download's date. */
export type DateRange = "any" | "today" | "week" | "month" | "thisYear" | "year" | "custom"

export const DATE_RANGES: readonly DateRange[] = ["any", "today", "week", "month", "thisYear", "year", "custom"]

/** Quick ranges shown in the History Date Range popover. */
export const DATE_PRESETS: readonly Exclude<DateRange, "year" | "custom">[] = [
  "any",
  "today",
  "week",
  "month",
  "thisYear",
]

/** From and until, in seconds since 1970, null for no bound. */
export interface DateBounds {
  from: number | null
  until: number | null
}

/**
 * The bounds of a range, in the reader's own time zone, worked out when the range is picked (the history's query
 * keeps them, so they don't move while the view is open). Each starts at a midnight: Today at today's, Past 7 Days at
 * the one 6 days before, so it holds 7 days with today. Custom takes two calendar dates ("2026-11-06"), both days
 * included, either left empty for no bound.
 */
export function dateBounds(range: DateRange, now: Date, customFrom = "", customTo = ""): DateBounds {
  const midnight = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate())
  const seconds = (date: Date) => Math.floor(date.getTime() / 1000)
  const daysBefore = (days: number) => {
    const day = midnight(now)
    day.setDate(day.getDate() - days)
    return { from: seconds(day), until: null }
  }
  switch (range) {
    case "any":
      return { from: null, until: null }
    case "today":
      return daysBefore(0)
    case "week":
      return daysBefore(6)
    case "month":
      return daysBefore(29)
    case "thisYear":
      return { from: seconds(new Date(now.getFullYear(), 0, 1)), until: null }
    case "year": {
      const day = midnight(now)
      day.setFullYear(day.getFullYear() - 1)
      return { from: seconds(day), until: null }
    }
    case "custom": {
      const from = calendarDay(customFrom)
      const to = calendarDay(customTo)
      if (to) to.setDate(to.getDate() + 1)
      return { from: from && seconds(from), until: to && seconds(to) }
    }
  }
}

/** Formats a local year/monthIndex/day tuple as `YYYY-MM-DD`. */
export function toIsoDate(year: number, monthIndex: number, day: number): string {
  const date = new Date(year, monthIndex, day)
  const y = String(date.getFullYear()).padStart(4, "0")
  const m = String(date.getMonth() + 1).padStart(2, "0")
  const d = String(date.getDate()).padStart(2, "0")
  return `${y}-${m}-${d}`
}

/** Parses `YYYY-MM-DD` into `{ year, monthIndex, day }`, rejecting overflow/invalid strings. */
export function parseIsoDate(text: string): { year: number; monthIndex: number; day: number } | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text)
  if (!match) return null
  const year = Number(match[1])
  const monthIndex = Number(match[2]) - 1
  const day = Number(match[3])
  const date = new Date(year, monthIndex, day)
  if (date.getFullYear() !== year || date.getMonth() !== monthIndex || date.getDate() !== day) {
    return null
  }
  return { year, monthIndex, day }
}

/** Returns 42 calendar cells (6 Sunday-first weeks) covering `year`/`monthIndex`. */
export function calendarMonthDays(
  year: number,
  monthIndex: number,
): Array<{ iso: string; day: number; inMonth: boolean }> {
  const firstDay = new Date(year, monthIndex, 1)
  const startOffset = firstDay.getDay()
  const cells: Array<{ iso: string; day: number; inMonth: boolean }> = []
  for (let index = 0; index < 42; index += 1) {
    const cellDate = new Date(year, monthIndex, 1 - startOffset + index)
    cells.push({
      iso: toIsoDate(cellDate.getFullYear(), cellDate.getMonth(), cellDate.getDate()),
      day: cellDate.getDate(),
      inMonth: cellDate.getMonth() === monthIndex && cellDate.getFullYear() === year,
    })
  }
  return cells
}

/** Updates a custom `[from, to]` range when clicking `clicked` in the calendar grid. */
export function applyCalendarDayClick(
  from: string,
  to: string,
  clicked: string,
): { from: string; to: string } {
  if (!from || (from && to)) {
    return { from: clicked, to: "" }
  }
  if (clicked < from) {
    return { from: clicked, to: from }
  }
  return { from, to: clicked }
}

/** Short label for an active custom date selection shown in chips and the Date Range trigger. */
export function formatCustomDateSummary(
  from: string,
  to: string,
  labels: { custom: string; fromDate: (d: string) => string; untilDate: (d: string) => string },
): string {
  if (from && to) return from === to ? from : `${from} – ${to}`
  if (from) return labels.fromDate(from)
  if (to) return labels.untilDate(to)
  return labels.custom
}

/** Midnight at the start of a "YYYY-MM-DD" date, in the reader's time zone, or null for anything else. */
function calendarDay(text: string): Date | null {
  const parsed = parseIsoDate(text)
  if (!parsed) return null
  return new Date(parsed.year, parsed.monthIndex, parsed.day)
}
