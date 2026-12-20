import { describe, expect, it } from "vitest"
import { adoptedToast, downloadToast, recordSentence } from "../browser-extension/confirmations.js"
import {
  ANSWER_MS,
  HOLD_MS,
  LATE_TAKE_MS,
  RECENT_HEADER_MS,
  REDIRECT_HOLD_MS,
  classifyBrowserDownload,
  createHeaderDownloadTracker,
  isExtensionInitiatedDownload,
  isSuccessNotification,
  runTwoPhaseHeaderTake,
  shouldSuppressAdoptedToast,
  upsertAdoptedRecord,
} from "../browser-extension/twoPhase.js"

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

describe("twoPhase constants", () => {
  it("uses short Phase 1 holds and generous Phase 2 / fallback windows", () => {
    expect(HOLD_MS).toBe(3000)
    expect(REDIRECT_HOLD_MS).toBe(6000)
    expect(LATE_TAKE_MS).toBe(30_000)
    expect(ANSWER_MS).toBe(30_000)
    expect(RECENT_HEADER_MS).toBeGreaterThanOrEqual(LATE_TAKE_MS)
  })
})

describe("runTwoPhaseHeaderTake", () => {
  it("1. Phase 1 fast take cancels immediately at headers and never enters Phase 2", async () => {
    const events: string[] = []
    const result = await runTwoPhaseHeaderTake({
      offer: { id: "fast-1" },
      holdMs: 80,
      verdictPromise: (async () => {
        await wait(10)
        return { take: true, match: true, reason: "the file" }
      })(),
      onPhase1Result: (verdict, cancelAtHeaders) => {
        events.push(`phase1:${cancelAtHeaders}:${verdict.reason}`)
      },
      onPhase2Take: async () => {
        events.push("phase2Take")
        return { cancelled: true }
      },
      onPhase2Settled: () => {
        events.push("phase2Settled")
      },
    })

    expect(result.phase).toBe(1)
    expect(result.cancelAtHeaders).toBe(true)
    await result.phase2
    expect(events).toEqual(["phase1:true:the file"])
  })

  it("2. Phase 2 late take releases headers quietly and cancels browser download when Tsundoku answers", async () => {
    const events: string[] = []
    const result = await runTwoPhaseHeaderTake({
      offer: { id: "slow-1" },
      holdMs: 25,
      verdictPromise: (async () => {
        await wait(70)
        return { take: true, match: true, reason: "the file" }
      })(),
      onPhase1Result: () => {
        events.push("phase1")
      },
      onPhase2Take: async () => {
        events.push("phase2Take")
        return { cancelled: true }
      },
      onPhase2Settled: (verdict, outcome) => {
        events.push(`phase2Settled:${outcome.cancelled}:${verdict.match}`)
      },
    })

    expect(result.phase).toBe(2)
    expect(result.cancelAtHeaders).toBe(false)
    // Quiet at the moment Phase 1 releases headers.
    expect(events).toEqual([])
    await result.phase2
    expect(events).toEqual(["phase2Take", "phase2Settled:true:true"])
  })

  it("3. handles downloads.onCreated millisecond race after verdict arrives", async () => {
    const tracker = createHeaderDownloadTracker()
    tracker.track("race-1")
    let capturedId: number | null = null

    const result = await runTwoPhaseHeaderTake({
      offer: { id: "race-1" },
      holdMs: 20,
      verdictPromise: (async () => {
        await wait(45)
        return { take: true, match: true, reason: "the file" }
      })(),
      onPhase1Result: () => undefined,
      onPhase2Take: async () => {
        const dl = await tracker.waitForDownload("race-1", 500)
        capturedId = dl?.downloadId ?? null
        return { cancelled: capturedId !== null }
      },
      onPhase2Settled: () => undefined,
    })

    expect(result.phase).toBe(2)
    // downloads.onCreated fires 25ms AFTER verdictPromise resolved.
    setTimeout(() => {
      tracker.noteCreated("race-1", { id: 912, state: "in_progress", filename: "C:\\Dl\\a.zip" })
    }, 65)

    await result.phase2
    expect(capturedId).toBe(912)
  })

  it("4. short-circuits Phase 2 quietly when the file was already adopted in the meantime", async () => {
    let takeCalled = false
    let settledOutcome: { alreadyAdopted?: boolean; cancelled?: boolean } | null = null

    const result = await runTwoPhaseHeaderTake({
      offer: { id: "adopted-first" },
      holdMs: 20,
      verdictPromise: (async () => {
        await wait(50)
        return { take: true, match: true, reason: "the file" }
      })(),
      isAlreadyAdopted: (id) => id === "adopted-first",
      onPhase1Result: () => undefined,
      onPhase2Take: async () => {
        takeCalled = true
        return { cancelled: true }
      },
      onPhase2Settled: (_verdict, outcome) => {
        settledOutcome = outcome
      },
    })

    await result.phase2
    expect(takeCalled).toBe(false)
    expect(settledOutcome).toEqual({ cancelled: false, alreadyAdopted: true })
  })
})

