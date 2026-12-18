import type { PendingLink } from "./bindings/PendingLink"
import type { RuleCondition } from "./bindings/RuleCondition"
import type { SkipRule } from "./bindings/SkipRule"
import type { SkipRules } from "./bindings/SkipRules"

export type SkipOperator = "contains" | "is" | "matches"
export type SkipCandidateKind = "host" | "rootDomain" | "hostPath" | "exact"

export interface SkipPatternCandidate {
  kind: SkipCandidateKind
  value: string
  operator: SkipOperator
}

export interface SkipRuleTargets {
  skipClipboard: boolean
  leaveBrowser: boolean
}

const TWO_PART_SUFFIXES = new Set([
  "co.uk",
  "org.uk",
  "ac.uk",
  "gov.uk",
  "com.au",
  "net.au",
  "org.au",
  "co.jp",
  "ne.jp",
  "or.jp",
  "com.br",
  "co.kr",
  "co.nz",
  "com.mx",
  "com.tw",
  "com.hk",
  "com.sg",
  "co.in",
  "com.cn",
  "co.za",
])

/** Pre-selects `Leave to Browser` for direct browser downloads and `Skip from Clipboard` for clipboard/pasted links. */
export function defaultSkipTargets(link: PendingLink): SkipRuleTargets {
  if (link.preview?.video.direct != null) {
    return { skipClipboard: false, leaveBrowser: true }
  }
  return { skipClipboard: true, leaveBrowser: false }
}

function isIpOrLocal(hostname: string): boolean {
  if (!hostname || hostname === "localhost") return true
  if (hostname.startsWith("[") || hostname.includes(":")) return true
  return /^\d{1,3}(\.\d{1,3}){3}$/.test(hostname)
}

/** Extracts the registrable root domain when the host has a subdomain (`store.steampowered.com` -> `steampowered.com`),
 * or `null` when it is already a root domain, `localhost`, or an IP address. */
export function rootDomainOf(hostname: string): string | null {
  const clean = hostname.trim().toLowerCase().replace(/\.+$/, "")
  if (isIpOrLocal(clean)) return null
  const labels = clean.split(".").filter(Boolean)
  if (labels.length <= 2) return null
  const tail2 = labels.slice(-2).join(".")
  const neededLabels = TWO_PART_SUFFIXES.has(tail2) ? 3 : 2
  if (labels.length <= neededLabels) return null
  return labels.slice(-neededLabels).join(".")
}

/** Builds ordered quick-pick pattern candidates from a URL: Host (default), Root Domain, Host + Path, Exact Link. */
export function skipPatternCandidates(rawUrl: string): SkipPatternCandidate[] {
  const trimmed = rawUrl.trim()
  const candidates: SkipPatternCandidate[] = []
  const seen = new Set<string>()
  const push = (candidate: SkipPatternCandidate) => {
    const value = candidate.value.trim()
    if (!value) return
    const key = `${candidate.operator}\0${value.toLowerCase()}`
    if (seen.has(key)) return
    seen.add(key)
    candidates.push({ ...candidate, value })
  }

  let parsed: URL | null = null
  try {
    const url = new URL(trimmed)
    if (url.protocol === "http:" || url.protocol === "https:") {
      parsed = url
    }
  } catch {
    parsed = null
  }

  if (parsed) {
    const host = parsed.hostname.replace(/^www\./i, "").toLowerCase()
    if (host) {
      push({ kind: "host", value: host, operator: "contains" })
      const root = rootDomainOf(host)
      if (root) {
        push({ kind: "rootDomain", value: root, operator: "contains" })
      }
      const segments = parsed.pathname.split("/").filter(Boolean)
      if (segments.length >= 2) {
        push({ kind: "hostPath", value: `${host}/${segments[0]}/`, operator: "contains" })
      } else if (segments.length === 1 && (parsed.search || parsed.hash)) {
        push({ kind: "hostPath", value: `${host}/${segments[0]}`, operator: "contains" })
      }
    }
  }

  push({ kind: "exact", value: trimmed, operator: "is" })
  return candidates
}

