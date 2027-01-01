import { describe, expect, it } from "vitest"
import {
  FILE_HOSTS,
  areHostPagesOn,
  fileHostOf,
  hostPageAction,
  hostPageName,
  hostPagesSummary,
  normalizeHostPages,
  normalizeHostStarts,
  turnedHostPages,
} from "../browser-extension/hostPages.js"

const FILE_PAGES: [string, string][] = [
  ["mediafire", "https://www.mediafire.com/file/x7k2j9q4zbbwm1n/Pack_v2.zip/file"],
  ["mediafire", "https://www.mediafire.com/folder/ab12cd34ef56g/My_Folder"],
  ["mediafire", "https://mediafire.com/?x7k2j9q4zbbwm1n"],
  ["mega", "https://mega.nz/file/AbCdEfGh#key-part_1"],
  ["mega", "https://mega.nz/folder/AbCdEfGh#key"],
  ["mega", "https://mega.nz/#!AbCdEfGh!key"],
  ["buzzheavier", "https://buzzheavier.com/q8w2e4r6t1y3"],
  ["buzzheavier", "https://buzzheavier.com/f/q8w2e4r6t1y3"],
  ["workupload", "https://workupload.com/file/Xk3mP9qR2tW"],
  ["1fichier", "https://1fichier.com/?9a0heqxqk0tmnaavr0nw&af=12345"],
  ["1fichier", "https://9a0heqxqk0tmnaavr0nw.1fichier.com/"],
  ["gofile", "https://gofile.io/d/AbC123"],
  ["pixeldrain", "https://pixeldrain.com/u/VUo4mjaM"],
  ["wetransfer", "https://wetransfer.com/downloads/0123456789abcdef0123456789abcdef20270101/c0775b"],
  ["swisstransfer", "https://www.swisstransfer.com/fr/d/0a1b2c3d-4e5f-6a7b-8c9d-0e1f2a3b4c5d"],
  ["transfernow", "https://www.transfernow.net/fr/dl/20220721G3M9rK3u"],
  ["transfernow", "https://www.transfernow.net/en/dltransfer?utm_source=20220721G3M9rK3u&utm_medium=MYmmBkAa"],
  ["filemail", "https://www.filemail.com/d/abcdefghijklmno"],
  ["filesfm", "https://files.fm/u/q7spbhat"],
  ["uploadee", "https://www.upload.ee/files/17307242/Everedit-min-241025.7z.html"],
  ["icedrive", "https://icedrive.net/s/VbCSVjRPBPfybgwF5hwhjS1PZaWv"],
  ["pcloud", "https://e.pcloud.link/publink/show?code=kZabc"],
  ["pcloud", "https://my.pcloud.com/#page=publink&code=kZabc"],
]

const OTHER_PAGES = [
  "https://www.mediafire.com/",
  "https://www.mediafire.com/help/",
  "https://download2390.mediafire.com/file/x7k2j9q4zbbwm1n/Pack_v2.zip",
  "https://mega.nz/",
  "https://mega.nz/fm/AbCdEfGh",
  "https://mega.nz/file/AbCdEfGh",
  "https://buzzheavier.com/",
  "https://buzzheavier.com/help",
  "https://notbuzzheavier.com/q8w2e4r6t1y3",
  "https://1fichier.com/tarifs.html",
  "https://wetransfer.com/pricing",
  "https://gofile.io/myProfile",
  "https://u.pcloud.link/publink/show?code=",
  "https://drive.google.com/file/d/abc/view",
  "ftp://mega.nz/file/AbCdEfGh#key",
  "about:blank",
  "",
  undefined,
]

describe("file host pages", () => {
  it("knows the page of a file or shared folder on every host", () => {
    for (const [id, url] of FILE_PAGES) expect(fileHostOf(url)?.id, url).toBe(id)
    expect(new Set(FILE_PAGES.map(([id]) => id))).toEqual(new Set(FILE_HOSTS.map(({ id }) => id)))
  })

  it("leaves every other page alone", () => {
    for (const url of OTHER_PAGES) expect(fileHostOf(url), url).toBeNull()
  })

  it("does nothing until a host is turned on, and never in a private window", () => {
    const url = "https://mega.nz/file/AbCdEfGh#key"
    expect(hostPageAction({ url }, undefined)).toBeNull()
    expect(hostPageAction({ url }, { fileHostPagesOn: true, fileHostPages: { mediafire: "send" } })).toBeNull()
    expect(hostPageAction({ url, incognito: true }, { fileHostPagesOn: true, fileHostPages: { mega: "send" } })).toBeNull()
    expect(hostPageAction({ url }, { fileHostPagesOn: true, fileHostPages: { mega: "send" } })).toEqual({ action: "send", hostId: "mega", url })
    expect(normalizeHostPages({ mega: "copy", gofile: "off", workupload: "other", unknown: "send" })).toEqual({ mega: "copy" })
  })

  it("is one switch, which sets every host to Send the first time and keeps the choices after", () => {
    expect(areHostPagesOn({})).toBe(false)
    expect(areHostPagesOn({ fileHostPages: { mega: "copy" } })).toBe(true)
    const first = turnedHostPages(true, {})
    expect(areHostPagesOn(first)).toBe(true)
    expect(hostPagesSummary(normalizeHostPages(first.fileHostPages))).toBe("15 Send")
    const url = "https://mega.nz/file/AbCdEfGh#key"
    const chosen = { fileHostPages: { mega: "copy" } }
    const off = { ...chosen, ...turnedHostPages(false, chosen) }
    expect(hostPageAction({ url }, off)).toBeNull()
    expect({ ...off, ...turnedHostPages(true, off) }).toEqual({ fileHostPagesOn: true, fileHostPages: { mega: "copy" } })
    expect(turnedHostPages(true, { fileHostPages: {} })).toEqual({ fileHostPagesOn: true })
  })

  it("sums the choices up", () => {
    expect(hostPagesSummary({ mediafire: "copy", mega: "send" })).toBe("1 Send, 1 Copy Link, 13 Off")
    expect(hostPagesSummary({})).toBe("All Off")
  })

  it("starts downloads only where it can, once turned on", () => {
    expect(normalizeHostStarts(undefined)).toEqual({})
    expect(normalizeHostStarts({ buzzheavier: true, mega: true })).toEqual({ buzzheavier: true })
    expect(normalizeHostStarts({ buzzheavier: "yes" })).toEqual({})
  })

  it("names a page by its title, unless that's still the check's", () => {
    const url = "https://www.buzzheavier.com/q8w2e4r6t1y3?a=1"
    expect(hostPageName({ url, title: " Pack.zip " })).toBe("Pack.zip")
    expect(hostPageName({ url, title: "Just a moment..." })).toBe("buzzheavier.com/q8w2e4r6t1y3")
    expect(hostPageName({ url })).toBe("buzzheavier.com/q8w2e4r6t1y3")
  })
})
