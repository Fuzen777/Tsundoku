import { describe, expect, it } from "vitest"
import {
  BADGE_COLORS,
  UPDATE_BADGE,
  adoptedToast,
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
    })

    expect(
      downloadToast({ name: "repeat.mkv", answered: true, taken: true, duplicate: true, verdict: { take: true, match: true } }),
    ).toEqual({
      tone: "warning",
      badge: "!",
      title: "Already downloaded — sent to Pending",
      detail: "repeat.mkv",
    })
  })

  it("reports failures and fallback mismatches while staying silent on Leave or Look answers", () => {
    expect(
      downloadToast({ name: "a.zip", answered: false, taken: false, verdict: { error: "noApp" } }),
    ).toEqual({
      tone: "error",
      badge: "!",
      title: "Tsundoku isn't running",
      detail: "Left to the browser",
    })

    expect(
      downloadToast({ name: "a.zip", answered: false, taken: false, reason: "no answer in time" }),
    ).toEqual({
      tone: "error",
      badge: "!",
      title: "Left to the browser",
      detail: "no answer in time",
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
  it("reports Adopted by Tsundoku and post-finish duplicates", () => {
    expect(adoptedToast({ name: "archive.zip", duplicate: false })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Adopted by Tsundoku",
      detail: "archive.zip",
    })
    expect(adoptedToast({ name: "archive.zip", duplicate: true })).toEqual({
      tone: "warning",
      badge: "!",
      title: "Already downloaded — sent to Pending",
      detail: "archive.zip",
    })
  })
})

describe("magnetToast", () => {
  it("reports Sent to Torrents, unreachable app, and silent declines", () => {
    expect(magnetToast({ name: "Release Pack", answered: true, handled: true })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Sent to Torrents",
      detail: "Release Pack",
    })

    expect(magnetToast({ name: "Release Pack", answered: false, handled: false, reply: { error: "noApp" } })).toEqual({
      tone: "error",
      badge: "!",
      title: "Tsundoku isn't running",
      detail: "Left to the browser",
    })

    expect(magnetToast({ name: "Release Pack", answered: true, handled: false })).toBeNull()
  })
})

describe("sendLinkToast", () => {
  it("covers Torrents, Pending, Already in Tsundoku, Nothing to download, and errors", () => {
    expect(sendLinkToast({ name: "arch.torrent", ok: true, outcome: "torrents" })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Sent to Torrents",
      detail: "arch.torrent",
    })
    expect(sendLinkToast({ name: "watch", ok: true, outcome: "pending" })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Sent to Pending",
      detail: "watch",
    })
    expect(sendLinkToast({ name: "watch", ok: true, outcome: "alreadyHere" })).toEqual({
      tone: "info",
      badge: "✓",
      title: "Already in Tsundoku",
      detail: "watch",
    })
    expect(sendLinkToast({ name: "page", ok: true, outcome: "none" })).toEqual({
      tone: "warning",
      badge: "!",
      title: "Nothing to download",
      detail: "page",
    })
    expect(sendLinkToast({ name: "page", ok: false, error: "noApp" })).toEqual({
      tone: "error",
      badge: "!",
      title: "Tsundoku isn't running",
      detail: "page",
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
    })
    expect(streamToast({ noneDetected: true })).toEqual({
      tone: "warning",
      badge: "!",
      title: "No video stream detected yet",
      detail: "Start playing the video first, or use Send Page.",
    })
    expect(streamToast({ name: "Clip", ok: true, outcome: "pending" })).toEqual({
      tone: "success",
      badge: "✓",
      title: "Sent to Pending",
      detail: "Clip",
    })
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
