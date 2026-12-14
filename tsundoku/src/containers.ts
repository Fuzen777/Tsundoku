import type { BrowserContainer } from "./bindings/BrowserContainer"
import { strings } from "./strings"

export const DEFAULT_CONTAINER_STORE_ID = "firefox-default"

/** Normalizes a Firefox/Zen container ID (`"firefox-default"` or `"firefox-container-<positive digits>"`). */
export function normalizeContainerId(raw: string | null | undefined): string | null {
  const trimmed = raw?.trim()
  if (!trimmed) return null
  if (trimmed === DEFAULT_CONTAINER_STORE_ID) return DEFAULT_CONTAINER_STORE_ID
  const match = /^firefox-container-(\d+)$/.exec(trimmed)
  if (!match) return null
  const id = Number.parseInt(match[1], 10)
  return Number.isSafeInteger(id) && id > 0 ? `firefox-container-${id}` : null
}

export const COMMON_CONTAINER_SITES = [
  "x.com",
  "instagram.com",
  "youtube.com",
  "tiktok.com",
  "reddit.com",
  "patreon.com",
  "pixiv.net",
  "bsky.app",
  "twitch.tv",
  "facebook.com",
  "nicovideo.jp",
  "bilibili.com",
] as const

/** Human-readable label for a cookie container storeId, falling back when removed or before containers load. */
export function containerLabel(
  storeId: string | null | undefined,
  containers: readonly BrowserContainer[] = [],
): string | null {
  if (!storeId) return null
  const found = containers.find((container) => container.storeId === storeId)
  if (found) return found.name
  if (storeId === DEFAULT_CONTAINER_STORE_ID) return strings.containers.noContainer
  const match = /^firefox-container-(\d+)$/.exec(storeId)
  if (match) return strings.containers.fallback(Number(match[1]))
  return storeId
}

/** Normalizes a typed site domain or URL key for Per-Site Containers (`https://www.X.com/i` -> `x.com`). */
export function normalizeSiteContainerKey(raw: string): string {
  const trimmed = raw.trim().toLowerCase()
  const withoutScheme = trimmed.includes("://") ? trimmed.split("://", 2)[1] : trimmed
  const authority = withoutScheme.split(/[/?#]/, 1)[0] ?? ""
  const at = authority.lastIndexOf("@")
  const host = (at >= 0 ? authority.slice(at + 1) : authority).split(":", 1)[0] ?? ""
  return host.replace(/^www\./, "").replace(/^\.+|\.+$/g, "")
}
