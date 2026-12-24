import { useCallback, useEffect, useRef, useState, type RefObject } from "react"
import type { DoubleClickAction } from "./bindings/DoubleClickAction"
import type { DoubleClickSettings } from "./bindings/DoubleClickSettings"
import type { HistoryVideo } from "./bindings/HistoryVideo"
import type { PostContents } from "./bindings/PostContents"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import { DEFAULT_DOUBLE_CLICK_SETTINGS, useDoubleClickSettings } from "./queries"
import { strings } from "./strings"

export { DEFAULT_DOUBLE_CLICK_SETTINGS }

export type DoubleClickFamily =
  | "images"
  | "videos"
  | "audio"
  | "documents"
  | "textAndCode"
  | "archives"
  | "executables"

export const DOUBLE_CLICK_FAMILIES: readonly DoubleClickFamily[] = [
  "images",
  "videos",
  "audio",
  "documents",
  "textAndCode",
  "archives",
  "executables",
]

export const EXECUTABLE_CONFIRM_MS = 5000

const DOMINANT_SHARE = 0.6

/** Mirrors `tsundoku_core::file_preview::classify::EXECUTABLE_EXTENSIONS`. */
export const EXECUTABLE_EXTENSIONS: readonly string[] = [
  "exe",
  "msi",
  "msix",
  "msixbundle",
  "appx",
  "appxbundle",
  "bat",
  "cmd",
  "com",
  "ps1",
  "psm1",
  "psd1",
  "vbs",
  "vbe",
  "wsf",
  "wsh",
  "jse",
  "scr",
  "pif",
  "reg",
  "hta",
  "cpl",
  "msc",
  "jar",
  "lnk",
]

const EXECUTABLE_EXT_SET = new Set(EXECUTABLE_EXTENSIONS)

const IMAGE_EXT_SET = new Set([
  "jpg",
  "jpeg",
  "jfif",
  "png",
  "apng",
  "gif",
  "webp",
  "avif",
  "bmp",
  "ico",
  "svg",
  "heic",
  "heif",
  "tif",
  "tiff",
  "psd",
  "jxl",
  "tga",
  "ppm",
  "pgm",
  "pbm",
  "exr",
  "hdr",
  "dds",
  "qoi",
])

const VIDEO_EXT_SET = new Set([
  "mp4",
  "m4v",
  "webm",
  "ogv",
  "mov",
  "mkv",
  "avi",
  "flv",
  "wmv",
  "ts",
  "m2ts",
  "mpg",
  "mpeg",
  "3gp",
])

const AUDIO_EXT_SET = new Set([
  "mp3",
  "m4a",
  "aac",
  "wav",
  "ogg",
  "oga",
  "opus",
  "flac",
  "wma",
  "aif",
  "aiff",
  "ape",
  "wv",
  "mka",
  "ac3",
  "dts",
  "alac",
  "amr",
])

const DOCUMENT_EXT_SET = new Set(["pdf", "epub", "cbz", "cbr"])

const TEXT_AND_CODE_EXT_SET = new Set([
  "md",
  "markdown",
  "html",
  "htm",
  "json",
  "jsonl",
  "srt",
  "vtt",
  "ass",
  "ssa",
  "sub",
  "nfo",
  "diz",
  "txt",
  "log",
  "csv",
  "tsv",
  "ini",
  "cfg",
  "conf",
  "cue",
  "m3u",
  "m3u8",
  "rs",
  "tsx",
  "js",
  "jsx",
  "py",
  "toml",
  "yaml",
  "yml",
  "xml",
  "css",
  "sh",
  "sql",
  "java",
  "c",
  "cc",
  "cpp",
  "h",
  "hpp",
  "go",
])

const ARCHIVE_EXT_SET = new Set(["zip", "7z", "rar"])

export interface DoubleClickClassification {
  family: DoubleClickFamily | null
  previewable: boolean
  isExecutable: boolean
  fileName: string | null
}

export interface DoubleClickResolution {
  action: DoubleClickAction
  needsExecutableConfirm: boolean
  executableName: string | null
}

export interface ArmedExecutable {
  key: string
  fileName: string
}

export type DoubleClickDispatchStep =
  | { kind: "inApp" | "folder" | "system" }
  | { kind: "arm"; armed: ArmedExecutable }

