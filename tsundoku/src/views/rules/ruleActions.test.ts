import { describe, expect, it } from "vitest"
import type { Preset } from "../../bindings/Preset"
import { canPickPreset, copyOfRule, describeActions, movedRule, newRule, ruleLabel } from "./ruleLabels"

const audioMp3 = { id: "audio-mp3", name: "Audio MP3" } as Preset

describe("describeActions", () => {
  it("names the preset and Download Right Away", () => {
    const rule = { ...newRule(), presetId: "audio-mp3", downloadRightAway: true }
    expect(describeActions(rule, [audioMp3])).toEqual(["Starts as Audio MP3", "Downloads right away"])
    expect(describeActions({ ...rule, presetId: null, downloadRightAway: false }, [audioMp3])).toEqual([
      "Waits to be started",
    ])
  })

  it("quotes the file name", () => {
    expect(describeActions({ ...newRule(), fileName: " {post} {number} " }, [audioMp3])).toEqual([
      "Names files “{post} {number}”",
    ])
  })

  it("says when it leaves out placeholders without a value", () => {
    const rule = { ...newRule(), folder: "{site}\\{account}", missingValues: "leaveOut" as const }
    expect(describeActions(rule, [audioMp3])).toEqual(["Leaves out placeholders without a value"])
    expect(describeActions({ ...rule, folder: "", presetId: "audio-mp3" }, [audioMp3])).toEqual(["Starts as Audio MP3"])
  })

  it("says whether and where archives are unpacked", () => {
    expect(describeActions({ ...newRule(), unpack: "inPlace" }, [audioMp3])).toEqual(["Unpacks archives: In Place"])
    expect(describeActions({ ...newRule(), unpack: "archiveFolder" }, [audioMp3])).toEqual([
      "Unpacks archives: In a Folder Named After the Archive",
    ])
    expect(describeActions({ ...newRule(), unpack: "off" }, [audioMp3])).toEqual(["Leaves archives packed"])
  })

  it("describes remote archive inspection overrides", () => {
    expect(describeActions({ ...newRule(), inspectRemoteZip: true }, [audioMp3])).toEqual([
      "Inspects remote archive contents",
    ])
    expect(describeActions({ ...newRule(), inspectRemoteZip: false }, [audioMp3])).toEqual([
      "Downloads remote archive whole",
    ])
    expect(describeActions({ ...newRule(), inspectRemoteZip: undefined }, [audioMp3])).toEqual([])
  })

  it("says whether torrents seed, nothing while it leaves that to the others", () => {
    expect(describeActions({ ...newRule(), seed: false }, [audioMp3])).toEqual(["Doesn't seed torrents"])
    expect(describeActions({ ...newRule(), seed: true }, [audioMp3])).toEqual(["Seeds torrents"])
    expect(describeActions({ ...newRule(), seed: undefined }, [audioMp3])).toEqual([])
  })

  it("names the torrent folder, nothing while it's empty", () => {
    expect(describeActions({ ...newRule(), torrentFolder: "E:\\Torrents" }, [audioMp3])).toEqual([
      "Keeps torrents in “E:\\Torrents”",
    ])
    expect(describeActions({ ...newRule(), torrentFolder: "  " }, [audioMp3])).toEqual([])
  })

  it("says whether browser downloads are taken, adopted, or left, nothing when unset", () => {
    expect(describeActions({ ...newRule(), takeBrowser: "take" }, [audioMp3])).toEqual(["Takes browser downloads"])
    expect(describeActions({ ...newRule(), takeBrowser: "adopt" }, [audioMp3])).toEqual([
      "Adopts browser downloads once finished",
    ])
    expect(describeActions({ ...newRule(), takeBrowser: "leave" }, [audioMp3])).toEqual([
      "Leaves browser downloads to the browser",
    ])
    expect(describeActions({ ...newRule(), takeBrowser: undefined }, [audioMp3])).toEqual([])
  })

  it("describes cookie source overrides with discovered labels or fallbacks", () => {
    expect(
      describeActions(
        {
          ...newRule(),
          cookiesFrom: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
        },
        [audioMp3],
        [
          {
            source: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
            profileName: "Default (release)",
            containerName: "R-18",
            containerColor: "pink",
            isDefaultProfile: true,
          },
        ],
      ),
    ).toEqual(["Cookies from Zen · Default (release) · R-18"])
  })

  it("says nothing for a rule that only picks a folder", () => {
    expect(describeActions({ ...newRule(), folder: "D:\\Music" }, [audioMp3])).toEqual([])
  })

  it("says the default is used when the preset was deleted", () => {
    const rule = { ...newRule(), presetId: "custom-9" }
    expect(describeActions(rule, [audioMp3])).toEqual([
      "Starts with the default preset, since the one it picked was deleted",
    ])
  })
})

describe("canPickPreset", () => {
  it("refuses conditions on the kind or the preset", () => {
    expect(
      canPickPreset([{ field: "site", operator: "is", value: "SoundCloud", caseSensitive: false, join: "all" }]),
    ).toBe(true)
    expect(canPickPreset([{ field: "kind", operator: "is", value: "audio", caseSensitive: false, join: "all" }])).toBe(
      false,
    )
    expect(
      canPickPreset([{ field: "preset", operator: "isNot", value: "best-video", caseSensitive: false, join: "all" }]),
    ).toBe(false)
  })
})

describe("copyOfRule", () => {
  it("keeps everything but the ID, with conditions of its own", () => {
    const rule = { ...newRule(), id: "rule-3", folder: "{site}", presetId: "audio-mp3", enabled: false }
    const copy = copyOfRule(rule)
    expect(copy).toEqual({ ...rule, id: "" })
    expect(copy.conditions[0]).not.toBe(rule.conditions[0])
  })
})

describe("movedRule", () => {
  const rules = ["a", "b", "c", "d"].map((id) => ({ ...newRule(), id }))
  const ids = (list: readonly { id: string }[] | null) => list?.map((rule) => rule.id).join("")

  it("moves a rule before another, up or down, or to the end", () => {
    expect(ids(movedRule(rules, 3, 1))).toBe("adbc")
    expect(ids(movedRule(rules, 1, 3))).toBe("acbd")
    expect(ids(movedRule(rules, 0, 4))).toBe("bcda")
  })

  it("says when the rule stays where it is", () => {
    expect(movedRule(rules, 2, 2)).toBeNull()
    expect(movedRule(rules, 2, 3)).toBeNull()
  })
})

describe("ruleLabel", () => {
  it("names a rule by its name, else by its number", () => {
    const rules = [
      { ...newRule(), name: "  " },
      { ...newRule(), name: " Nat Geo " },
    ]
    expect(ruleLabel(rules, 1)).toBe("Rule 1")
    expect(ruleLabel(rules, 2)).toBe("Nat Geo")
    expect(ruleLabel(undefined, 3)).toBe("Rule 3")
  })
})
