import { describe, expect, it } from "vitest"
import type { RuleCondition } from "../../bindings/RuleCondition"
import {
  canPickPreset,
  capturedGroups,
  copyOfRule,
  describeConditions,
  describeManualConditions,
  describeOverrideSummary,
  fieldSuggestions,
  withRemovedTypes,
  looksForTags,
  mindsCase,
  newCondition,
  newRule,
  operatorsFor,
  shownFolder,
  shownOverrideFolder,
  sizeParts,
  sizeValue,
  takesTagList,
  withOperator,
} from "./ruleLabels"

const matches = (value: string): RuleCondition => ({
  field: "title",
  operator: "matches",
  value,
  caseSensitive: false,
  join: "all",
})

describe("capturedGroups", () => {
  it("counts the groups of the first pattern that has any", () => {
    expect(capturedGroups([matches("episode"), matches(String.raw`^\[(.+?)\] episode (\d+)`)])).toBe(2)
    expect(
      capturedGroups([{ field: "title", operator: "doesNotMatch", value: "(a)", caseSensitive: false, join: "all" }]),
    ).toBe(0)
    expect(
      capturedGroups([{ field: "title", operator: "contains", value: "(a)", caseSensitive: false, join: "all" }]),
    ).toBe(0)
  })

  it("stops at nine, and counts a pattern JavaScript can't read as one group", () => {
    expect(capturedGroups([matches("(a)".repeat(12))])).toBe(9)
    expect(capturedGroups([matches("(?P<show>.+)")])).toBe(1)
  })
})

describe("describeConditions", () => {
  const condition = (
    field: RuleCondition["field"],
    value: string,
    join: RuleCondition["join"] = "all",
  ): RuleCondition => ({
    field,
    operator: field === "title" ? "contains" : "is",
    value,
    caseSensitive: false,
    join,
  })

  it("quotes a pattern, even for the site", () => {
    expect(describeConditions([{ ...condition("site", "^x$"), operator: "matches" }], [])).toBe(
      "When the site matches “^x$”",
    )
  })

  it("says when a condition matches case", () => {
    const title = { ...condition("title", "Zoo"), caseSensitive: true }
    expect(describeConditions([title], [])).toBe("When the title contains “Zoo” (matching case)")
    expect(describeConditions([{ ...title, field: "kind", operator: "is", value: "videos" }], [])).toBe(
      "When it's Videos",
    )
    expect(describeConditions([{ ...title, field: "kind", operator: "is", value: "custom-9" }], [])).toBe(
      "When it's Removed Type",
    )
  })

  it("joins each condition with its own AND or OR", () => {
    expect(
      describeConditions([condition("site", "X"), condition("site", "Bluesky", "any"), condition("title", "cat")], []),
    ).toBe("When the site is X OR the site is Bluesky AND the title contains “cat”")
  })

  it("names a manual rule's conditions without When, and nothing without any", () => {
    expect(describeManualConditions([matches(String.raw`(RJ\d+)`), condition("site", "DLsite", "any")], [])).toBe(
      String.raw`Conditions: the title matches “(RJ\d+)” OR the site is DLsite`,
    )
    expect(describeManualConditions([], [])).toBeNull()
  })
})

describe("Tags conditions", () => {
  const tags = (operator: RuleCondition["operator"], value: string): RuleCondition => ({
    field: "tags",
    operator,
    value,
    caseSensitive: false,
    join: "all",
  })

  it("says what a Tags condition looks for", () => {
    expect(describeConditions([tags("is", "cats")], [])).toBe("When it has the tag “cats”")
    expect(describeConditions([tags("is", "cats\ndogs")], [])).toBe("When it has one of the tags “cats”, “dogs”")
    expect(describeConditions([tags("isNot", "cats\ndogs")], [])).toBe("When it has none of the tags “cats”, “dogs”")
    expect(describeConditions([tags("isNot", "cats")], [])).toBe("When it doesn't have the tag “cats”")
    expect(describeConditions([tags("doesNotContain", "cat")], [])).toBe("When no tag contains “cat”")
  })

  it("turns a list of tags into a pattern and back when the comparison changes", () => {
    expect(withOperator(tags("is", "cats\ndogs"), "contains").value).toBe("cats\ndogs")
    expect(withOperator(tags("is", "cats\ndogs"), "matches").value).toBe("cats")
    expect(withOperator(tags("matches", " ^cat "), "isNot").value).toBe("^cat")
  })

  it("offers {tag} only when a condition looks for tags", () => {
    expect(looksForTags([tags("is", "cats")])).toBe(true)
    expect(looksForTags([tags("matches", "^c")])).toBe(true)
    expect(looksForTags([tags("isNot", "cats"), tags("doesNotMatch", "^c")])).toBe(false)
    expect(looksForTags([matches("(a)")])).toBe(false)
  })
})