/** Extracts the trailing file name from a Windows or POSIX path. */
export function baseFileName(pathOrName: string | null | undefined): string | null {
  if (!pathOrName) return null
  const normalized = pathOrName.replace(/[\\/]+$/, "")
  const lastSlash = Math.max(normalized.lastIndexOf("\\"), normalized.lastIndexOf("/"))
  const name = lastSlash >= 0 ? normalized.slice(lastSlash + 1) : normalized
  return name.length > 0 ? name : null
}

function extensionOf(pathOrName: string | null | undefined): string | null {
  const name = baseFileName(pathOrName)
  if (!name) return null
  const dot = name.lastIndexOf(".")
  if (dot <= 0 || dot === name.length - 1) return null
  return name.slice(dot + 1).toLowerCase()
}

function isSplitArchiveExtension(ext: string): boolean {
  if ((ext.startsWith("r") || ext.startsWith("s")) && ext.length === 3 && /^[rs]\d{2}$/.test(ext)) {
    return true
  }
  return ext.length >= 3 && /^\d+$/.test(ext)
}

export function isExecutableFileName(pathOrName: string | null | undefined): boolean {
  const ext = extensionOf(pathOrName)
  return ext !== null && EXECUTABLE_EXT_SET.has(ext)
}

/** Classifies a single file name or path into one of the 7 configurable families (or unsupported). */
export function classifyFileName(pathOrName: string | null | undefined): DoubleClickClassification {
  const fileName = baseFileName(pathOrName)
  const ext = extensionOf(fileName)
  if (!ext) {
    return { family: null, previewable: false, isExecutable: false, fileName }
  }
  // Check executables before text/code so `.bat`, `.cmd`, `.ps1`, etc. never bypass executable confirmation.
  if (EXECUTABLE_EXT_SET.has(ext)) {
    return { family: "executables", previewable: false, isExecutable: true, fileName }
  }
  if (IMAGE_EXT_SET.has(ext)) {
    return { family: "images", previewable: true, isExecutable: false, fileName }
  }
  if (VIDEO_EXT_SET.has(ext)) {
    return { family: "videos", previewable: true, isExecutable: false, fileName }
  }
  if (AUDIO_EXT_SET.has(ext)) {
    return { family: "audio", previewable: true, isExecutable: false, fileName }
  }
  if (DOCUMENT_EXT_SET.has(ext)) {
    return { family: "documents", previewable: true, isExecutable: false, fileName }
  }
  if (TEXT_AND_CODE_EXT_SET.has(ext)) {
    return { family: "textAndCode", previewable: true, isExecutable: false, fileName }
  }
  if (ARCHIVE_EXT_SET.has(ext) || isSplitArchiveExtension(ext)) {
    return { family: "archives", previewable: true, isExecutable: false, fileName }
  }
  return { family: null, previewable: false, isExecutable: false, fileName }
}

/** Classifies a multi-file gallery/post by its dominant content counts. */
export function classifyPostContents(post: PostContents, fallbackName?: string | null): DoubleClickClassification {
  const fileName = fallbackName ?? null
  const total = post.images + post.videos + post.others
  if (total <= 0) {
    return { family: null, previewable: false, isExecutable: false, fileName }
  }
  if (post.images / total >= DOMINANT_SHARE) {
    return { family: "images", previewable: true, isExecutable: false, fileName }
  }
  if (post.videos / total >= DOMINANT_SHARE) {
    return { family: "videos", previewable: true, isExecutable: false, fileName }
  }
  if (post.others === 0) {
    return { family: null, previewable: true, isExecutable: false, fileName }
  }
  return { family: null, previewable: false, isExecutable: false, fileName }
}