/** Validates an editable skip pattern against `operator`. */
export function validateSkipPattern(operator: SkipOperator, value: string): "empty" | "invalidRegex" | null {
  const trimmed = value.trim()
  if (!trimmed) return "empty"
  if (operator === "matches") {
    try {
      new RegExp(trimmed, "i")
    } catch {
      return "invalidRegex"
    }
  }
  return null
}

/** Case-insensitive match preview mirroring Rust `RuleCondition` evaluation on `RuleField::Link`. */
export function matchesSkipPattern(url: string, operator: SkipOperator, value: string): boolean {
  const trimmed = value.trim()
  if (!trimmed) return false
  if (operator === "contains") {
    return url.toLowerCase().includes(trimmed.toLowerCase())
  }
  if (operator === "is") {
    return url.trim().toLowerCase() === trimmed.toLowerCase()
  }
  try {
    return new RegExp(trimmed, "i").test(url)
  } catch {
    return false
  }
}

/** Returns unique non-empty URLs carried by a Pending item (`link.link` and resolved `preview.video.url`). */
export function pendingLinkUrls(link: PendingLink): string[] {
  const urls: string[] = []
  for (const candidate of [link.link, link.preview?.video.url]) {
    const trimmed = candidate?.trim()
    if (trimmed && !urls.includes(trimmed)) urls.push(trimmed)
  }
  return urls
}

/** Finds all Pending items whose link (raw or resolved) matches `(operator, value)`. */
export function matchingPendingLinks(
  links: readonly PendingLink[],
  operator: SkipOperator,
  value: string,
): PendingLink[] {
  if (validateSkipPattern(operator, value) !== null) return []
  return links.filter((link) => pendingLinkUrls(link).some((url) => matchesSkipPattern(url, operator, value)))
}

/**
 * Merges `rawValue` into `rule` (`RuleField::Link`), deduplicating into an existing matching trailing OR-group
 * list condition for `contains`/`is` or an exact `matches` regex condition, otherwise appending an OR condition, and
 * ensuring `rule.enabled` is turned on.
 */
export function mergeIntoSkipRule(rule: SkipRule, operator: SkipOperator, rawValue: string): SkipRule {
  const trimmed = rawValue.trim()
  if (!trimmed) return { ...rule, enabled: true }

  const conditions = rule.conditions.map((condition) => ({ ...condition }))
  let lastGroupStart = 0
  for (let index = conditions.length - 1; index >= 0; index -= 1) {
    if (conditions[index].join === "all") {
      lastGroupStart = index
      break
    }
  }

  if (operator === "contains" || operator === "is") {
    const existingIndex = conditions.findIndex(
      (condition, index) =>
        index >= lastGroupStart &&
        condition.field === "link" &&
        condition.operator === operator &&
        !condition.caseSensitive,
    )
    if (existingIndex >= 0) {
      const existing = conditions[existingIndex]
      const lines = existing.value
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean)
      if (!lines.some((line) => line.toLowerCase() === trimmed.toLowerCase())) {
        conditions[existingIndex] = {
          ...existing,
          value: [...lines, trimmed].join("\n"),
        }
      }
      return { enabled: true, conditions }
    }
  } else {
    const hasDuplicate = conditions.some(
      (condition, index) =>
        index >= lastGroupStart &&
        condition.field === "link" &&
        condition.operator === "matches" &&
        !condition.caseSensitive &&
        condition.value.trim() === trimmed,
    )
    if (hasDuplicate) return { enabled: true, conditions }
  }

  const nextCondition: RuleCondition = {
    field: "link",
    operator,
    value: trimmed,
    caseSensitive: false,
    join: conditions.length === 0 ? "all" : "any",
  }
  conditions.push(nextCondition)
  return { enabled: true, conditions }
}

/** Applies `mergeIntoSkipRule` to whichever target skip rules (`skipClipboard`, `leaveBrowser`) are ticked. */
export function mergeSkipRules(
  current: SkipRules,
  targets: SkipRuleTargets,
  operator: SkipOperator,
  value: string,
): SkipRules {
  return {
    skipClipboard: targets.skipClipboard ? mergeIntoSkipRule(current.skipClipboard, operator, value) : current.skipClipboard,
    leaveBrowser: targets.leaveBrowser ? mergeIntoSkipRule(current.leaveBrowser, operator, value) : current.leaveBrowser,
  }
}
