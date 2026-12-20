import { describe, expect, it } from "vitest"
import {
  BADGE_COLORS,
  UPDATE_BADGE,
  adoptedToast,
  deliverConfirmation,
  downloadToast,
  isOlderVersion,
  magnetToast,
  recordSentence,
  resolveActionBadge,
  sendLinkToast,
  streamToast,
} from "../browser-extension/confirmations.js"

describe("downloadToast", () => {
  it("reports taken downloads, browser-finished adoptions, and paused duplicates", () => {
    expect(
      downloadToast({ name: "video.mp4", answered: true, taken: true, duplicate: false, verdict: { take: true, match: true } }),
    ).toEqual({
      tone: "success",
      badge: "✓",
      title: "Taken by Tsundoku",
      detail: "video.mp4",
      target: "queue",
      kind: "browserTaken",
    })

    expect(
      downloadToast({
        name: "fast.zip",
        answered: true,
        taken: false,
        browserFinished: true,
        verdict: { take: true, match: true },
      }),
    ).toEqual({
      tone: "success",
      badge: "✓",
      title: "Taken by Tsundoku",
      detail: "fast.zip",
      target: "queue",
      kind: "browserTaken",
    })

    expect(
      downloadToast({ name: "repeat.mkv", answered: true, taken: true, duplicate: true, verdict: { take: true, match: true } }),
    ).toEqual({
      tone: "warning",
      badge: "!",
      title: "Already downloaded — sent to Pending",
      detail: "repeat.mkv",
      target: "pending",
      kind: "alreadyDownloaded",
      overlayOwnedByApp: true,
    })

    // Torrents added via the browser stay silent so Tsundoku's desktop notification is the single toast.
    expect(
      downloadToast({
        name: "arch.torrent",
        answered: true,
        taken: true,
        verdict: { take: true, match: true, torrent: true },
      }),
    ).toBeNull()
    expect(
      downloadToast({
        name: "download.php",
        answered: true,
        taken: true,
        isTorrent: true,
        verdict: { take: true, match: true },
      }),
    ).toBeNull()
  })

  it("reports failures and fallback mismatches while staying silent on Leave or Look answers", () => {
    expect(
      downloadToast({ name: "a.zip", answered: false, taken: false, verdict: { error: "noApp" } }),
    ).toEqual({
      tone: "error",
      badge: "!",
      title: "Tsundoku isn't running",
      detail: "Left to the browser",
      target: "queue",
      kind: "extensionNotice",
    })

    expect(
      downloadToast({ name: "a.zip", answered: false, taken: false, reason: "no answer in time" }),
    ).toEqual({
      tone: "error",
      badge: "!",
      title: "Left to the browser",
      detail: "no answer in time",
      target: "queue",
      kind: "extensionNotice",
    })

    expect(
      downloadToast({
        name: "page.zip",
        answered: true,
        taken: false,
        verdict: { take: true, match: false },
        reason: "HTML page",
      }),
    ).toEqual({
      tone: "warning",
      badge: "!",
      title: "Left to the browser",
      detail: "page.zip (HTML page)",
      target: "queue",
      kind: "extensionNotice",
    })

    expect(
      downloadToast({ name: "small.zip", answered: true, taken: false, verdict: { take: false, match: false } }),
    ).toBeNull()
    expect(
      downloadToast({
        name: "small.zip",
        answered: true,
        taken: false,
        verdict: { take: false, match: false, adopt: true },
      }),
    ).toBeNull()

    expect(
      downloadToast({
        name: "repeat-fast.zip",
        answered: true,
        taken: false,
        browserFinished: true,
        duplicate: true,
        verdict: { take: true, match: true },
      }),
    ).toEqual({
      tone: "warning",
      badge: "!",
      title: "Already downloaded — sent to Pending",
      detail: "repeat-fast.zip",
      target: "pending",
      kind: "alreadyDownloaded",
      overlayOwnedByApp: true,
    })

    expect(
      downloadToast({
        name: "picked.zip",
        answered: true,
        taken: false,
        pickedFolder: true,
        verdict: { take: true, match: true },
      }),
    ).toBeNull()

    expect(
      downloadToast({
        name: "cancelled.zip",
        answered: true,
        taken: false,
        userCancelled: true,
        verdict: { take: true, match: true },
      }),
    ).toBeNull()

    expect(
      downloadToast({
        name: "already-adopted.zip",
        answered: true,
        taken: false,
        alreadyAdopted: true,
        verdict: { take: true, match: true },
      }),
    ).toBeNull()
  })

  it("formats popup record sentences for adopted and late-resolved offers", () => {
    expect(recordSentence({ kind: "adopted", name: "pack.zip", duplicate: false })).toBe(
      "pack.zip: adopted by Tsundoku",
    )
    expect(recordSentence({ kind: "adopted", name: "pack.zip", duplicate: true })).toBe(
      "pack.zip: downloaded before (sent to Pending)",
    )
    expect(
      recordSentence({
        kind: "decision",
        name: "slow.zip",
        answered: true,
        taken: true,
        duplicate: false,
        ms: 4200,
      }),
    ).toBe("slow.zip: taken by Tsundoku (answered in 4200 ms)")
    expect(
      recordSentence({
        kind: "decision",
        name: "fast-slow.zip",
        answered: true,
        taken: false,
        browserFinished: true,
        match: true,
        ms: 4200,
      }),
    ).toBe("fast-slow.zip: adopted by Tsundoku (answered in 4200 ms)")
  })
})