/** Classifies a list of files (shared folder or torrent) by dominant byte-weighted family. */
export function classifyFileList(
  entries: readonly { path: string; size?: number | null }[],
  fallbackName?: string | null,
): DoubleClickClassification {
  const fallback = fallbackName ?? null
  if (entries.length === 0) {
    if (fallback && extensionOf(fallback) !== null) return classifyFileName(fallback)
    return { family: null, previewable: false, isExecutable: false, fileName: fallback }
  }
  if (entries.length === 1) {
    return classifyFileName(entries[0].path)
  }

  let totalWeight = 0
  const familyWeights = new Map<DoubleClickFamily, number>()
  const executableTop = { name: null as string | null, weight: -1 }

  for (const entry of entries) {
    const classified = classifyFileName(entry.path)
    const weight = entry.size && entry.size > 0 ? entry.size : 1
    totalWeight += weight
    if (classified.family) {
      familyWeights.set(classified.family, (familyWeights.get(classified.family) ?? 0) + weight)
      if (classified.isExecutable && weight > executableTop.weight) {
        executableTop.name = classified.fileName
        executableTop.weight = weight
      }
    }
  }

  if (totalWeight > 0) {
    for (const [family, weight] of familyWeights.entries()) {
      if (weight / totalWeight >= DOMINANT_SHARE) {
        const isExecutable = family === "executables"
        return {
          family,
          previewable: !isExecutable,
          isExecutable,
          fileName: isExecutable ? (executableTop.name ?? fallback) : fallback,
        }
      }
    }
  }

  return { family: null, previewable: false, isExecutable: false, fileName: fallback }
}

function pickedSharedFiles<T extends { path: string; size?: number | null; picked?: boolean }>(
  files: readonly T[] | undefined,
): readonly T[] {
  if (!files || files.length === 0) return []
  const picked = files.filter((file) => file.picked !== false)
  return picked.length > 0 ? picked : files
}

export function classifyQueueItem(item: QueueItem): DoubleClickClassification {
  const shared = pickedSharedFiles(item.video.sharedFiles)
  const fallbackName = baseFileName(item.result?.filePath) ?? baseFileName(item.video.title)
  if (shared.length >= 2) {
    return classifyFileList(shared, fallbackName)
  }
  if (item.video.post && item.video.post.images + item.video.post.videos + item.video.post.others > 1) {
    return classifyPostContents(item.video.post, fallbackName)
  }
  const primaryPath = item.result?.filePath ?? null
  if (primaryPath && extensionOf(primaryPath) !== null) {
    return classifyFileName(primaryPath)
  }
  if (item.video.title && extensionOf(item.video.title) !== null) {
    return classifyFileName(item.video.title)
  }
  if (item.video.post) {
    return classifyPostContents(item.video.post, fallbackName)
  }
  return { family: null, previewable: false, isExecutable: false, fileName: fallbackName }
}

export function classifyHistoryVideo(video: HistoryVideo): DoubleClickClassification {
  const shared = pickedSharedFiles(video.sharedFiles)
  const fallbackName = baseFileName(video.lastDownload.filePath) ?? baseFileName(video.title)
  if (shared.length >= 2) {
    return classifyFileList(shared, fallbackName)
  }
  if (video.lastDownload.fileCount > 1 && video.post) {
    return classifyPostContents(video.post, fallbackName)
  }
  const primaryPath = video.lastDownload.filePath
  if (primaryPath && extensionOf(primaryPath) !== null) {
    return classifyFileName(primaryPath)
  }
  if (video.post) {
    return classifyPostContents(video.post, fallbackName)
  }
  if (video.lastDownload.fileCount > 1) {
    return { family: null, previewable: false, isExecutable: false, fileName: fallbackName }
  }
  if (video.title && extensionOf(video.title) !== null) {
    return classifyFileName(video.title)
  }
  return { family: null, previewable: false, isExecutable: false, fileName: fallbackName }
}

export function classifyTorrent(torrent: Torrent): DoubleClickClassification {
  const fallbackName = torrent.customName ?? torrent.name
  const shared = pickedSharedFiles(torrent.video?.sharedFiles)
  if (shared.length > 0) {
    return classifyFileList(shared, fallbackName)
  }
  if (torrent.name) {
    return classifyFileName(torrent.name)
  }
  return { family: null, previewable: false, isExecutable: false, fileName: fallbackName }
}

export function familyOverride(settings: DoubleClickSettings, family: DoubleClickFamily): DoubleClickAction | null {
  return settings[family]
}

/** Executables launch unless set to open their folder: they never inherit the global action, which can't preview them. */
export function executablesAction(settings: DoubleClickSettings): "system" | "folder" {
  return settings.executables === "folder" ? "folder" : "system"
}

export function hasDoubleClickOverrides(settings: DoubleClickSettings): boolean {
  return DOUBLE_CLICK_FAMILIES.some((family) =>
    family === "executables" ? executablesAction(settings) !== "system" : settings[family] !== null,
  )
}

