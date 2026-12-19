import type { ClipRange } from "./bindings/ClipRange"
import type { VideoInfo } from "./bindings/VideoInfo"
import { formatDuration } from "./format"
import { strings } from "./strings"

/** Editable UI state for the shared `ClipTrimmer` component (`TSUN-131`). */
export interface ClipDraft {
  startSeconds: number
  endSeconds: number
  exactCut: boolean
}

/** Whole-second video duration eligible for trimming, or `null` for posts, files, or unknown/tiny durations. */
export function totalDurationSeconds(video: Pick<VideoInfo, "post" | "files" | "durationSeconds">): number | null {
  if (video.post != null || video.files != null) return null
  if (video.durationSeconds === null || !Number.isFinite(video.durationSeconds)) return null
  const rounded = Math.round(video.durationSeconds)
  return rounded >= 2 ? rounded : null
}

/** Un-trimmed draft covering the full video duration. */
export function defaultClipDraft(duration: number): ClipDraft {
  return { startSeconds: 0, endSeconds: Math.max(1, Math.round(duration)), exactCut: false }
}

/** Formats whole seconds as zero-padded `HH:MM:SS` for editable timestamp inputs. */
export function formatClockInput(seconds: number): string {
  const safe = Math.max(0, Math.round(seconds))
  const hours = Math.floor(safe / 3600)
  const minutes = Math.floor((safe % 3600) / 60)
  const secs = safe % 60
  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`
}

/** Parses `HH:MM:SS`, `MM:SS`, or whole seconds into seconds; returns `null` when invalid. */
export function parseClockInput(raw: string): number | null {
  const trimmed = raw.trim()
  if (!trimmed) return null
  if (/^\d+$/.test(trimmed)) {
    const value = Number.parseInt(trimmed, 10)
    return Number.isSafeInteger(value) && value >= 0 ? value : null
  }
  const parts = trimmed.split(":")
  if (parts.length !== 2 && parts.length !== 3) return null
  if (!parts.every((part) => /^\d{1,2}$/.test(part) || (parts.length === 3 && part === parts[0] && /^\d+$/.test(part)))) {
    return null
  }
  const numbers = parts.map((part) => Number.parseInt(part, 10))
  if (numbers.length === 2) {
    const [minutes, seconds] = numbers
    if (seconds >= 60) return null
    return minutes * 60 + seconds
  }
  const [hours, minutes, seconds] = numbers
  if (minutes >= 60 || seconds >= 60) return null
  return hours * 3600 + minutes * 60 + seconds
}

/** Clamps a clip draft so `0 <= startSeconds < endSeconds <= duration`. */
export function clampClipDraft(draft: ClipDraft, duration: number): ClipDraft {
  const max = Math.max(1, Math.round(duration))
  const rawStart = Number.isFinite(draft.startSeconds) ? Math.round(draft.startSeconds) : 0
  const rawEnd = Number.isFinite(draft.endSeconds) ? Math.round(draft.endSeconds) : max
  const startSeconds = Math.min(Math.max(rawStart, 0), max - 1)
  const endSeconds = Math.min(Math.max(rawEnd, startSeconds + 1), max)
  return {
    startSeconds,
    endSeconds,
    exactCut: draft.exactCut,
  }
}

/** Converts a `ClipDraft` into an exported `ClipRange`, returning `null` when it covers the full video. */
export function normalizeClipRange(draft: ClipDraft, duration: number): ClipRange | null {
  const clamped = clampClipDraft(draft, duration)
  const max = Math.max(1, Math.round(duration))
  if (clamped.startSeconds === 0 && clamped.endSeconds >= max) return null
  return {
    startSeconds: clamped.startSeconds,
    endSeconds: clamped.endSeconds,
  }
}

/** Concise badge shown in **Downloads** for trimmed video items. */
export function formatClipBadge(range: ClipRange, exactCut: boolean): string {
  return strings.clip.queueBadge(formatDuration(range.startSeconds), formatDuration(range.endSeconds), exactCut)
}
