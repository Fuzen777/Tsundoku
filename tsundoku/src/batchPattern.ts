export const BATCH_CONFIRM_OVER = 300
export const BATCH_MAX_LINKS = 5000
export const BATCH_PREVIEW_HEAD = 10

export type BatchPatternError =
  | { kind: "empty" }
  | { kind: "unclosedBracket"; char: "[" | "{" }
  | { kind: "invalidRange"; token: string }
  | { kind: "invalidStep"; token: string }
  | { kind: "emptyBrace"; token: string }
  | { kind: "invalidUrl" }
  | { kind: "tooMany"; count: number; max: number }

export type BatchPatternPreviewResult =
  | { ok: true; total: number; head: string[]; tail: string | null }
  | { ok: false; error: BatchPatternError }

export type BatchPatternExpandResult =
  | { ok: true; urls: string[]; total: number }
  | { ok: false; error: BatchPatternError }

type PatternToken = { kind: "literal"; value: string } | { kind: "choice"; values: string[] }

function parseStep(rawStep: string | undefined, fullToken: string): { ok: true; step: number } | { ok: false; error: BatchPatternError } {
  if (rawStep === undefined) return { ok: true, step: 1 }
  if (!/^\d+$/.test(rawStep)) return { ok: false, error: { kind: "invalidStep", token: fullToken } }
  const step = Number.parseInt(rawStep, 10)
  if (!Number.isSafeInteger(step) || step < 1) return { ok: false, error: { kind: "invalidStep", token: fullToken } }
  return { ok: true, step }
}

function parseBracketToken(inner: string): { ok: true; values: string[] } | { ok: false; error: BatchPatternError } {
  const fullToken = `[${inner}]`
  const colonIndex = inner.indexOf(":")
  const rangePart = colonIndex >= 0 ? inner.slice(0, colonIndex) : inner
  const stepPart = colonIndex >= 0 ? inner.slice(colonIndex + 1) : undefined

  const stepResult = parseStep(stepPart, fullToken)
  if (!stepResult.ok) return stepResult
  const { step } = stepResult

  const dashIndex = rangePart.indexOf("-")
  if (dashIndex <= 0 || dashIndex === rangePart.length - 1 || rangePart.indexOf("-", dashIndex + 1) >= 0) {
    return { ok: false, error: { kind: "invalidRange", token: fullToken } }
  }
  const startStr = rangePart.slice(0, dashIndex)
  const endStr = rangePart.slice(dashIndex + 1)

  if (/^\d+$/.test(startStr) && /^\d+$/.test(endStr)) {
    const start = Number.parseInt(startStr, 10)
    const end = Number.parseInt(endStr, 10)
    if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end)) {
      return { ok: false, error: { kind: "invalidRange", token: fullToken } }
    }
    const padWidth =
      startStr.length > 1 && startStr.startsWith("0")
        ? startStr.length
        : endStr.length > 1 && endStr.startsWith("0")
          ? endStr.length
          : 0
    const count = Math.floor(Math.abs(end - start) / step) + 1
    if (count > BATCH_MAX_LINKS) {
      return { ok: false, error: { kind: "tooMany", count, max: BATCH_MAX_LINKS } }
    }
    const values: string[] = []
    const dir = start <= end ? 1 : -1
    for (let current = start; dir > 0 ? current <= end : current >= end; current += dir * step) {
      values.push(padWidth > 0 ? String(current).padStart(padWidth, "0") : String(current))
    }
    return { ok: true, values }
  }

  const isLowerPair = /^[a-z]$/.test(startStr) && /^[a-z]$/.test(endStr)
  const isUpperPair = /^[A-Z]$/.test(startStr) && /^[A-Z]$/.test(endStr)
  if (isLowerPair || isUpperPair) {
    const startCode = startStr.charCodeAt(0)
    const endCode = endStr.charCodeAt(0)
    const dir = startCode <= endCode ? 1 : -1
    const values: string[] = []
    for (let code = startCode; dir > 0 ? code <= endCode : code >= endCode; code += dir * step) {
      values.push(String.fromCharCode(code))
    }
    return { ok: true, values }
  }

  return { ok: false, error: { kind: "invalidRange", token: fullToken } }
}

function parseBraceToken(inner: string): { ok: true; values: string[] } | { ok: false; error: BatchPatternError } {
  const fullToken = `{${inner}}`
  const parts = inner.split(",")
  if (parts.length === 0 || inner.trim().length === 0 || parts.some((part) => part.length === 0)) {
    return { ok: false, error: { kind: "emptyBrace", token: fullToken } }
  }
  return { ok: true, values: parts }
}

