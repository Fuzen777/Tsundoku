import { describe, expect, it } from "vitest"
import {
  formatIecSpeed,
  formatLimitReadout,
  formatTorrentLimitField,
  GIB,
  KIB,
  liveSpeedLimitReadout,
  MIB,
  parseDownloadRateLimit,
  parseTorrentSpeedLimit,
} from "./speedLimits"

describe("speed limit parsing and IEC formatting", () => {
  it("formats speeds in 1024-based IEC binary units", () => {
    expect(formatIecSpeed(0)).toBe("0 B/s")
    expect(formatIecSpeed(800)).toBe("800 B/s")
    expect(formatIecSpeed(500 * KIB)).toBe("500 KiB/s")
    expect(formatIecSpeed(10 * MIB)).toBe("10 MiB/s")
    expect(formatIecSpeed(1.5 * GIB)).toBe("1.5 GiB/s")
    expect(formatIecSpeed(1.25 * MIB)).toBe("1.25 MiB/s")
    expect(formatIecSpeed(500_000)).toBe("488.28 KiB/s")
    expect(formatIecSpeed(1024 * KIB - 1)).toBe("1 MiB/s")
    expect(formatIecSpeed(2 * 1024 * GIB)).toBe("2 TiB/s")
    expect(formatLimitReadout(10 * MIB)).toBe("= 10 MiB/s")
  })

  it("parses Downloads speed limits with optional K, M, or G suffix", () => {
    expect(parseDownloadRateLimit("")).toEqual({ kind: "empty" })
    expect(parseDownloadRateLimit("   ")).toEqual({ kind: "empty" })
    expect(parseDownloadRateLimit("500k")).toEqual({ kind: "valid", bytes: 500 * KIB, normalized: "500K" })
    expect(parseDownloadRateLimit("10m")).toEqual({ kind: "valid", bytes: 10 * MIB, normalized: "10M" })
    expect(parseDownloadRateLimit(" 10 M ")).toEqual({ kind: "valid", bytes: 10 * MIB, normalized: "10M" })
    expect(parseDownloadRateLimit("1.5G")).toEqual({ kind: "valid", bytes: 1.5 * GIB, normalized: "1.5G" })
    expect(parseDownloadRateLimit("1,5g")).toEqual({ kind: "valid", bytes: 1.5 * GIB, normalized: "1.5G" })
    expect(parseDownloadRateLimit("800")).toEqual({ kind: "valid", bytes: 800, normalized: "800" })
    expect(parseDownloadRateLimit("1024")).toEqual({ kind: "valid", bytes: 1024, normalized: "1024" })
    for (const bad of ["0", "0M", "-1M", "fast", "2 MB", "2T", "M", ".", "1.2.3"]) {
      expect(parseDownloadRateLimit(bad), bad).toEqual({ kind: "invalid" })
    }
  })

  it("parses Torrents speed limits with plain KiB/s or K, M, or G suffix", () => {
    expect(parseTorrentSpeedLimit("")).toEqual({ kind: "empty" })
    expect(parseTorrentSpeedLimit("   ")).toEqual({ kind: "empty" })
    expect(parseTorrentSpeedLimit("0")).toEqual({ kind: "empty" })
    expect(parseTorrentSpeedLimit(" 0 ")).toEqual({ kind: "empty" })
    expect(parseTorrentSpeedLimit("0M")).toEqual({ kind: "empty" })
    expect(parseTorrentSpeedLimit("512")).toEqual({ kind: "valid", bytes: 512 * KIB })
    expect(parseTorrentSpeedLimit("100")).toEqual({ kind: "valid", bytes: 100 * KIB })
    expect(parseTorrentSpeedLimit("1.5")).toEqual({ kind: "valid", bytes: Math.round(1.5 * KIB) })
    expect(parseTorrentSpeedLimit("1,5")).toEqual({ kind: "valid", bytes: Math.round(1.5 * KIB) })
    expect(parseTorrentSpeedLimit("512k")).toEqual({ kind: "valid", bytes: 512 * KIB })
    expect(parseTorrentSpeedLimit("10m")).toEqual({ kind: "valid", bytes: 10 * MIB })
    expect(parseTorrentSpeedLimit("10 M")).toEqual({ kind: "valid", bytes: 10 * MIB })
    expect(parseTorrentSpeedLimit("1.5G")).toEqual({ kind: "valid", bytes: 1.5 * GIB })
    expect(parseTorrentSpeedLimit("0.0001")).toEqual({ kind: "valid", bytes: 1 })
    for (const bad of ["-5", "fast", "2 MB", "2T", "1e30G", "M", "."]) {
      expect(parseTorrentSpeedLimit(bad), bad).toEqual({ kind: "invalid" })
    }
  })

  it("formats saved torrent limits with the cleanest unit suffix", () => {
    expect(formatTorrentLimitField(null)).toBe("")
    expect(formatTorrentLimitField(0)).toBe("")
    expect(formatTorrentLimitField(512 * KIB)).toBe("512K")
    expect(formatTorrentLimitField(10 * MIB)).toBe("10M")
    expect(formatTorrentLimitField(1.5 * MIB)).toBe("1.5M")
    expect(formatTorrentLimitField(1500 * KIB)).toBe("1500K")
    expect(formatTorrentLimitField(1 * GIB)).toBe("1G")
    expect(formatTorrentLimitField(1.5 * GIB)).toBe("1.5G")
    expect(formatTorrentLimitField(512)).toBe("0.5K")
  })

  it("produces live IEC readouts while typing and for saved values", () => {
    expect(liveSpeedLimitReadout("10m", "B")).toBe("= 10 MiB/s")
    expect(liveSpeedLimitReadout("10M", "B")).toBe("= 10 MiB/s")
    expect(liveSpeedLimitReadout("500k", "B")).toBe("= 500 KiB/s")
    expect(liveSpeedLimitReadout("1.5g", "B")).toBe("= 1.5 GiB/s")
    expect(liveSpeedLimitReadout("800", "B")).toBe("= 800 B/s")
    expect(liveSpeedLimitReadout("800", "K")).toBe("= 800 KiB/s")
    expect(liveSpeedLimitReadout("1024", "K")).toBe("= 1 MiB/s")
    expect(liveSpeedLimitReadout("10m", "K")).toBe("= 10 MiB/s")
    expect(liveSpeedLimitReadout("1.5G", "K")).toBe("= 1.5 GiB/s")
    expect(liveSpeedLimitReadout("", "B")).toBeNull()
    expect(liveSpeedLimitReadout("0", "K")).toBeNull()
    expect(liveSpeedLimitReadout("fast", "B")).toBeNull()
    expect(liveSpeedLimitReadout("fast", "K")).toBeNull()
  })
})
