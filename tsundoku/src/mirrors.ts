import { ArrowLeftRight, Check } from "lucide-react"
import type { HistoryAlias } from "./bindings/HistoryAlias"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { MirrorEntry } from "./bindings/MirrorEntry"
import type { MirrorKind } from "./bindings/MirrorKind"
import type { MirrorStatus } from "./bindings/MirrorStatus"
import type { ContextMenuItem } from "./components/ContextMenu"
import { strings } from "./strings"

const VOLATILE_QUERY_KEYS = new Set([
  "password",
  "pass",
  "pw",
  "key",
  "token",
  "sig",
  "signature",
  "expires",
  "fbclid",
  "gclid",
])

/** Normalizes a mirror URL for deduplication and active-mirror comparison. */
export function canonicalMirrorKey(url: string): string {
  const trimmed = url.trim()
  if (!trimmed) return ""
  const withScheme = /^[a-z][a-z\d+\-.]*:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`
  try {
    const parsed = new URL(withScheme)
    parsed.username = ""
    parsed.password = ""
    parsed.hash = ""
    parsed.hostname = parsed.hostname.toLowerCase().replace(/^www\./, "")
    if (parsed.pathname.length > 1 && parsed.pathname.endsWith("/")) {
      parsed.pathname = parsed.pathname.replace(/\/+$/, "") || "/"
    }
    const kept: Array<[string, string]> = []
    parsed.searchParams.forEach((value, key) => {
      const lower = key.toLowerCase()
      if (VOLATILE_QUERY_KEYS.has(lower) || lower.startsWith("utm_") || lower.startsWith("x-amz-")) {
        return
      }
      kept.push([key, value])
    })
    kept.sort(([aKey, aVal], [bKey, bVal]) => aKey.localeCompare(bKey) || aVal.localeCompare(bVal))
    parsed.search = ""
    for (const [key, value] of kept) {
      parsed.searchParams.append(key, value)
    }
    return parsed.toString()
  } catch {
    return trimmed.split("#")[0] ?? trimmed
  }
}

/** Strips userinfo, sensitive/volatile query params, and `#fragment` before showing a URL in popovers or History. */
export function sanitizeMirrorUrlForDisplay(url: string): string {
  const trimmed = url.trim()
  if (!trimmed) return ""
  const withScheme = /^[a-z][a-z\d+\-.]*:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`
  try {
    const parsed = new URL(withScheme)
    parsed.username = ""
    parsed.password = ""
    parsed.hash = ""
    const kept: Array<[string, string]> = []
    parsed.searchParams.forEach((value, key) => {
      const lower = key.toLowerCase()
      if (VOLATILE_QUERY_KEYS.has(lower) || lower.startsWith("utm_") || lower.startsWith("x-amz-")) {
        return
      }
      kept.push([key, value])
    })
    parsed.search = ""
    for (const [key, value] of kept) {
      parsed.searchParams.append(key, value)
    }
    return parsed.toString()
  } catch {
    return trimmed.split("#")[0] ?? trimmed
  }
}

function fallbackHostName(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./i, "")
  } catch {
    return url
  }
}

function dedupeMirrors(mirrors: readonly MirrorEntry[]): MirrorEntry[] {
  const seen = new Set<string>()
  const result: MirrorEntry[] = []
  for (const entry of mirrors) {
    const key = canonicalMirrorKey(entry.url)
    if (!key || seen.has(key)) continue
    seen.add(key)
    result.push(entry)
  }
  return result
}

/** Deduplicated downloadable alternate mirrors whose canonical URL differs from `activeUrl`. */
export function alternateMirrors(mirrors: readonly MirrorEntry[], activeUrl: string): MirrorEntry[] {
  const activeKey = canonicalMirrorKey(activeUrl)
  return dedupeMirrors(mirrors).filter(
    (entry) => entry.kind === "mirror" && canonicalMirrorKey(entry.url) !== activeKey,
  )
}

/** Number of downloadable alternate mirrors that are not marked `dead`. */
export function availableAlternateCount(mirrors: readonly MirrorEntry[], activeUrl: string): number {
  return alternateMirrors(mirrors, activeUrl).filter((entry) => entry.status !== "dead").length
}

/** First alternate mirror eligible for one-click `Try Another Mirror` fallback (`ready` or `untried`). */
export function nextUntriedMirror(mirrors: readonly MirrorEntry[], activeUrl: string): MirrorEntry | null {
  return (
    alternateMirrors(mirrors, activeUrl).find(
      (entry) => entry.status === "ready" || entry.status === "untried",
    ) ?? null
  )
}

export interface DisplayMirror {
  url: string
  displayUrl: string
  hostName: string
  status: MirrorStatus
  kind: MirrorKind
  isActive: boolean
}

/** Ordered list for the mirror popover: active primary first, then downloadable alternates, then reference aliases. */
export function displayMirrors(
  mirrors: readonly MirrorEntry[],
  activeUrl: string,
  activeHostName?: string,
): DisplayMirror[] {
  const activeKey = canonicalMirrorKey(activeUrl)
  const deduped = dedupeMirrors(mirrors)
  const activeEntry = deduped.find((entry) => canonicalMirrorKey(entry.url) === activeKey)
  const items: DisplayMirror[] = [
    {
      url: activeEntry?.url ?? activeUrl,
      displayUrl: sanitizeMirrorUrlForDisplay(activeEntry?.url ?? activeUrl),
      hostName: activeEntry?.hostName || activeHostName || fallbackHostName(activeUrl),
      status: activeEntry?.status ?? "ready",
      kind: activeEntry?.kind ?? "mirror",
      isActive: true,
    },
  ]
  const rest = deduped.filter((entry) => canonicalMirrorKey(entry.url) !== activeKey)
  for (const entry of rest) {
    if (entry.kind !== "mirror") continue
    items.push({
      url: entry.url,
      displayUrl: sanitizeMirrorUrlForDisplay(entry.url),
      hostName: entry.hostName || fallbackHostName(entry.url),
      status: entry.status,
      kind: entry.kind,
      isActive: false,
    })
  }
  for (const entry of rest) {
    if (entry.kind === "mirror") continue
    items.push({
      url: entry.url,
      displayUrl: sanitizeMirrorUrlForDisplay(entry.url),
      hostName: entry.hostName || fallbackHostName(entry.url),
      status: entry.status,
      kind: entry.kind,
      isActive: false,
    })
  }
  return items
}

export interface HistoryMirrorOption {
  url: string
  displayUrl: string
  hostName: string
  kind: MirrorKind
  isOriginal: boolean
}

/** Primary URL plus deduplicated saved aliases (`mirror` entries first, then reference aliases) for History. */
export function historyDownloadMirrors(
  video: Pick<HistoryVideo, "url" | "siteName" | "aliases">,
): HistoryMirrorOption[] {
  const seen = new Set<string>()
  const primaryKey = canonicalMirrorKey(video.url)
  if (primaryKey) seen.add(primaryKey)
  const options: HistoryMirrorOption[] = [
    {
      url: video.url,
      displayUrl: sanitizeMirrorUrlForDisplay(video.url),
      hostName: video.siteName || fallbackHostName(video.url),
      kind: "mirror",
      isOriginal: true,
    },
  ]
  const ordered: HistoryAlias[] = [
    ...video.aliases.filter((alias) => alias.kind === "mirror"),
    ...video.aliases.filter((alias) => alias.kind !== "mirror"),
  ]
  for (const alias of ordered) {
    const key = canonicalMirrorKey(alias.url)
    if (!key || seen.has(key)) continue
    seen.add(key)
    options.push({
      url: alias.url,
      displayUrl: sanitizeMirrorUrlForDisplay(alias.url),
      hostName: alias.hostName || fallbackHostName(alias.url),
      kind: alias.kind,
      isOriginal: false,
    })
  }
  return options
}

/** Human-readable status label and semantic text color class for a mirror row. */
export function mirrorStatusMeta(status: MirrorStatus): { label: string; toneClass: string } {
  const toneClass =
    status === "ready"
      ? "text-success"
      : status === "untried"
        ? "text-fg-secondary"
        : status === "needsAccount"
          ? "text-warning"
          : "text-danger"
  return {
    label: strings.mirrors.status[status],
    toneClass,
  }
}

/** Shared right-click `Switch Mirror…` submenu builder for Pending and Downloads rows/tiles. */
export function switchMirrorMenuItems({
  mirrors,
  activeUrl,
  activeHostName,
  onSwitch,
}: {
  mirrors: readonly MirrorEntry[]
  activeUrl: string
  activeHostName?: string
  onSwitch: (mirrorUrl: string) => void
}): ContextMenuItem[] {
  if (alternateMirrors(mirrors, activeUrl).length === 0) return []
  const items: ContextMenuItem[] = displayMirrors(mirrors, activeUrl, activeHostName)
    .filter((entry) => entry.kind === "mirror")
    .map((entry) =>
      entry.isActive
        ? {
            label: `${entry.hostName} (${strings.mirrors.active})`,
            icon: Check,
            disabled: true,
            onSelect: () => {},
          }
        : {
            label: `${entry.hostName} (${mirrorStatusMeta(entry.status).label})`,
            onSelect: () => onSwitch(entry.url),
          },
    )
  return [
    {
      label: strings.mirrors.switchMirrorMenu,
      icon: ArrowLeftRight,
      items,
    },
  ]
}
