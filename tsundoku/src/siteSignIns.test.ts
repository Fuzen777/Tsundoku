import { describe, expect, it } from "vitest"
import { describeSiteSignInError, isDistinctLabel, siteSignInTarget } from "./siteSignIns"
import { strings } from "./strings"

describe("siteSignIns", () => {
  it("resolves 1-click sign-in targets from preview/download errors and links", () => {
    expect(
      siteSignInTarget(
        { kind: "signInRequired", detail: "Sign in to view this gallery", site: null, cookies: "notSignedIn" },
        "https://exhentai.org/g/12345/abcdef/",
      ),
    ).toEqual({
      site: "exhentai.org",
      displayName: "exhentai.org",
      loginUrl: "https://exhentai.org/",
    })

    expect(
      siteSignInTarget(
        {
          kind: "ytDlp",
          error: { kind: "signInRequired", detail: "login required", site: "Instagram", cookies: "off" },
        },
        "https://www.instagram.com/p/abc/",
      ),
    ).toEqual({
      site: "instagram.com",
      displayName: "Instagram",
      loginUrl: "https://instagram.com/",
    })

    expect(
      siteSignInTarget({ kind: "signInRequired", detail: "login required", site: "X", cookies: "notSignedIn" }),
    ).toEqual({
      site: "x.com",
      displayName: "X",
      loginUrl: "https://x.com/",
    })

    expect(siteSignInTarget({ kind: "unavailable", detail: "gone" }, "https://exhentai.org/g/1/2/")).toBeNull()
  })

  it("formats site sign-in errors and label distinctness", () => {
    expect(describeSiteSignInError({ kind: "noCookies" })).toEqual({
      message: strings.settings.signIns.siteErrors.noCookies,
    })
    expect(describeSiteSignInError({ kind: "invalidCookieFile", detail: "bad line 3" })).toEqual({
      message: strings.settings.signIns.siteErrors.invalidCookieFile,
      detail: "bad line 3",
    })
    expect(isDistinctLabel({ label: "Main EH", site: "exhentai.org" })).toBe(true)
    expect(isDistinctLabel({ label: "exhentai.org", site: "EXHENTAI.ORG" })).toBe(false)
  })
})