describe("adoptedToast", () => {
  it("reports Adopted by Tsundoku and post-finish duplicates while silencing adopted torrents", () => {
    expect(adoptedToast({ name: "archive.zip", duplicate: false })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Adopted by Tsundoku",
      detail: "archive.zip",
      target: "queue",
      kind: "browserAdopted",
    })
    expect(adoptedToast({ name: "archive.zip", duplicate: true })).toEqual({
      tone: "warning",
      badge: "!",
      title: "Already downloaded — sent to Pending",
      detail: "archive.zip",
      target: "pending",
      kind: "alreadyDownloaded",
      overlayOwnedByApp: true,
    })
    expect(adoptedToast({ name: "release.torrent", duplicate: false, torrent: true })).toBeNull()
  })
})

describe("magnetToast", () => {
  it("silences handled magnets and reports unreachable app or silent declines", () => {
    expect(magnetToast({ name: "Release Pack", answered: true, handled: true })).toBeNull()

    expect(magnetToast({ name: "Release Pack", answered: false, handled: false, reply: { error: "noApp" } })).toEqual({
      tone: "error",
      badge: "!",
      title: "Tsundoku isn't running",
      detail: "Left to the browser",
      target: "torrents",
      kind: "extensionNotice",
    })

    expect(magnetToast({ name: "Release Pack", answered: true, handled: false })).toBeNull()
  })
})

describe("sendLinkToast", () => {
  it("silences Torrents success and covers Pending, Already in Tsundoku, Nothing to download, and errors", () => {
    expect(sendLinkToast({ name: "arch.torrent", ok: true, outcome: "torrents" })).toBeNull()
    expect(sendLinkToast({ name: "watch", ok: true, outcome: "pending" })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Sent to Pending",
      detail: "watch",
      target: "pending",
      kind: "addedToPending",
    })
    expect(sendLinkToast({ name: "watch", ok: true, outcome: "alreadyHere" })).toEqual({
      tone: "info",
      badge: "✓",
      title: "Already in Tsundoku",
      detail: "watch",
      target: "pending",
      kind: "extensionNotice",
    })
    expect(sendLinkToast({ name: "arch.torrent", ok: true, outcome: "alreadyHere", target: "torrents" })).toEqual({
      tone: "info",
      badge: "✓",
      title: "Already in Tsundoku",
      detail: "arch.torrent",
      target: "torrents",
      kind: "extensionNotice",
    })
    expect(sendLinkToast({ name: "page", ok: true, outcome: "none" })).toEqual({
      tone: "warning",
      badge: "!",
      title: "Nothing to download",
      detail: "page",
      target: "pending",
      kind: "nothingToAdd",
    })
    expect(sendLinkToast({ name: "page", ok: false, error: "noApp" })).toEqual({
      tone: "error",
      badge: "!",
      title: "Tsundoku isn't running",
      detail: "page",
      target: "pending",
      kind: "extensionNotice",
    })
    expect(Object.keys(BADGE_COLORS)).toEqual(["success", "info", "warning", "error"])
  })
})

describe("streamToast", () => {
  it("reports DRM unsupported, none detected, and delegates sent streams", () => {
    expect(streamToast({ name: "Movie", drm: true, drmSystem: "Widevine" })).toEqual({
      tone: "warning",
      badge: "!",
      title: "DRM protected (Widevine)",
      detail: "Movie",
      target: "pending",
      kind: "extensionNotice",
    })
    expect(streamToast({ noneDetected: true })).toEqual({
      tone: "warning",
      badge: "!",
      title: "No video stream detected yet",
      detail: "Start playing the video first, or use Send Page.",
      target: "pending",
      kind: "extensionNotice",
    })
    expect(streamToast({ name: "Clip", ok: true, outcome: "pending" })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Sent to Pending",
      detail: "Clip",
      target: "pending",
      kind: "addedToPending",
    })
  })
})

