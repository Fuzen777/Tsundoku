import { describe, expect, it } from "vitest"
import type { VideoInfo } from "./bindings/VideoInfo"
import { planDestinationBatch, planRulePresetBatch } from "./queries"

function sampleVideo(videoId: string, overrides: Partial<VideoInfo> = {}): VideoInfo {
  return {
    site: "youtube",
    siteName: "youtube.com",
    videoId,
    url: `https://www.youtube.com/watch?v=${videoId}`,
    title: `Video ${videoId}`,
    uploader: "Creator",
    durationSeconds: 60,
    uploadDate: "2026-12-01",
    thumbnailUrl: null,
    bestHeight: 1080,
    post: null,
    files: null,
    ...overrides,
  }
}

describe("planDestinationBatch", () => {
  it("deduplicates repeated queries and leaves disabled items as null slots", () => {
    const videoA = sampleVideo("a")
    const videoB = sampleVideo("b")
    const plan = planDestinationBatch([
      { video: videoA, presetId: "best", enabled: true, ruleId: null },
      { video: videoB, presetId: "best", enabled: false, ruleId: null },
      { video: videoA, presetId: "best", enabled: true, ruleId: null },
      { video: videoB, presetId: "audio", enabled: true, ruleId: "rule-1" },
    ])

    expect(plan.uniqueQueries).toEqual([
      { video: videoA, presetId: "best", ruleId: null },
      { video: videoB, presetId: "audio", ruleId: "rule-1" },
    ])
    expect(plan.keys[0]).toBe(plan.keys[2])
    expect(plan.keys[1]).toBeNull()
    expect(plan.uniqueKeys).toHaveLength(2)
    expect(plan.batchKey).toContain(plan.uniqueKeys[0])
  })
})

describe("planRulePresetBatch", () => {
  it("skips posts and shared files while deduplicating eligible videos by video and ruleId", () => {
    const vid = sampleVideo("v1")
    const post = sampleVideo("p1", { post: { images: 2, videos: 0, others: 0 } })
    const shared = sampleVideo("f1", { files: { count: 3, bytes: 100 } })

    const plan = planRulePresetBatch([vid, post, shared, vid, vid], [null, null, null, null, "rule-2"])

    expect(plan.uniqueQueries).toEqual([
      { video: vid, ruleId: null },
      { video: vid, ruleId: "rule-2" },
    ])
    expect(plan.keys[0]).toBe(plan.keys[3])
    expect(plan.keys[1]).toBeNull()
    expect(plan.keys[2]).toBeNull()
    expect(plan.keys[4]).not.toBe(plan.keys[0])
  })
})
