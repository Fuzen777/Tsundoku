import { describe, expect, it } from "vitest"
import { SETTINGS_PLACES, SETTINGS_SECTIONS } from "./navigation"
import {
  SETTINGS_SEARCH_INDEX,
  SETTINGS_TABS,
  searchSettings,
  sectionForSettingsPlace,
  sectionsForSettingsTab,
  tabForSettingsPlace,
} from "./settingsCatalog"

describe("settingsCatalog", () => {
  it("maps every Settings section and control deep link to one of the 7 tabs", () => {
    expect(SETTINGS_TABS.map((tab) => tab.id)).toEqual([
      "general",
      "browserCapture",
      "accounts",
      "downloads",
      "torrents",
      "advanced",
      "info",
    ])

    const seenSections = SETTINGS_TABS.flatMap((tab) => sectionsForSettingsTab(tab.id).map((section) => section.id))
    expect(new Set(seenSections)).toEqual(new Set(SETTINGS_SECTIONS.map((section) => section.id)))
    expect(seenSections).toHaveLength(SETTINGS_SECTIONS.length)

    for (const section of SETTINGS_SECTIONS) {
      expect(tabForSettingsPlace(section.id)).toBe(section.tab)
      expect(sectionForSettingsPlace(section.id)).toBe(section.id)
    }

    for (const controlId of Object.values(SETTINGS_PLACES)) {
      expect(tabForSettingsPlace(controlId)).toBe("browserCapture")
      expect(sectionForSettingsPlace(controlId)).toBe("settings-adding")
    }
  })

  it("ensures every section appears in search results", () => {
    const indexedSections = new Set(SETTINGS_SEARCH_INDEX.map((entry) => entry.sectionId))
    for (const section of SETTINGS_SECTIONS) {
      expect(indexedSections.has(section.id)).toBe(true)
    }
  })

  it("finds and ranks cross-tab search hits and marks expandable Torrent groups", () => {
    const proxyHits = searchSettings("proxy")
    expect(proxyHits[0]).toMatchObject({
      tab: "torrents",
      sectionId: "settings-torrents-advanced",
      expandTorrentGroup: "proxy",
      elementId: "settings-proxy-host",
    })

    const micaHits = searchSettings("mica")
    expect(micaHits[0]).toMatchObject({ tab: "general", sectionId: "settings-appearance" })

    const barHits = searchSettings("progress bar")
    expect(barHits[0]).toMatchObject({
      id: "progress-bar-height",
      tab: "general",
      sectionId: "settings-appearance",
    })

    const pixivHits = searchSettings("pixiv")
    expect(pixivHits.some((hit) => hit.tab === "accounts" && hit.sectionId === "settings-sign-ins")).toBe(true)

    const virtualizeHits = searchSettings("virtualize")
    expect(virtualizeHits[0]).toMatchObject({
      tab: "advanced",
      sectionId: "settings-performance",
      elementId: "virtualize-above",
    })

    const feedsHits = searchSettings("feeds")
    expect(feedsHits.some((hit) => hit.tab === "downloads" && hit.sectionId === "settings-watched")).toBe(true)

    const exeHits = searchSettings("executables")
    expect(exeHits[0]).toMatchObject({
      tab: "general",
      sectionId: "settings-interface",
      elementId: "settings-double-click-preview",
    })

    expect(searchSettings("   ")).toEqual([])
    expect(searchSettings("nonexistent-xyz-option")).toEqual([])
  })
})
