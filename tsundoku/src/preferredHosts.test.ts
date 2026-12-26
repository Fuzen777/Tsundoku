import { describe, expect, it } from "vitest"
import { movedHost } from "./preferredHosts"

describe("movedHost", () => {
  const hosts = ["mediafire.com", "mega.nz", "gofile.io"]

  it("moves a host up or down one place", () => {
    expect(movedHost(hosts, 2, -1)).toEqual(["mediafire.com", "gofile.io", "mega.nz"])
    expect(movedHost(hosts, 0, 1)).toEqual(["mega.nz", "mediafire.com", "gofile.io"])
  })

  it("leaves the first and last where they are at the ends", () => {
    expect(movedHost(hosts, 0, -1)).toEqual(hosts)
    expect(movedHost(hosts, 2, 1)).toEqual(hosts)
  })
})