function parseTokens(template: string): { ok: true; tokens: PatternToken[]; total: number } | { ok: false; error: BatchPatternError } {
  const trimmed = template.trim()
  if (!trimmed) return { ok: false, error: { kind: "empty" } }

  const tokens: PatternToken[] = []
  let literal = ""
  let i = 0

  const flushLiteral = () => {
    if (literal.length > 0) {
      tokens.push({ kind: "literal", value: literal })
      literal = ""
    }
  }

  while (i < trimmed.length) {
    const ch = trimmed[i]
    if (ch === "[" || ch === "{") {
      const closeChar = ch === "[" ? "]" : "}"
      const closeIndex = trimmed.indexOf(closeChar, i + 1)
      if (closeIndex < 0) {
        return { ok: false, error: { kind: "unclosedBracket", char: ch } }
      }
      flushLiteral()
      const inner = trimmed.slice(i + 1, closeIndex)
      const parsed = ch === "[" ? parseBracketToken(inner) : parseBraceToken(inner)
      if (!parsed.ok) return parsed
      tokens.push({ kind: "choice", values: parsed.values })
      i = closeIndex + 1
      continue
    }
    literal += ch
    i += 1
  }
  flushLiteral()

  let total = 1
  let overflow = false
  for (const token of tokens) {
    if (token.kind !== "choice") continue
    if (overflow) continue
    const next = total * token.values.length
    if (!Number.isSafeInteger(next) || next > BATCH_MAX_LINKS) {
      total = Math.min(Number.MAX_SAFE_INTEGER, next)
      overflow = true
    } else {
      total = next
    }
  }

  if (overflow) {
    return { ok: false, error: { kind: "tooMany", count: total, max: BATCH_MAX_LINKS } }
  }

  return { ok: true, tokens, total }
}

function buildAtIndex(tokens: readonly PatternToken[], index: number): string {
  const choiceCount = tokens.reduce((sum, token) => sum + (token.kind === "choice" ? 1 : 0), 0)
  const picked = new Array<number>(choiceCount)
  let remaining = index
  let pos = choiceCount - 1
  for (let t = tokens.length - 1; t >= 0; t--) {
    const token = tokens[t]
    if (token.kind !== "choice") continue
    const len = token.values.length
    picked[pos] = remaining % len
    remaining = Math.floor(remaining / len)
    pos -= 1
  }

  let out = ""
  let choiceIndex = 0
  for (const token of tokens) {
    if (token.kind === "literal") {
      out += token.value
    } else {
      out += token.values[picked[choiceIndex]]
      choiceIndex += 1
    }
  }
  return out
}

function isValidHttpUrl(value: string): boolean {
  if (!/^https?:\/\//i.test(value)) return false
  try {
    const parsed = new URL(value)
    return parsed.protocol === "http:" || parsed.protocol === "https:"
  } catch {
    return false
  }
}

/** Validates a pattern and builds an O(1) preview (first 10 URLs + last URL + total count). */
export function previewBatchPattern(template: string): BatchPatternPreviewResult {
  const parsed = parseTokens(template)
  if (!parsed.ok) return parsed

  const { tokens, total } = parsed
  const first = buildAtIndex(tokens, 0)
  if (!isValidHttpUrl(first)) {
    return { ok: false, error: { kind: "invalidUrl" } }
  }

  const headCount = Math.min(total, BATCH_PREVIEW_HEAD)
  const head: string[] = []
  for (let idx = 0; idx < headCount; idx++) {
    head.push(buildAtIndex(tokens, idx))
  }
  const tail = total > BATCH_PREVIEW_HEAD ? buildAtIndex(tokens, total - 1) : null
  return { ok: true, total, head, tail }
}

/** Expands a validated URL pattern into all URLs in deterministic Cartesian order. */
export function expandBatchPattern(template: string): BatchPatternExpandResult {
  const parsed = parseTokens(template)
  if (!parsed.ok) return parsed

  const { tokens, total } = parsed
  const first = buildAtIndex(tokens, 0)
  if (!isValidHttpUrl(first)) {
    return { ok: false, error: { kind: "invalidUrl" } }
  }

  const urls: string[] = []
  for (let idx = 0; idx < total; idx++) {
    urls.push(buildAtIndex(tokens, idx))
  }
  return { ok: true, urls, total }
}
