import { describe, expect, it } from "vitest"
import type { DiscoveredCookieSource } from "./bindings/DiscoveredCookieSource"
import {
  DEFAULT_CONTAINER_STORE_ID,
  browserDisplayName,
  containerColorDotClass,
  cookieSourceKey,
  findDiscoveredCookieSource,
  formatCookieAttributionLabel,
  formatCookieSourceLabel,
  formatCookieSourceOption,
  groupDiscoveredCookieSources,
  normalizeContainerId,
  normalizeCookieSource,
  normalizeSiteCookieKey,
  parseCookieSourceKey,
  sameCookieSource,
  shouldCloseOnScroll,
} from "./cookieSources"

const DISCOVERED: DiscoveredCookieSource[] = [
  {
    source: { browser: "zen", profile: "abc.Default (release)", container: DEFAULT_CONTAINER_STORE_ID },
    profileName: "Default (release)",
    containerName: "No Container",
    containerColor: null,
    isDefaultProfile: true,
  },
  {
    source: { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-7" },
    profileName: "Default (release)",
    containerName: "R-18",
    containerColor: "pink",
    isDefaultProfile: true,
  },
  {
    source: { browser: "chrome", profile: "Profile 1" },
    profileName: "Work",
    containerName: null,
    containerColor: null,
    isDefaultProfile: false,
  },
]

describe("cookieSources", () => {
  it("normalizes container IDs and drops empty or Chromium containers", () => {
    expect(normalizeContainerId(null)).toBeNull()
    expect(normalizeContainerId(" firefox-container-02 ")).toBe("firefox-container-2")
    expect(normalizeContainerId("firefox-container-0")).toBeNull()

    expect(normalizeCookieSource(null)).toBeNull()
    expect(normalizeCookieSource({ browser: "automatic" })).toBeNull()
    expect(
      normalizeCookieSource({ browser: "zen", profile: " work ", container: "firefox-container-07" }),
    ).toEqual({
      browser: "zen",
      profile: "work",
      container: "firefox-container-7",
    })
    expect(
      normalizeCookieSource({ browser: "chrome", profile: "Default", container: "firefox-container-2" }),
    ).toEqual({
      browser: "chrome",
      profile: "Default",
    })
  })

  it("compares and round-trips keys losslessly", () => {
    const zenR18 = DISCOVERED[1].source
    const key = cookieSourceKey(zenR18)
    expect(parseCookieSourceKey(key)).toEqual(zenR18)
    expect(parseCookieSourceKey("")).toBeNull()
    expect(cookieSourceKey({ browser: "automatic" })).toBe("")
    expect(
      sameCookieSource(
        { browser: "zen", profile: "abc.Default (release)", container: "firefox-container-07" },
        zenR18,
      ),
    ).toBe(true)
    expect(sameCookieSource(zenR18, DISCOVERED[2].source)).toBe(false)
  })

  it("formats full labels, grouped options, and attribution", () => {
    expect(formatCookieSourceLabel(DISCOVERED[1].source, DISCOVERED)).toBe("Zen · Default (release) · R-18")
    expect(formatCookieSourceLabel(DISCOVERED[2].source, DISCOVERED)).toBe("Chrome · Work")
    expect(formatCookieSourceLabel({ container: "firefox-container-9" }, [])).toBe("Container 9")
    expect(formatCookieSourceOption(DISCOVERED[1])).toBe("Default (release) · R-18")
    expect(formatCookieSourceOption(DISCOVERED[2])).toBe("Work")

    expect(
      formatCookieAttributionLabel(
        {
          source: DISCOVERED[1].source,
          profileName: "Default (release)",
          containerName: "R-18",
          containerColor: "pink",
        },
        DISCOVERED,
      ),
    ).toBe("Zen · Default (release) · R-18")

    expect(findDiscoveredCookieSource({ browser: "zen", profile: "ABC.default (release)", container: "firefox-container-7" }, DISCOVERED))
      .toEqual(DISCOVERED[1])

    const groups = groupDiscoveredCookieSources(DISCOVERED)
    expect(groups.map((group) => [group.label, group.items.length])).toEqual([
      ["Zen", 2],
      ["Chrome", 1],
    ])
  })

  it("normalizes site domain keys and resolves container dot classes", () => {
    expect(normalizeSiteCookieKey("https://www.X.com/i/likes")).toBe("x.com")
    expect(containerColorDotClass("pink")).toBe("bg-pink-500")
    expect(containerColorDotClass(null)).toBeNull()
  })

  it("formats and groups built-in Tsundoku site sign-ins as Cookie Sources", () => {
    const builtIn: DiscoveredCookieSource = {
      source: { browser: "tsundoku", profile: "exhentai.org" },
      profileName: "Main EH (exhentai.org)",
      containerName: null,
      containerColor: null,
      isDefaultProfile: false,
    }
    expect(browserDisplayName("tsundoku")).toBe("Tsundoku Sign-In")
    expect(formatCookieSourceLabel(builtIn.source, [builtIn])).toBe("Tsundoku Sign-In · Main EH (exhentai.org)")
    expect(
      formatCookieAttributionLabel(
        {
          source: builtIn.source,
          profileName: builtIn.profileName,
          containerName: null,
          containerColor: null,
        },
        [builtIn],
      ),
    ).toBe("Tsundoku Sign-In · Main EH (exhentai.org)")

    const groups = groupDiscoveredCookieSources([builtIn, ...DISCOVERED])
    expect(groups.map((group) => [group.label, group.items.length])).toEqual([
      ["Tsundoku Sign-In", 1],
      ["Zen", 2],
      ["Chrome", 1],
    ])
  })

  it("ignores scroll events originating inside the open cookie source listbox", () => {
    const insideNode = {} as Node
    const outsideNode = {} as Node
    const panel: Pick<Node, "contains"> = {
      contains: (node) => node === panel || node === insideNode,
    }
    expect(shouldCloseOnScroll(panel, panel as unknown as EventTarget)).toBe(false)
    expect(shouldCloseOnScroll(panel, insideNode as unknown as EventTarget)).toBe(false)
    expect(shouldCloseOnScroll(panel, outsideNode as unknown as EventTarget)).toBe(true)
    expect(shouldCloseOnScroll(null, insideNode as unknown as EventTarget)).toBe(true)
    expect(shouldCloseOnScroll(panel, null)).toBe(true)
  })
})
