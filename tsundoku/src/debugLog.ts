import type { DebugLogExportOptions } from "./bindings/DebugLogExportOptions"
import type { DebugLogExportPreview } from "./bindings/DebugLogExportPreview"

export const SLOW_IPC_THRESHOLD_MS = 500
const MAX_UI_DETAIL_CHARS = 1800

export const DEFAULT_DEBUG_LOG_EXPORT_OPTIONS: DebugLogExportOptions = {
  range: "currentLog",
  includeSummary: true,
  privacy: {
    hidePaths: true,
    redactUrlsToDomain: true,
    hideTitlesAndCreators: false,
    hideBrowserProfiles: false,
    redactIpsAndProxies: true,
  },
}

const STAND_IN_SUMMARY_HEADER = [
  "=== Tsundoku Debug Log Export ===",
  "App: Tsundoku 0.2.228 (installed)",
  "OS: Windows 11 Pro 24H2 (build 26100.4061)",
  "Debug Log: Advanced (Verbose: On)",
  "Windows Long Paths: On",
  "Tools:",
  "  yt-dlp: 2026.12.10 (channel: stable)",
  "  gallery-dl: 1.30.0",
  "  ffmpeg: 7.1",
  "  Deno: 2.1.4",
  "  libtorrent: 2.0.11",
  "Settings:",
  "  Downloads at Once: 3, Per Site: 1, Speed Limit: None",
  "  Watch Clipboard: On, Download Right Away: Off, Browser Hand-Over: On",
  "  Torrents at Once: 2, DHT: On, Require Encryption: Off, Proxy: Configured",
  "  Cookies Mode: Automatic",
  "=================================",
].join("\n")

interface StandInLogEntry {
  bucket: "older" | "current" | "last24h" | "lastHour"
  text: string
}

const STAND_IN_LOG_ENTRIES: readonly StandInLogEntry[] = [
  {
    bucket: "older",
    text: "2026-12-06 11:04:10.120  App       Tsundoku 0.2.227 started on Windows 11 Pro 24H2 (build 26100.4061)",
  },
  {
    bucket: "current",
    text: '2026-12-11 20:14:32.418  Browser   Probe Zen (ab12cd.default-release): signed in via container "Work" firefox-container-4\n                                   Cookies for x.com: Zen (ab12cd.default-release) in 42 ms',
  },
  {
    bucket: "last24h",
    text: '2026-12-12 09:22:08.504  Tool      yt-dlp started: --cookies-from-browser zen:ab12cd.default-release::Work --proxy socks5://user:pass@proxy.internal.net:1080 --video-password supersecret https://www.youtube.com/watch?v=dQw4w9WgXcQ&token=tok987\n                                   Authorization: Bearer live_bearer_secret_token_999',
  },
  {
    bucket: "last24h",
    text: "2026-12-12 09:22:14.812  Downloads #41 video on YouTube, dQw4w9WgXcQ “Favorite Live Set” by @ChannelCreator saved to C:\\Users\\You\\Videos\\Favorite Live Set.mp4",
  },
  {
    bucket: "lastHour",
    text: "2026-12-12 13:45:01.209  Torrents  #12 tracker https://tracker.example.org/announce/0123456789abcdef0123456789 peer 198.51.100.42:51413 (v6 [2001:db8::42]:51413) libtorrent 2.0.11\n                                   Cookie: session=sid_secret_445566",
  },
  {
    bucket: "lastHour",
    text: "2026-12-12 13:52:48.771  Web       GET https://example.com/api/v2/items/998877?passkey=pk_secret_123: 429 Too Many Requests after 1.2 s",
  },
]

function redactStandInSecrets(raw: string): string {
  return raw
    .replace(/(Authorization:\s*)([^\r\n]+)/gi, "$1<redacted>")
    .replace(/(Cookie:\s*)([^\r\n]+)/gi, "$1<redacted>")
    .replace(/(--video-password\s+)(\S+)/gi, "$1<redacted>")
    .replace(/(https?:\/\/)([^/@\s]+)@/gi, "$1<redacted>@")
    .replace(/([?&](?:token|passkey|api_key|apikey|auth|secret|session)=)([^&\s:]+)/gi, "$1<redacted>")
    .replace(/(\/(?:announce|scrape|passkey)\/)[A-Za-z0-9]{16,}/gi, "$1<redacted>")
}

