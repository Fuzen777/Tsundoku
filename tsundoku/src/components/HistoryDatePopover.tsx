import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react"
import { createPortal } from "react-dom"
import { ChevronLeft, ChevronRight } from "lucide-react"
import {
  DATE_PRESETS,
  applyCalendarDayClick,
  calendarMonthDays,
  parseIsoDate,
  type DateRange,
} from "../historyDates"
import { strings } from "../strings"
import { Button } from "./Button"
import { TextInput } from "./Field"
import { classes } from "./styles"

const EDGE = 8
const GAP_PX = 4
const text = strings.history

interface HistoryDatePopoverProps {
  anchorRef: RefObject<HTMLButtonElement | null>
  range: DateRange
  from: string
  to: string
  onSelectRange: (range: DateRange, from?: string, to?: string) => void
  onClose: () => void
}

/**
 * Compact Date Range popover combining quick presets and an inline calendar + From/To date inputs for History.
 */
export function HistoryDatePopover({
  anchorRef,
  range,
  from,
  to,
  onSelectRange,
  onClose,
}: HistoryDatePopoverProps) {
  const panel = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState<{ x: number; y: number } | null>(null)
  const initialRef = parseIsoDate(from) ?? parseIsoDate(to)
  const today = new Date()
  const [viewMonth, setViewMonth] = useState(() => ({
    year: initialRef?.year ?? today.getFullYear(),
    monthIndex: initialRef?.monthIndex ?? today.getMonth(),
  }))

  const closeRef = useRef(onClose)
  useLayoutEffect(() => {
    closeRef.current = onClose
  })

  useLayoutEffect(() => {
    const element = panel.current
    if (!element) return
    const placeNow = () => {
      const anchor = anchorRef.current?.getBoundingClientRect()
      if (!anchor || anchor.width === 0) {
        closeRef.current()
        return
      }
      const { width, height } = element.getBoundingClientRect()
      const x = Math.max(EDGE, Math.min(anchor.left, window.innerWidth - width - EDGE))
      const y = Math.max(EDGE, Math.min(anchor.bottom + GAP_PX, window.innerHeight - height - EDGE))
      setPlace({ x, y })
    }
    placeNow()
    window.addEventListener("resize", placeNow)
    return () => window.removeEventListener("resize", placeNow)
  }, [anchorRef])

  useEffect(() => {
    const closeOnOutsideClick = (event: MouseEvent) => {
      const target = event.target as Node
      if (panel.current?.contains(target) || anchorRef.current?.contains(target)) return
      closeRef.current()
    }
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return
      event.preventDefault()
      event.stopPropagation()
      closeRef.current()
    }
    document.addEventListener("mousedown", closeOnOutsideClick)
    document.addEventListener("keydown", closeOnEscape)
    return () => {
      document.removeEventListener("mousedown", closeOnOutsideClick)
      document.removeEventListener("keydown", closeOnEscape)
    }
  }, [anchorRef])

  const monthLabel = new Intl.DateTimeFormat("en-US", { month: "long", year: "numeric" }).format(
    new Date(viewMonth.year, viewMonth.monthIndex, 1),
  )
  const cells = calendarMonthDays(viewMonth.year, viewMonth.monthIndex)

  const shiftMonth = (delta: number) => {
    setViewMonth((current) => {
      const next = new Date(current.year, current.monthIndex + delta, 1)
      return { year: next.getFullYear(), monthIndex: next.getMonth() }
    })
  }

  return createPortal(
    <div
      ref={panel}
      role="dialog"
      aria-label={text.datePicker.label}
      style={{ left: place?.x ?? 0, top: place?.y ?? 0 }}
      className={classes(
        "fixed z-50 flex max-w-[calc(100vw-16px)] flex-col gap-3 rounded-md border border-line-strong bg-bg p-3.5 shadow-lg sm:flex-row",
        !place && "opacity-0",
      )}
    >
      <div className="flex min-w-34 flex-col gap-1 border-b border-line pb-2.5 sm:border-r sm:border-b-0 sm:pr-3 sm:pb-0">
        <span className="px-2 pb-1 text-xs font-semibold text-fg-secondary">{text.datePicker.presets}</span>
        {DATE_PRESETS.map((preset) => {
          const active = range === preset
          return (
            <button
              key={preset}
              type="button"
              onClick={() => {
                onSelectRange(preset, "", "")
                onClose()
              }}
              className={`rounded px-2.5 py-1.5 text-left text-xs font-medium whitespace-nowrap transition-colors focus-visible:outline-2 focus-visible:outline-accent ${
                active ? "bg-accent-fill text-on-accent" : "text-fg hover:bg-input"
              }`}
            >
              {text.dateRanges[preset]}
            </button>
          )
        })}
      </div>

      <div className="flex flex-col gap-2.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-semibold text-fg-secondary">{text.datePicker.custom}</span>
          {range !== "any" && (
            <Button
              size="sm"
              variant="ghost"
              onClick={() => {
                onSelectRange("any", "", "")
                onClose()
              }}
            >
              {text.datePicker.reset}
            </Button>
          )}
        </div>

        <div className="grid grid-cols-2 gap-2">
          <label className="flex flex-col gap-1 text-xs text-fg-muted">
            <span>{text.datePicker.from}</span>
            <TextInput
              type="date"
              aria-label={text.datePicker.from}
              value={range === "custom" ? from : ""}
              max={range === "custom" ? to || undefined : undefined}
              onChange={(event) => {
                const nextFrom = event.target.value
                const parsed = parseIsoDate(nextFrom)
                if (parsed) setViewMonth({ year: parsed.year, monthIndex: parsed.monthIndex })
                onSelectRange(nextFrom || to ? "custom" : "any", nextFrom, range === "custom" ? to : "")
              }}
            />
          </label>
          <label className="flex flex-col gap-1 text-xs text-fg-muted">
            <span>{text.datePicker.to}</span>
            <TextInput
              type="date"
              aria-label={text.datePicker.to}
              value={range === "custom" ? to : ""}
              min={range === "custom" ? from || undefined : undefined}
              onChange={(event) => {
                const nextTo = event.target.value
                const parsed = parseIsoDate(nextTo)
                if (parsed) setViewMonth({ year: parsed.year, monthIndex: parsed.monthIndex })
                onSelectRange(from || nextTo ? "custom" : "any", range === "custom" ? from : "", nextTo)
              }}
            />
          </label>
        </div>

        <div className="flex flex-col gap-1.5 rounded-md border border-line bg-surface p-2">
          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              aria-label={text.datePicker.previousMonth}
              data-tooltip={text.datePicker.previousMonth}
              onClick={() => shiftMonth(-1)}
              className="flex size-6 items-center justify-center rounded text-fg-secondary hover:bg-input hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
            >
              <ChevronLeft size={14} />
            </button>
            <span className="text-xs font-semibold text-fg">{monthLabel}</span>
            <button
              type="button"
              aria-label={text.datePicker.nextMonth}
              data-tooltip={text.datePicker.nextMonth}
              onClick={() => shiftMonth(1)}
              className="flex size-6 items-center justify-center rounded text-fg-secondary hover:bg-input hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
            >
              <ChevronRight size={14} />
            </button>
          </div>

          <div className="grid grid-cols-7 gap-0.5 text-center text-[11px] font-medium text-fg-muted">
            {text.datePicker.weekdays.map((day) => (
              <span key={day} className="py-0.5">
                {day}
              </span>
            ))}
          </div>

          <div className="grid grid-cols-7 gap-0.5">
            {cells.map((cell) => {
              const activeFrom = range === "custom" ? from : ""
              const activeTo = range === "custom" ? to : ""
              const isEndpoint = cell.iso === activeFrom || cell.iso === activeTo
              const inBetween =
                Boolean(activeFrom && activeTo) && cell.iso > activeFrom && cell.iso < activeTo
              return (
                <button
                  key={cell.iso}
                  type="button"
                  aria-label={cell.iso}
                  onClick={() => {
                    const next = applyCalendarDayClick(activeFrom, activeTo, cell.iso)
                    onSelectRange("custom", next.from, next.to)
                  }}
                  className={classes(
                    "flex size-7 items-center justify-center rounded text-xs tabular-nums transition-colors focus-visible:outline-2 focus-visible:outline-accent",
                    isEndpoint
                      ? "bg-accent-fill font-semibold text-on-accent"
                      : inBetween
                        ? "bg-accent/15 text-fg"
                        : cell.inMonth
                          ? "text-fg hover:bg-input"
                          : "text-fg-muted hover:bg-input",
                  )}
                >
                  {cell.day}
                </button>
              )
            })}
          </div>
        </div>
      </div>
    </div>,
    document.body,
  )
}
