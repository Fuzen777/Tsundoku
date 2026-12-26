import { describe, expect, it } from "vitest"
import { SETTINGS_PLACES, SETTINGS_SECTIONS } from "./navigation"
import {
  SETTINGS_SEARCH_INDEX,
  SETTINGS_TABS,
  VIEW_QUICK_SETTINGS,
  quickSettingsForView,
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

    expect(searchSettings("preferred hosts")[0]).toMatchObject({
      id: "preferred-hosts",
      tab: "downloads",
      sectionId: "settings-downloads",
      elementId: "settings-preferred-hosts",
    })

    const cleanupHits = searchSettings("empty folders")
    expect(cleanupHits[0]).toMatchObject({
      id: "clean-up-empty-folders",
      tab: "downloads",
      sectionId: "settings-downloads",
      elementId: "settings-clean-up-empty-folders",
    })

    expect(searchSettings("   ")).toEqual([])
    expect(searchSettings("nonexistent-xyz-option")).toEqual([])
  })

  it("defines quick-settings popovers for the 5 main views and omits size totals from Feeds", () => {
    const validSections = new Set(SETTINGS_SECTIONS.map((section) => section.id))
    const eligibleViews = ["queue", "pending", "torrents", "watched", "history"] as const

    for (const view of eligibleViews) {
      const config = quickSettingsForView(view)
      expect(config).toBe(VIEW_QUICK_SETTINGS[view])
      expect(config?.view).toBe(view)
      expect(validSections.has(config!.settingsSection)).toBe(true)
      expect(config!.controls.length).toBeGreaterThan(0)
      expect(new Set(config!.controls).size).toBe(config!.controls.length)
    }

    expect(quickSettingsForView("presets")).toBeNull()
    expect(quickSettingsForView("rules")).toBeNull()
    expect(quickSettingsForView("settings")).toBeNull()

    expect(VIEW_QUICK_SETTINGS.queue.controls).toContain("showSizeTotals")
    expect(VIEW_QUICK_SETTINGS.pending.controls).toContain("showSizeTotals")
    expect(VIEW_QUICK_SETTINGS.torrents.controls).toContain("showSizeTotals")
    expect(VIEW_QUICK_SETTINGS.watched.controls).not.toContain("showSizeTotals")
    expect(VIEW_QUICK_SETTINGS.history.controls).not.toContain("showSizeTotals")
  })
})