describe("newRule", () => {
  it("starts a manual rule with a pattern on the title, to fill its placeholders", () => {
    expect(newRule(true)).toMatchObject({ manual: true, conditions: [{ field: "title", operator: "matches" }] })
    expect(newRule()).toMatchObject({ manual: false, conditions: [{ field: "site", operator: "is" }] })
  })
})

describe("shownFolder", () => {
  it("puts a folder that isn't a full path inside the download folder", () => {
    expect(shownFolder("{site}", "C:\\Downloads\\Tsundoku\\")).toBe("C:\\Downloads\\Tsundoku\\{site}")
    expect(shownFolder("\\Saved", "C:\\Downloads\\Tsundoku")).toBe("C:\\Downloads\\Tsundoku\\Saved")
  })

  it("keeps full paths as they are", () => {
    expect(shownFolder("D:\\Hydrus\\{site}", "C:\\Downloads\\Tsundoku")).toBe("D:\\Hydrus\\{site}")
    expect(shownFolder("\\\\nas\\media", "C:\\Downloads\\Tsundoku")).toBe("\\\\nas\\media")
  })
})

describe("a torrent's rules", () => {
  const tracker = (operator: RuleCondition["operator"], value: string): RuleCondition => ({
    field: "tracker",
    operator,
    value,
    caseSensitive: false,
    join: "all",
  })

  it("say a Tracker condition looks at each of its trackers", () => {
    expect(describeConditions([tracker("is", "torrent.ubuntu.com")], [])).toBe(
      "When a tracker is “torrent.ubuntu.com”",
    )
    expect(describeConditions([tracker("doesNotContain", "private")], [])).toBe(
      "When no tracker contains “private”",
    )
  })

  it("name the Torrent source", () => {
    expect(
      describeConditions([{ ...tracker("is", "torrent"), field: "source" }, tracker("matches", "^udp")], []),
    ).toBe("When it comes from a torrent AND a tracker matches “^udp”")
  })
})

describe("Size conditions", () => {
  const size = (operator: RuleCondition["operator"], value: string): RuleCondition => ({
    field: "size",
    operator,
    value,
    caseSensitive: true,
    join: "all",
  })

  it("start as Is Over in GB, and offer only Is Over and Is Under", () => {
    expect(newCondition("size", "")).toMatchObject({ operator: "over", value: "GB" })
    expect(operatorsFor("size")).toEqual(["over", "under"])
  })

  it("split a size into its number and unit, and join them back", () => {
    expect(sizeParts("30 GB")).toEqual({ amount: "30", unit: "GB" })
    expect(sizeParts("1,5tb")).toEqual({ amount: "1,5", unit: "TB" })
    expect(sizeParts("GB")).toEqual({ amount: "", unit: "GB" })
    expect(sizeParts("12")).toEqual({ amount: "12", unit: "GB" })
    expect(sizeValue("30", "TB")).toBe("30 TB")
    expect(sizeValue(" 1.5x ", "MB")).toBe("1.5 MB")
    expect(sizeValue("", "MB")).toBe("MB")
  })

  it("say what a Size condition compares, without matching case", () => {
    expect(describeConditions([size("over", "30 GB")], [])).toBe("When the size is over 30 GB")
    expect(describeConditions([{ ...size("is", "torrent"), field: "source" }, size("under", "1,5 TB")], [])).toBe(
      "When it comes from a torrent AND the size is under 1,5 TB",
    )
    expect(mindsCase(size("over", "1 GB"))).toBe(false)
  })

  it("keep a rule checking the size from picking the preset", () => {
    expect(canPickPreset([size("over", "1 GB")])).toBe(false)
    expect(canPickPreset([], [{ conditions: [size("over", "1 GB")], folder: "Large" }])).toBe(false)
  })

  it("resolves conditional Save In paths relative to base Save In and summarizes branches", () => {
    expect(shownOverrideFolder("Images", String.raw`D:\Artists\natgeo`, String.raw`C:\Downloads`)).toBe(
      String.raw`D:\Artists\natgeo\Images`,
    )
    expect(shownOverrideFolder("Images", "", String.raw`C:\Downloads`)).toBe(String.raw`C:\Downloads\Images`)
    expect(shownOverrideFolder(String.raw`E:\Absolute`, String.raw`D:\Artists`, String.raw`C:\Downloads`)).toBe(
      String.raw`E:\Absolute`,
    )
    expect(
      describeOverrideSummary(
        { conditions: [{ field: "kind", operator: "is", value: "images", caseSensitive: false, join: "all" }], folder: "Images" },
        String.raw`D:\Artists\natgeo`,
        String.raw`C:\Downloads`,
        [],
      ),
    ).toEqual({
      condition: "it's Images",
      folder: String.raw`D:\Artists\natgeo\Images`,
    })
    const cloned = copyOfRule({
      id: "rule-1",
      name: "Test",
      enabled: true,
      manual: false,
      conditions: [],
      folder: "Base",
      folderOverrides: [{ conditions: [size("over", "1 GB")], folder: "Big" }],
      fileName: "",
      missingValues: "standIn",
      presetId: null,
      downloadRightAway: null,
      unpack: null,
    })
    cloned.folderOverrides![0].folder = "Changed"
    expect(cloned.id).toBe("")
  })
})

