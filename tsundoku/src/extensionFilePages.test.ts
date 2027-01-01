import { describe, expect, it } from "vitest"
import { filePageAddress, filePagesIn } from "../browser-extension/filePages.js"

describe("the titles of file pages sent to Tsundoku", () => {
  it("takes the pages of the listed hosts only, without their query", () => {
    expect(filePageAddress("https://buzzheavier.com/gdu0wp25j61a?ref=1#top")).toBe("https://buzzheavier.com/gdu0wp25j61a")
    expect(filePageAddress("https://www.workupload.com/file/Xk3mP9qR2tW")).toBe("https://www.workupload.com/file/Xk3mP9qR2tW")
    for (const other of ["https://buzzheavier.com/", "https://notbuzzheavier.com/a", "https://example.com/a", "about:blank", "", undefined]) {
      expect(filePageAddress(other)).toBeNull()
    }
  })

  it("leaves out private windows, tabs without a title and every other page", () => {
    const url = "https://buzzheavier.com/gdu0wp25j61a"
    expect(
      filePagesIn([
        { url, title: " Pack.zip " },
        { url, title: "Secret.zip", incognito: true },
        { url, title: "" },
        { url: "https://example.com/mail", title: "Inbox" },
      ]),
    ).toEqual([{ url, title: "Pack.zip" }])
  })
})
