import { describe, expect, it } from "vitest"
import type { DoubleClickSettings } from "./bindings/DoubleClickSettings"
import {
  DEFAULT_DOUBLE_CLICK_SETTINGS,
  classifyFileList,
  classifyFileName,
  classifyHistoryVideo,
  classifyPostContents,
  classifyQueueItem,
  classifyTorrent,
  hasDoubleClickOverrides,
  resolveDoubleClickAction,
  stepDoubleClickDispatch,
} from "./doubleClickAction"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"

function settings(patch: Partial<DoubleClickSettings> = {}): DoubleClickSettings {
  return { ...DEFAULT_DOUBLE_CLICK_SETTINGS, ...patch }
}

describe("doubleClickAction classification", () => {
  it("classifies all 7 families, uppercase extensions, executables, and unsupported files", () => {
    expect(classifyFileName(String.raw`C:\Pics\cover.JPG`)).toMatchObject({
      family: "images",
      previewable: true,
      isExecutable: false,
      fileName: "cover.JPG",
    })
    expect(classifyFileName("clip.mkv")).toMatchObject({ family: "videos", previewable: true, isExecutable: false })
    expect(classifyFileName("track.FLAC")).toMatchObject({ family: "audio", previewable: true, isExecutable: false })
    expect(classifyFileName("book.epub")).toMatchObject({ family: "documents", previewable: true, isExecutable: false })
    expect(classifyFileName("notes.md")).toMatchObject({ family: "textAndCode", previewable: true, isExecutable: false })
    expect(classifyFileName("bundle.7z")).toMatchObject({ family: "archives", previewable: true, isExecutable: false })
    expect(classifyFileName("part.r01")).toMatchObject({ family: "archives", previewable: true, isExecutable: false })

    for (const exe of ["setup.exe", "installer.MSI", "run.bat", "script.cmd", "tool.ps1", "patch.reg"]) {
      expect(classifyFileName(exe)).toMatchObject({
        family: "executables",
        previewable: false,
        isExecutable: true,
        fileName: exe,
      })
    }

    for (const other of ["ubuntu.iso", "scene.blend", "data.bin", "README"]) {
      expect(classifyFileName(other)).toMatchObject({ family: null, previewable: false, isExecutable: false })
    }
  })

  it("classifies multi-file posts, folders, queues, history items, and torrents by dominant family", () => {
    expect(classifyPostContents({ images: 4, videos: 1, others: 0 })).toMatchObject({
      family: "images",
      previewable: true,
    })
    expect(classifyPostContents({ images: 1, videos: 1, others: 0 })).toMatchObject({
      family: null,
      previewable: true,
    })
    expect(classifyPostContents({ images: 1, videos: 0, others: 2 })).toMatchObject({
      family: null,
      previewable: false,
    })

    expect(
      classifyFileList([
        { path: "Season 1/ep1.mkv", size: 800 },
        { path: "Season 1/ep1.srt", size: 10 },
      ]),
    ).toMatchObject({ family: "videos", previewable: true, isExecutable: false })

    expect(
      classifyFileList([
        { path: "release/a.iso", size: 500 },
        { path: "release/b.flac", size: 500 },
      ]),
    ).toMatchObject({ family: null, previewable: false, isExecutable: false })

    expect(
      classifyFileList([
        { path: "tool/setup.exe", size: 900 },
        { path: "tool/readme.txt", size: 10 },
      ]),
    ).toMatchObject({ family: "executables", previewable: false, isExecutable: true, fileName: "setup.exe" })

    const historyExe = {
      title: "App Setup",
      post: null,
      sharedFiles: [],
      direct: { fromBrowser: true, page: "https://example.com", sizeUnknown: false },
      lastDownload: { filePath: String.raw`D:\DL\AppSetup.exe`, fileCount: 1 },
    } as unknown as HistoryVideo
    expect(classifyHistoryVideo(historyExe)).toMatchObject({
      family: "executables",
      isExecutable: true,
      fileName: "AppSetup.exe",
    })

    const queueVideo = {
      video: { title: "Clip", post: null, sharedFiles: [], direct: null },
      result: { filePath: String.raw`D:\Videos\Clip.mp4`, fileSize: 100, downloadId: 1 },
    } as unknown as QueueItem
    expect(classifyQueueItem(queueVideo)).toMatchObject({ family: "videos", previewable: true })

    const torrentIso = {
      name: "debian-13.iso",
      customName: null,
      video: { sharedFiles: [{ path: "debian-13.iso", size: 700, picked: true }] },
    } as unknown as Torrent
    expect(classifyTorrent(torrentIso)).toMatchObject({ family: null, previewable: false, isExecutable: false })
  })
})

