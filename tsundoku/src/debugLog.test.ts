import { describe, expect, it } from "vitest"
import {
  formatElapsedMs,
  formatSlowIpcMessage,
  formatUiError,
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
})
