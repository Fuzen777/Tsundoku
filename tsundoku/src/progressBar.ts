export type ProgressBarRounded = "card" | "tile" | "none"

/** Shared border-hugging bottom-edge track class wired to the user's `--progress-bar-height` preference. */
export const EDGE_PROGRESS_TRACK =
  "pointer-events-none absolute inset-x-0 bottom-0 h-[var(--progress-bar-height,4px)] overflow-hidden bg-line"

/** Returns the bottom-edge track classes matching the host container's corner radius (`Card`, tile, or flush row). */
export function progressBarTrackClasses(rounded: ProgressBarRounded = "card", flat = false): string {
  if (flat || rounded === "none") return EDGE_PROGRESS_TRACK
  const radius = rounded === "tile" ? "rounded-b-[6px]" : "rounded-b-[7px]"
  return `${EDGE_PROGRESS_TRACK} ${radius}`
}