describe("resolveDoubleClickAction & stepDoubleClickDispatch", () => {
  it("defaults to in-app for previewable files, folder for unsupported ones, and launches executables at once", () => {
    expect(hasDoubleClickOverrides(DEFAULT_DOUBLE_CLICK_SETTINGS)).toBe(false)

    expect(resolveDoubleClickAction(classifyFileName("clip.mkv"), DEFAULT_DOUBLE_CLICK_SETTINGS)).toEqual({
      action: "inApp",
      needsExecutableConfirm: false,
      executableName: null,
    })
    expect(resolveDoubleClickAction(classifyFileName("ubuntu.iso"), DEFAULT_DOUBLE_CLICK_SETTINGS)).toEqual({
      action: "folder",
      needsExecutableConfirm: false,
      executableName: null,
    })
    const defaultExe = resolveDoubleClickAction(classifyFileName("setup.exe"), DEFAULT_DOUBLE_CLICK_SETTINGS)
    expect(defaultExe).toEqual({ action: "system", needsExecutableConfirm: false, executableName: null })
    expect(stepDoubleClickDispatch({ resolution: defaultExe, targetKey: "exe-1", armed: null })).toEqual({
      kind: "system",
    })
  })

  it("never lets executables inherit the global action", () => {
    for (const global of ["inApp", "system", "folder"] as const) {
      expect(resolveDoubleClickAction(classifyFileName("setup.exe"), settings({ global })).action).toBe("system")
      expect(
        resolveDoubleClickAction(classifyFileName("setup.exe"), settings({ global, executables: null })).action,
      ).toBe("system")
    }
    const folder = settings({ executables: "folder" })
    expect(hasDoubleClickOverrides(folder)).toBe(true)
    expect(resolveDoubleClickAction(classifyFileName("setup.exe"), folder).action).toBe("folder")
    expect(hasDoubleClickOverrides(settings({ executables: null }))).toBe(false)
  })

  it("applies per-family overrides and requires 2-step confirmation for executable System launches", () => {
    const custom = settings({ videos: "system", executables: "system", confirmLaunchExecutables: true })
    expect(hasDoubleClickOverrides(custom)).toBe(true)

    const videoRes = resolveDoubleClickAction(classifyFileName("clip.mkv"), custom)
    expect(videoRes).toEqual({ action: "system", needsExecutableConfirm: false, executableName: null })
    expect(stepDoubleClickDispatch({ resolution: videoRes, targetKey: "v1", armed: null })).toEqual({ kind: "system" })

    const exeRes = resolveDoubleClickAction(classifyFileName("setup.exe"), custom)
    expect(exeRes).toEqual({ action: "system", needsExecutableConfirm: true, executableName: "setup.exe" })

    const first = stepDoubleClickDispatch({ resolution: exeRes, targetKey: "exe-1", armed: null })
    expect(first).toEqual({ kind: "arm", armed: { key: "exe-1", fileName: "setup.exe" } })

    const armed = first.kind === "arm" ? first.armed : null
    expect(stepDoubleClickDispatch({ resolution: exeRes, targetKey: "exe-1", armed })).toEqual({ kind: "system" })

    const otherExeRes = resolveDoubleClickAction(classifyFileName("patch.msi"), custom)
    expect(stepDoubleClickDispatch({ resolution: otherExeRes, targetKey: "exe-2", armed })).toEqual({
      kind: "arm",
      armed: { key: "exe-2", fileName: "patch.msi" },
    })

    const noConfirm = resolveDoubleClickAction(
      classifyFileName("setup.exe"),
      settings({ executables: "system", confirmLaunchExecutables: false }),
    )
    expect(noConfirm.needsExecutableConfirm).toBe(false)
    expect(stepDoubleClickDispatch({ resolution: noConfirm, targetKey: "exe-1", armed: null })).toEqual({
      kind: "system",
    })
  })
})
