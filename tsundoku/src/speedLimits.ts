import { strings } from "./strings"

/** Downloads at Once, Downloads per Site, and Torrents Downloading at Once without a limit (`NO_LIMIT` in the core). */
export const NO_LIMIT = 0

/** How many downloads or torrents can run at once, up to `MAX_AT_ONCE` / `MOST_TORRENTS_AT_ONCE` in the core. */
export const AT_ONCE_CHOICES = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] as const

export const KIB = 1024
export const MIB = 1024 * KIB
export const GIB = 1024 * MIB

const UNIT_MULTIPLIERS = {
  K: KIB,
  M: MIB,
  G: GIB,
} as const

type UnitSuffix = keyof typeof UNIT_MULTIPLIERS

const LIMIT_PATTERN = /^(\d+(?:\.\d*)?|\.\d+)\s*([kmgKMG])?$/

export type DownloadRateLimitParse =
  | { kind: "empty" }
  | { kind: "valid"; bytes: number; normalized: string }
  | { kind: "invalid" }

export type TorrentSpeedLimitParse =
  | { kind: "empty" }
  | { kind: "valid"; bytes: number }
  | { kind: "invalid" }

/** Formats bytes per second in IEC binary units (`B/s`, `KiB/s`, `MiB/s`, `GiB/s`, `TiB/s`) with up to 2 decimals. */
export function formatIecSpeed(bytesPerSecond: number): string {
  const units = strings.units.iecBytes
  if (!Number.isFinite(bytesPerSecond) || bytesPerSecond <= 0) {
    return strings.units.perSecond(`0 ${units[0]}`)
  }
  let value = bytesPerSecond
  let unitIndex = 0
  while (value >= KIB && unitIndex < units.length - 1) {
    value /= KIB
    unitIndex += 1
  }
  let rounded = Math.round(value * 100) / 100
  if (rounded >= KIB && unitIndex < units.length - 1) {
    unitIndex += 1
    rounded = Math.round((value / KIB) * 100) / 100
  }
  return strings.units.perSecond(`${rounded} ${units[unitIndex]}`)
}

/** The live readout beside a speed limit field: `= 10 MiB/s`. */
export function formatLimitReadout(bytesPerSecond: number): string {
  return strings.speedLimit.equals(formatIecSpeed(bytesPerSecond))
}

/** Parses a Downloads speed limit (`normalize_rate_limit` in the core): plain numbers are bytes/s; `K`, `M`, `G` are
 * 1024-based. Empty clears the limit. */
export function parseDownloadRateLimit(text: string): DownloadRateLimitParse {
  const trimmed = text.trim()
  if (trimmed === "") return { kind: "empty" }
  const normalizedInput = trimmed.replace(",", ".")
  const match = LIMIT_PATTERN.exec(normalizedInput)
  if (!match) return { kind: "invalid" }
  const numberPart = match[1]
  const value = Number(numberPart)
  if (!Number.isFinite(value) || value <= 0) return { kind: "invalid" }
  const unit = match[2]?.toUpperCase() as UnitSuffix | undefined
  const multiplier = unit ? UNIT_MULTIPLIERS[unit] : 1
  const bytes = value * multiplier
  if (!Number.isFinite(bytes) || bytes <= 0) return { kind: "invalid" }
  return { kind: "valid", bytes, normalized: `${numberPart}${unit ?? ""}` }
}

/** Parses a Torrents speed limit: plain numbers are KiB/s (for backwards muscle memory); `K`, `M`, `G` are 1024-based.
 * Empty or `0` clears the limit. */
export function parseTorrentSpeedLimit(text: string): TorrentSpeedLimitParse {
  const trimmed = text.trim()
  if (trimmed === "") return { kind: "empty" }
  const normalizedInput = trimmed.replace(",", ".")
  const match = LIMIT_PATTERN.exec(normalizedInput)
  if (!match) return { kind: "invalid" }
  const value = Number(match[1])
  if (!Number.isFinite(value)) return { kind: "invalid" }
  if (value === 0) return { kind: "empty" }
  const unit = match[2]?.toUpperCase() as UnitSuffix | undefined
  const multiplier = unit ? UNIT_MULTIPLIERS[unit] : KIB
  const raw = value * multiplier
  if (!Number.isFinite(raw) || raw > Number.MAX_SAFE_INTEGER) return { kind: "invalid" }
  return { kind: "valid", bytes: Math.max(1, Math.round(raw)) }
}

const DISPLAY_UNITS: readonly (readonly [UnitSuffix, number])[] = [
  ["G", GIB],
  ["M", MIB],
  ["K", KIB],
]

/** Formats a saved torrent limit in bytes/s as a compact suffixed input value (`512K`, `10M`, `1.5G`), empty for none. */
export function formatTorrentLimitField(bytes: number | null): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes <= 0) return ""
  const wholeBytes = Math.round(bytes)
  for (const [suffix, unitBytes] of DISPLAY_UNITS) {
    const value = wholeBytes / unitBytes
    const rounded = Math.round(value * 100) / 100
    if (rounded >= 1 && Math.round(rounded * unitBytes) === wholeBytes) {
      return `${rounded}${suffix}`
    }
  }
  const fallback = DISPLAY_UNITS.find(([, unitBytes]) => wholeBytes >= unitBytes) ?? DISPLAY_UNITS[DISPLAY_UNITS.length - 1]
  const [suffix, unitBytes] = fallback
  const rounded = Math.round((wholeBytes / unitBytes) * 100) / 100
  return `${rounded}${suffix}`
}

/** Live `= ...` IEC binary readout for what is currently shown in a speed limit field, or `null` when empty/invalid. */
export function liveSpeedLimitReadout(text: string, plainUnit: "B" | "K"): string | null {
  const parsed = plainUnit === "B" ? parseDownloadRateLimit(text) : parseTorrentSpeedLimit(text)
  return parsed.kind === "valid" ? formatLimitReadout(parsed.bytes) : null
}
