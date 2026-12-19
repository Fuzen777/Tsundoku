export const SLOW_IPC_THRESHOLD_MS = 500
const MAX_UI_DETAIL_CHARS = 1800

const SENSITIVE_QUERY_KEYS = new Set([
  "token",
  "passkey",
  "key",
  "apikey",
  "api_key",
  "auth",
  "sig",
  "signature",
  "cookie",
  "cookies",
  "password",
  "secret",
  "access_token",
  "session",
  "sid",
  "phpsessid",
])

/** Formats a duration in milliseconds consistently with `debug_log::format_elapsed`. */
export function formatElapsedMs(ms: number): string {
  const safe = Math.max(0, ms)
  if (safe < 1000) return `${Math.round(safe)} ms`
  return `${(safe / 1000).toFixed(1)} s`
}

/** Redacts userinfo and sensitive query values in embedded URLs before logging UI diagnostics. */
export function sanitizeDiagnosticText(raw: string): string {
  const scrubbed = raw.replace(/https?:\/\/[^\s"'`<>)]+/g, (match) => {
    try {
      const parsed = new URL(match)
      if (parsed.username) parsed.username = "REDACTED"
      if (parsed.password) parsed.password = "REDACTED"
      for (const key of [...parsed.searchParams.keys()]) {
        if (SENSITIVE_QUERY_KEYS.has(key.toLowerCase())) {
          parsed.searchParams.set(key, "REDACTED")
        }
      }
      return parsed.toString()
    } catch {
      return match
    }
  })
  return scrubbed.length > MAX_UI_DETAIL_CHARS ? `${scrubbed.slice(0, MAX_UI_DETAIL_CHARS)}…` : scrubbed
}

/** Formats a slow IPC call trace line without exposing invocation arguments. */
export function formatSlowIpcMessage(command: string, elapsedMs: number, succeeded: boolean): string {
  const outcome = succeeded ? "completed" : "failed"
  return `Slow IPC ${command} (${outcome}) in ${formatElapsedMs(elapsedMs)}`
}

/** Formats a frontend uncaught error or React boundary failure for `Area::Ui`. */
export function formatUiError(kind: string, detail: unknown): string {
  const message =
    detail instanceof Error
      ? `${detail.name}: ${detail.message}${detail.stack ? `\n${detail.stack.split("\n").slice(0, 4).join("\n")}` : ""}`
      : typeof detail === "string"
        ? detail
        : String(detail)
  return `${kind}: ${sanitizeDiagnosticText(message)}`
}