describe("deliverConfirmation", () => {
  it("routes to app overlay when enabled, skips app-owned duplicates, and falls back to page then badge", async () => {
    const taken = downloadToast({
      name: "video.mp4",
      answered: true,
      taken: true,
      verdict: { take: true, match: true },
    })
    const duplicate = downloadToast({
      name: "dup.zip",
      answered: true,
      taken: true,
      duplicate: true,
      verdict: { take: true, match: true },
    })

    const sentOverlay: unknown[] = []
    let pageCalls = 0
    let badgeCalls = 0

    expect(
      await deliverConfirmation(null, {
        confirmInPage: true,
        useAppOverlay: true,
        sendToAppOverlay: () => true,
        sendToPage: () => true,
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("skipped")

    expect(
      await deliverConfirmation(taken, {
        confirmInPage: false,
        useAppOverlay: true,
        sendToAppOverlay: () => true,
        sendToPage: () => true,
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("skipped")

    expect(
      await deliverConfirmation(taken, {
        confirmInPage: true,
        useAppOverlay: true,
        sendToAppOverlay: (payload) => {
          sentOverlay.push(payload)
          return true
        },
        sendToPage: () => {
          pageCalls += 1
          return true
        },
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("overlay")
    expect(sentOverlay).toEqual([
      {
        tone: "success",
        title: "Taken by Tsundoku",
        body: "video.mp4",
        target: "queue",
        kind: "browserTaken",
      },
    ])
    expect(pageCalls).toBe(0)
    expect(badgeCalls).toBe(0)

    // App-owned duplicates (AlreadyDownloaded) never send a competing card when overlay is active.
    expect(
      await deliverConfirmation(duplicate, {
        confirmInPage: true,
        useAppOverlay: true,
        sendToAppOverlay: () => {
          sentOverlay.push("should-not-send")
          return true
        },
        sendToPage: () => {
          pageCalls += 1
          return true
        },
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("appOwned")
    expect(sentOverlay).toHaveLength(1)
    expect(pageCalls).toBe(0)

    // Falls back to in-page toast when overlay is off or rejected.
    expect(
      await deliverConfirmation(taken, {
        confirmInPage: true,
        useAppOverlay: true,
        sendToAppOverlay: () => false,
        sendToPage: () => {
          pageCalls += 1
          return true
        },
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("page")
    expect(pageCalls).toBe(1)

    expect(
      await deliverConfirmation(duplicate, {
        confirmInPage: true,
        useAppOverlay: false,
        sendToAppOverlay: () => true,
        sendToPage: () => {
          pageCalls += 1
          return true
        },
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("page")
    expect(pageCalls).toBe(2)

    // Falls back to toolbar badge when page refuses/is restricted.
    expect(
      await deliverConfirmation(taken, {
        confirmInPage: true,
        useAppOverlay: false,
        sendToAppOverlay: () => false,
        sendToPage: () => false,
        flashBadge: () => {
          badgeCalls += 1
        },
      }),
    ).toBe("badge")
    expect(badgeCalls).toBe(1)
  })
})

describe("isOlderVersion", () => {
  it("compares semantic versions numerically and ignores missing inputs", () => {
    expect(isOlderVersion("0.5.4", "0.5.5")).toBe(true)
    expect(isOlderVersion("0.5.9", "0.5.10")).toBe(true)
    expect(isOlderVersion("0.5.5", "0.5.5")).toBe(false)
    expect(isOlderVersion("0.6.0", "0.5.9")).toBe(false)
    expect(isOlderVersion(null, "0.5.5")).toBe(false)
    expect(isOlderVersion("0.5.4", undefined)).toBe(false)
  })
})

describe("resolveActionBadge", () => {
  it("prioritizes flash over stream counts over persistent update indicator", () => {
    expect(
      resolveActionBadge({
        flash: { badge: "✓", tone: "success" },
        streamCount: 3,
        updateAvailable: true,
      }),
    ).toEqual({
      text: "✓",
      color: BADGE_COLORS.success,
      textColor: "#ffffff",
    })

    expect(resolveActionBadge({ streamCount: 2, updateAvailable: true })).toEqual({
      text: "2",
      color: BADGE_COLORS.info,
      textColor: "#ffffff",
    })

    expect(resolveActionBadge({ streamCount: 0, updateAvailable: true })).toEqual({
      text: UPDATE_BADGE.text,
      color: UPDATE_BADGE.color,
      textColor: UPDATE_BADGE.textColor,
    })

    expect(resolveActionBadge({ streamCount: 0, updateAvailable: false })).toEqual({
      text: "",
      color: null,
      textColor: null,
    })
  })
})