describe("conditions with several values", () => {
  const listed = (field: RuleCondition["field"], operator: RuleCondition["operator"], value: string): RuleCondition => ({
    field,
    operator,
    value,
    caseSensitive: false,
    join: "all",
  })
  const presets = [
    { id: "best-video", name: "Best Video" },
    { id: "audio-mp3", name: "Audio MP3" },
  ] as unknown as Parameters<typeof describeConditions>[1]

  it("take a list for every comparison but a pattern's and a size's", () => {
    expect(takesTagList({ field: "site", operator: "is" })).toBe(true)
    expect(takesTagList({ field: "title", operator: "doesNotContain" })).toBe(true)
    expect(takesTagList({ field: "kind", operator: "isNot" })).toBe(true)
    expect(takesTagList({ field: "title", operator: "matches" })).toBe(false)
    expect(takesTagList({ field: "size", operator: "over" })).toBe(false)
  })

  it("read as alternatives", () => {
    expect(describeConditions([listed("site", "is", "X\nBluesky\nTumblr")], [])).toBe(
      "When the site is X, Bluesky or Tumblr",
    )
    expect(describeConditions([listed("title", "doesNotContain", "cat\ndog")], [])).toBe(
      "When the title doesn't contain “cat” or “dog”",
    )
    expect(describeConditions([listed("kind", "isNot", "videos\naudio")], [])).toBe("When it isn't Videos or Audio")
    expect(describeConditions([listed("source", "isNot", "post\nfileHost")], [])).toBe(
      "When it doesn't come from a post or a file host",
    )
    expect(describeConditions([listed("preset", "is", "best-video\naudio-mp3")], presets)).toBe(
      "When the preset is Best Video or Audio MP3",
    )
    expect(describeConditions([listed("tracker", "contains", "ubuntu\nopentrackr")], [])).toBe(
      "When a tracker contains “ubuntu” or “opentrackr”",
    )
    expect(describeConditions([listed("site", "is", "YouTube")], [])).toBe("When the site is YouTube")
  })

  it("offer the history's sites before every supported one, each once, and each kind and preset", () => {
    const known = { sites: ["YouTube", "MEGA"], uploaders: ["jawed"], titles: ["Ubuntu"], trackers: ["torrent.ubuntu.com"] }
    expect(fieldSuggestions("site", known, ["youtube", "vimeo"], []).map((choice) => choice.value)).toEqual([
      "YouTube",
      "MEGA",
      "vimeo",
    ])
    expect(fieldSuggestions("tracker", known, [], [])).toEqual([
      { value: "torrent.ubuntu.com", label: "torrent.ubuntu.com" },
    ])
    expect(fieldSuggestions("kind", undefined, [], []).map((choice) => choice.label)).toEqual([
      "Videos",
      "Images",
      "Audio",
      "Archives",
      "Disc Images",
      "Documents",
      "Programs",
      "Subtitles",
      "Mixed",
      "Other",
    ])
    expect(fieldSuggestions("source", undefined, [], []).map((choice) => choice.value)).toEqual([
      "media",
      "post",
      "fileHost",
      "browser",
      "torrent",
    ])
    expect(
      withRemovedTypes(fieldSuggestions("kind", undefined, [], []), { ...newCondition("kind", ""), value: "custom-9\nvideos" }).at(-1),
    ).toEqual({ value: "custom-9", label: "Removed Type" })
    expect(fieldSuggestions("preset", undefined, [], presets)).toEqual([
      { value: "best-video", label: "Best Video" },
      { value: "audio-mp3", label: "Audio MP3" },
    ])
    expect(fieldSuggestions("link", known, [], [])).toEqual([])
    expect(fieldSuggestions("page", known, [], [])).toEqual([])
    expect(
      describeConditions(
        [listed("source", "is", "browser"), listed("page", "contains", "/post/"), listed("size", "under", "5 MB")],
        [],
      ),
    ).toBe("When it comes from the browser AND the page contains “/post/” AND the size is under 5 MB")
  })
})