describe("classifyBrowserDownload", () => {
  it("5. classifies complete downloads for Adopt, USER_CANCELED, and picked folders cleanly", async () => {
    expect(
      await classifyBrowserDownload({ id: 7, state: "complete", filename: "C:\\Dl\\done.zip", fileSize: 1024 }),
    ).toEqual({
      action: "adopt",
      outcome: {
        cancelled: false,
        browserFinished: true,
        path: "C:\\Dl\\done.zip",
        bytes: 1024,
        downloadId: 7,
      },
    })

    expect(
      await classifyBrowserDownload({ id: 8, state: "interrupted", error: "USER_CANCELED" }),
    ).toEqual({
      action: "leave",
      outcome: { cancelled: false, userCancelled: true },
    })

    expect(
      await classifyBrowserDownload(
        { id: 9, state: "in_progress", filename: "D:\\Picked\\manual.zip" },
        { isPickedFolder: async (filePath) => filePath.startsWith("D:\\Picked\\") },
      ),
    ).toEqual({
      action: "leave",
      outcome: { cancelled: false, pickedFolder: true },
    })

    expect(
      await classifyBrowserDownload(
        { id: 10, state: "in_progress", filename: "C:\\Dl\\auto.zip" },
        { isPickedFolder: async () => false },
      ),
    ).toEqual({
      action: "cancel",
      outcome: { cancelled: true },
    })
  })
})

describe("toast suppression and popup records", () => {
  it("6. never suppresses Adopted by Tsundoku after an earlier warning or timeout toast", () => {
    const notifiedSuccessOffers = new Set<string>()

    const warningToast = downloadToast({
      name: "once.bin",
      answered: true,
      taken: false,
      verdict: { take: true, match: false },
      reason: "refused (410)",
    })
    if (isSuccessNotification(warningToast, { taken: false, duplicate: false, browserFinished: false, verdict: { take: true, match: false } })) {
      notifiedSuccessOffers.add("o-410")
    }
    expect(shouldSuppressAdoptedToast("o-410", notifiedSuccessOffers)).toBe(false)
    expect(adoptedToast({ name: "once.bin", duplicate: false })?.title).toBe("Adopted by Tsundoku")

    const errorToast = downloadToast({
      name: "slow.zip",
      answered: false,
      taken: false,
      reason: "no answer in time",
    })
    if (isSuccessNotification(errorToast, { taken: false })) {
      notifiedSuccessOffers.add("o-timeout")
    }
    expect(shouldSuppressAdoptedToast("o-timeout", notifiedSuccessOffers)).toBe(false)

    // Success toast DOES suppress a redundant Adopted toast for the same offer.
    const successToast = downloadToast({
      name: "taken.zip",
      answered: true,
      taken: true,
      verdict: { take: true, match: true },
    })
    if (isSuccessNotification(successToast, { taken: true, verdict: { take: true, match: true } })) {
      notifiedSuccessOffers.add("o-taken")
    }
    expect(shouldSuppressAdoptedToast("o-taken", notifiedSuccessOffers)).toBe(true)
  })

  it("7. updates existing popup records in place when a late adoption arrives", () => {
    const initial = [
      {
        at: 1000,
        kind: "decision",
        offerId: "o-1",
        name: "once.bin",
        answered: true,
        taken: false,
        match: false,
        reason: "refused (410)",
        ms: 420,
      },
    ]
    expect(recordSentence(initial[0])).toBe("once.bin: left to the browser (refused (410))")

    const updated = upsertAdoptedRecord(initial, {
      offerId: "o-1",
      name: "once.bin",
      duplicate: false,
      at: 2500,
    })
    expect(updated).toHaveLength(1)
    expect(recordSentence(updated[0])).toBe("once.bin: adopted by Tsundoku")

    const appended = upsertAdoptedRecord(updated, {
      offerId: "o-2",
      name: "dup.zip",
      duplicate: true,
      at: 3000,
    })
    expect(appended).toHaveLength(2)
    expect(recordSentence(appended[1])).toBe("dup.zip: downloaded before (sent to Pending)")
  })

  it("8. ignores downloads initiated by other browser extensions (byExtensionId)", async () => {
    expect(isExtensionInitiatedDownload({ byExtensionId: "pixiv-toolkit@example" })).toBe(true)
    expect(isExtensionInitiatedDownload({ byExtensionId: "  ext-id  " })).toBe(true)
    expect(isExtensionInitiatedDownload({ byExtensionId: "" })).toBe(false)
    expect(isExtensionInitiatedDownload({ byExtensionId: "   " })).toBe(false)
    expect(isExtensionInitiatedDownload({ byExtensionId: null })).toBe(false)
    expect(isExtensionInitiatedDownload({ byExtensionId: undefined })).toBe(false)
    expect(isExtensionInitiatedDownload({})).toBe(false)
    expect(isExtensionInitiatedDownload(null)).toBe(false)

    let pickedFolderCalled = false
    const result = await classifyBrowserDownload(
      { id: 42, state: "in_progress", filename: "C:\\Downloads\\manga.png", byExtensionId: "manga@example" },
      {
        isPickedFolder: () => {
          pickedFolderCalled = true
          return false
        },
      },
    )
    expect(pickedFolderCalled).toBe(false)
    expect(result).toEqual({ action: "leave", outcome: { cancelled: false, byExtension: true } })
  })
})
