import { useContext, useState } from "react"
import { progressBarTrackClasses, type ProgressBarRounded } from "../progressBar"
import { FlatCardContext } from "../tileRows"
import { classes } from "./styles"

interface ProgressBarProps {
  /** From 0 to 1. Without it the bar slides back and forth, for work whose length isn't known. */
  value?: number
  /** What is in progress, for screen readers. */
  label: string
  /** Accent while active; muted for paused downloads keeping partial progress. */
  tone?: "accent" | "muted"
  /** Bottom corner rounding matching the host `relative` container (`card` by default, `tile`, or `none`). */
  rounded?: ProgressBarRounded
}

/**
 * A border-hugging bottom-edge bar for an action in progress. Its height follows `--progress-bar-height` from
 * Settings → General → Appearance, and its fill glides to each new value over half a second (DESIGN.md → Motion); going
 * back, such as a download's next file starting, it jumps.
 */
export function ProgressBar({ value, label, tone = "accent", rounded = "card" }: ProgressBarProps) {
  const flat = useContext(FlatCardContext)
  const percent = value === undefined ? undefined : Math.round(Math.min(Math.max(value, 0), 1) * 100)
  const [last, setLast] = useState(percent)
  const [rising, setRising] = useState(true)
  if (percent !== last) {
    setLast(percent)
    setRising(percent === undefined || last === undefined || percent >= last)
  }
  const muted = tone === "muted"
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      className={progressBarTrackClasses(rounded, flat)}
    >
      {percent === undefined ? (
        !muted && <div className="absolute inset-y-0 left-0 w-1/3 animate-indeterminate bg-accent" />
      ) : (
        <div
          className={classes(
            "h-full",
            muted
              ? "bg-fg-muted/50"
              : classes("bg-accent", rising && "transition-[width] duration-500 ease-linear motion-reduce:transition-none"),
          )}
          style={{ width: `${percent}%` }}
        />
      )}
    </div>
  )
}