/** Resolves effective double-click action, safe Folder fallback, and executable confirmation requirement. */
export function resolveDoubleClickAction(
  classification: DoubleClickClassification,
  settings: DoubleClickSettings,
): DoubleClickResolution {
  const override = classification.family ? familyOverride(settings, classification.family) : null
  let action: DoubleClickAction = classification.isExecutable
    ? executablesAction(settings)
    : (override ?? settings.global)

  // An unpreviewable file opens its folder when In-App is selected or inherited.
  if (action === "inApp" && !classification.previewable) {
    action = "folder"
  }

  const needsExecutableConfirm =
    action === "system" && classification.isExecutable && settings.confirmLaunchExecutables
  const executableName = needsExecutableConfirm ? (classification.fileName ?? "this file") : null
  return { action, needsExecutableConfirm, executableName }
}

/** Pure state transition for the 2-step executable launch confirmation guard. */
export function stepDoubleClickDispatch({
  resolution,
  targetKey,
  armed,
}: {
  resolution: DoubleClickResolution
  targetKey: string
  armed: ArmedExecutable | null
}): DoubleClickDispatchStep {
  if (resolution.needsExecutableConfirm) {
    if (armed?.key === targetKey) {
      return { kind: "system" }
    }
    return {
      kind: "arm",
      armed: { key: targetKey, fileName: resolution.executableName ?? "this file" },
    }
  }
  return { kind: resolution.action }
}

export interface TriggerDoubleClickOptions {
  targetKey: string
  classification: DoubleClickClassification
  onInApp: () => void
  onSystem: () => void
  onFolder: () => void
}

/** Shared hook routing double-click actions by settings and managing the 5 s executable confirmation guard. */
export function useDoubleClickAction(containerRef?: RefObject<HTMLElement | null>) {
  const settings = useDoubleClickSettings()
  const [armed, setArmed] = useState<ArmedExecutable | null>(null)
  const timerRef = useRef<number | null>(null)

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current)
      timerRef.current = null
    }
  }, [])

  const disarm = useCallback(() => {
    clearTimer()
    setArmed(null)
  }, [clearTimer])

  useEffect(() => clearTimer, [clearTimer])

  useEffect(() => {
    if (!armed || !containerRef) return
    const onPointerDown = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) {
        disarm()
      }
    }
    document.addEventListener("mousedown", onPointerDown)
    return () => document.removeEventListener("mousedown", onPointerDown)
  }, [armed, containerRef, disarm])

  const trigger = useCallback(
    ({ targetKey, classification, onInApp, onSystem, onFolder }: TriggerDoubleClickOptions) => {
      const resolution = resolveDoubleClickAction(classification, settings)
      const step = stepDoubleClickDispatch({ resolution, targetKey, armed })
      if (step.kind === "arm") {
        clearTimer()
        setArmed(step.armed)
        timerRef.current = window.setTimeout(() => {
          timerRef.current = null
          setArmed(null)
        }, EXECUTABLE_CONFIRM_MS)
        return
      }
      disarm()
      if (step.kind === "inApp") onInApp()
      else if (step.kind === "folder") onFolder()
      else onSystem()
    },
    [armed, clearTimer, disarm, settings],
  )

  const isArmed = useCallback((targetKey: string) => armed?.key === targetKey, [armed])

  const armedWarning = useCallback(
    (targetKey: string, variant: "doubleClick" | "click" = "doubleClick"): string | null => {
      if (!armed || armed.key !== targetKey) return null
      return variant === "click"
        ? strings.filePreview.confirmClickLaunchExecutable(armed.fileName)
        : strings.filePreview.confirmLaunchExecutable(armed.fileName)
    },
    [armed],
  )

  const onBlurDisarm = useCallback(
    (targetKey: string) => (event: { currentTarget: HTMLElement; relatedTarget: EventTarget | null }) => {
      if (armed?.key !== targetKey) return
      const next = event.relatedTarget as Node | null
      if (!next || !event.currentTarget.contains(next)) {
        disarm()
      }
    },
    [armed, disarm],
  )

  return {
    settings,
    armed,
    isArmed,
    armedWarning,
    disarm,
    onBlurDisarm,
    trigger,
  }
}
