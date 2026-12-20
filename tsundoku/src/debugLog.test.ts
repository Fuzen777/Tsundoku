import { describe, expect, it } from "vitest"
import {
  buildStandInDebugLogExport,
  DEFAULT_DEBUG_LOG_EXPORT_OPTIONS,
  formatElapsedMs,
  formatSlowIpcMessage,
  formatUiError,
  previewStandInDebugLogExport,
  sanitizeDiagnosticText,
  SLOW_IPC_THRESHOLD_MS,
} from "./debugLog"

describe("debugLog frontend helpers", () => {
  it("formats elapsed ms cleanly and uses the 500 ms slow-IPC threshold", () => {
    expect(SLOW_IPC_THRESHOLD_MS).toBe(500)
    expect(formatElapsedMs(480)).toBe("480 ms")
    expect(formatElapsedMs(1420)).toBe("1.4 s")
    expect(formatSlowIpcMessage("history_insights", 842, true)).toBe("Slow IPC history_insights (completed) in 842 ms")
    expect(formatSlowIpcMessage("fetch_preview", 1500, false)).toBe("Slow IPC fetch_preview (failed) in 1.5 s")
  })

  it("redacts sensitive URL credentials and tokens without stripping safe details", () => {
    const cleaned = sanitizeDiagnosticText(
      "Failed loading https://user:secretpass@example.com/feed?page=2&token=abc123&passkey=xyz",
    )
    expect(cleaned).not.toContain("secretpass")
    expect(cleaned).not.toContain("abc123")
    expect(cleaned).not.toContain("xyz")
    expect(cleaned).toContain("page=2")

    const errorLine = formatUiError("Unhandled promise rejection", new Error("boom at https://a.co/?auth=secret99"))
    expect(errorLine).toContain("Unhandled promise rejection: Error: boom")
    expect(errorLine).not.toContain("secret99")
  })

  it("uses expected defaults for the Debug Log Export modal", () => {
    expect(DEFAULT_DEBUG_LOG_EXPORT_OPTIONS).toEqual({
      range: "currentLog",
      includeSummary: true,
      privacy: {
        hidePaths: true,
        redactUrlsToDomain: true,
        hideTitlesAndCreators: false,
        hideBrowserProfiles: false,
        redactIpsAndProxies: true,
      },
    })
  })

  it("slices time ranges, always strips secrets, and toggles each privacy redaction", () => {
    const allOff = {
      hidePaths: false,
      redactUrlsToDomain: false,
      hideTitlesAndCreators: false,
      hideBrowserProfiles: false,
      redactIpsAndProxies: false,
    }

    const raw = buildStandInDebugLogExport({
      range: "allKeptLogs",
      includeSummary: false,
      privacy: allOff,
    })
    // Secrets are ALWAYS stripped even with all toggles off.
    expect(raw).not.toContain("live_bearer_secret_token_999")
    expect(raw).not.toContain("sid_secret_445566")
    expect(raw).not.toContain("supersecret")
    expect(raw).not.toContain("tok987")
    expect(raw).not.toContain("pk_secret_123")
    expect(raw).not.toContain("0123456789abcdef0123456789")
    // Optional values stay visible while their toggles are off.
    expect(raw).toContain("Favorite Live Set")
    expect(raw).toContain("ab12cd.default-release")
    expect(raw).toContain("198.51.100.42")
    expect(raw).toContain("C:\\Users\\You\\Videos")

    const allOn = previewStandInDebugLogExport({
      range: "allKeptLogs",
      includeSummary: true,
      privacy: {
        hidePaths: true,
        redactUrlsToDomain: true,
        hideTitlesAndCreators: true,
        hideBrowserProfiles: true,
        redactIpsAndProxies: true,
      },
    })
    expect(allOn.matchedEntries).toBe(6)
    expect(allOn.totalLines).toBeGreaterThan(20)
    expect(allOn.totalBytes).toBeGreaterThan(allOn.totalLines)
    expect(allOn.previewText).toContain("=== Tsundoku Debug Log Export ===")
    expect(allOn.previewText).not.toContain("Favorite Live Set")
    expect(allOn.previewText).not.toContain("@ChannelCreator")
    expect(allOn.previewText).not.toContain("ab12cd.default-release")
    expect(allOn.previewText).not.toContain("198.51.100.42")
    expect(allOn.previewText).not.toContain("2001:db8::42")
    expect(allOn.previewText).not.toContain("proxy.internal.net")
    expect(allOn.previewText).not.toContain("watch?v=dQw4w9WgXcQ")
    expect(allOn.previewText).not.toContain("<redacted><redacted>")
    expect(allOn.previewText).toContain("C:\\Users\\<user>\\<path>")

    const lastHour = previewStandInDebugLogExport({
      range: "lastHour",
      includeSummary: false,
      privacy: allOff,
    })
    expect(lastHour.matchedEntries).toBe(2)
    expect(lastHour.previewText).not.toContain("=== Tsundoku Debug Log Export ===")
    expect(lastHour.previewText).not.toContain("Tsundoku 0.2.227 started")
  })
})
