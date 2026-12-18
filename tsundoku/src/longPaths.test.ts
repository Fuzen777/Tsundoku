import { describe, expect, it } from "vitest"
import type { LongPathsStatus } from "./bindings/LongPathsStatus"
import type { QueueItem } from "./bindings/QueueItem"
import {
  findPathTooLongQueueItem,
  isPathTooLongText,
  shouldShowFirstRunLongPathsOffer,
  shouldShowLongPathsOffer,
} from "./longPaths"

const disabledStatus: LongPathsStatus = {
  enabled: false,
  offerDismissed: false,
  fallbackCommand: 'Set-ItemProperty -Path "HKLM:\\SYSTEM\\CurrentControlSet\\Control\\FileSystem" -Name "LongPathsEnabled" -Value 1 -Type DWord',
}

describe("Windows Long Paths helpers", () => {
  it("recognizes Windows and Python path-too-long messages", () => {
    expect(isPathTooLongText("The filename or extension is too long. (os error 206)")).toBe(true)
    expect(isPathTooLongText("ERROR: [Errno 36] File name too long")).toBe(true)
    expect(isPathTooLongText("WinError 206 while saving file")).toBe(true)
    expect(isPathTooLongText("HTTP 404 Not Found")).toBe(false)
  })

  it("finds failed queue items caused by long-path limits", () => {
    const failedLongPath = {
      id: 1,
      state: "failed",
      video: { title: "Long Post" },
      error: { kind: "folder", path: "C:\\VeryLong", detail: "The filename or extension is too long. (os error 206)" },
    } as QueueItem
    const failedNetwork = {
      id: 2,
      state: "failed",
      video: { title: "Timeout" },
      error: { kind: "noFile" },
    } as QueueItem
    expect(findPathTooLongQueueItem([failedNetwork])).toBeNull()
    expect(findPathTooLongQueueItem([failedNetwork, failedLongPath])?.id).toBe(1)
  })

  it("respects enabled state, persistent dismissal, and session dismissal", () => {
    expect(shouldShowLongPathsOffer(disabledStatus, true, false)).toBe(true)
    expect(shouldShowLongPathsOffer(disabledStatus, false, false)).toBe(false)
    expect(shouldShowLongPathsOffer(disabledStatus, true, true)).toBe(false)
    expect(shouldShowLongPathsOffer({ ...disabledStatus, enabled: true }, true, false)).toBe(false)
    expect(shouldShowLongPathsOffer({ ...disabledStatus, offerDismissed: true }, true, false)).toBe(false)

    expect(shouldShowFirstRunLongPathsOffer(disabledStatus)).toBe(true)
    expect(shouldShowFirstRunLongPathsOffer({ ...disabledStatus, enabled: true })).toBe(false)
    expect(shouldShowFirstRunLongPathsOffer({ ...disabledStatus, offerDismissed: true })).toBe(false)
  })
})