/** Browser stand-in implementation matching the Rust export/redaction contract for UI previews and Vitest. */
export function buildStandInDebugLogExport(options: DebugLogExportOptions): string {
  const allowedBuckets = new Set<StandInLogEntry["bucket"]>(
    options.range === "lastHour"
      ? ["lastHour"]
      : options.range === "last24Hours"
        ? ["last24h", "lastHour"]
        : options.range === "currentLog"
          ? ["current", "last24h", "lastHour"]
          : ["older", "current", "last24h", "lastHour"],
  )

  let body = STAND_IN_LOG_ENTRIES.filter((entry) => allowedBuckets.has(entry.bucket))
    .map((entry) => entry.text)
    .join("\n")

  body = redactStandInSecrets(body)

  if (options.privacy.hideBrowserProfiles) {
    body = body
      .replace(/(--cookies-from-browser\s+)([a-z0-9]+):([^:\s]+)(::\S+)?/gi, (_, flag, browser, _profile, container) => {
        return `${flag}${browser}:<profile>${container ? "::<container>" : ""}`
      })
      .replace(/(Probe\s+[A-Za-z0-9 ]+?\s*\()([^)\r\n]+)(\)\s*:)/gi, "$1<profile>$3")
      .replace(/(Cookies for\s+[^\s:]+\s*:\s*[A-Za-z0-9 ]+?\s*\()([^)\r\n]+)(\))/gi, "$1<profile>$3")
      .replace(/(container\s+)"[^"]+"/gi, '$1"<container>"')
      .replace(/\bfirefox-container-\d+\b/gi, "<container>")
  }

  if (options.privacy.hideTitlesAndCreators) {
    body = body
      .replace(/\u201c[^\u201d\r\n]+\u201d/g, "\u201c<title>\u201d")
      .replace(/(^|[\s(["'])@[A-Za-z0-9_.-]{2,32}/g, "$1@<creator>")
      .replace(/([\\/])[^\\/\r\n:"'*?<>|]+\.(mp4|mkv|webm|jpg|png|zip)\b/gi, "$1<filename>.$2")
  }

  if (options.privacy.redactUrlsToDomain) {
    body = body.replace(/https?:\/\/(?:<redacted>|<filename>|<title>|<creator>|[^\s"'<>)\]])+/gi, (match) => {
      const trimmed = match.replace(/[,.;:)"']+$/, "")
      const suffix = match.slice(trimmed.length)
      try {
        const parsed = new URL(trimmed)
        const hasExtra = parsed.pathname !== "/" || parsed.search.length > 0 || parsed.hash.length > 0
        return `${parsed.protocol}//${parsed.host}/${hasExtra ? "<redacted>" : ""}${suffix}`
      } catch {
        return match
      }
    })
  }

  if (options.privacy.redactIpsAndProxies) {
    body = body
      .replace(/(--proxy\s+)(\S+)/gi, "$1<proxy>")
      .replace(/\[(2001:db8::42)\](?::\d+)?/gi, "[<ip>]")
      .replace(/\b\d{1,3}(?:\.\d{1,3}){3}(?::\d{1,5})?\b/g, (ip, offset, whole: string) => {
        const before = whole.slice(0, offset).toLowerCase()
        const after = whole.slice(offset + ip.length)
        if (before.endsWith("build ") || after.startsWith(".")) return ip
        return "<ip>"
      })
  }

  if (options.privacy.hidePaths) {
    body = body.replace(/C:\\Users\\[^\\\s]+\\[^\r\n]+/gi, "C:\\Users\\<user>\\<path>")
  }

  if (!options.includeSummary) return body
  return body ? `${STAND_IN_SUMMARY_HEADER}\n\n${body}` : STAND_IN_SUMMARY_HEADER
}

/** Browser stand-in preview matching `DebugLogExportPreview`. */
export function previewStandInDebugLogExport(options: DebugLogExportOptions): DebugLogExportPreview {
  const full = buildStandInDebugLogExport(options)
  const totalLines = full ? full.split("\n").length : 0
  const totalBytes = new TextEncoder().encode(full).byteLength
  const allowedBuckets = new Set<StandInLogEntry["bucket"]>(
    options.range === "lastHour"
      ? ["lastHour"]
      : options.range === "last24Hours"
        ? ["last24h", "lastHour"]
        : options.range === "currentLog"
          ? ["current", "last24h", "lastHour"]
          : ["older", "current", "last24h", "lastHour"],
  )
  const matchedEntries = STAND_IN_LOG_ENTRIES.filter((entry) => allowedBuckets.has(entry.bucket)).length
  return {
    previewText: full,
    truncated: false,
    totalLines,
    totalBytes,
    matchedEntries,
    suggestedName: "tsundoku-debug-log-2026-12-12",
  }
}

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
