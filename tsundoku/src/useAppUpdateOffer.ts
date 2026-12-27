import { createContext, useContext } from "react"
import { parseReleaseBody, type ChangelogRelease, type UpdateOfferState } from "@fuzen/ui/core"
import type { FuzenUpdaterController } from "@fuzen/ui/tauri/react"
import type { ErrorDescription } from "./errors"
import { strings } from "./strings"

const text = strings.appUpdate

export interface UpdateDownloadProgress {
  received: number
  total: number | null
}

/** Parses an updater release's Markdown body into a single `@fuzen/ui` release entry. */
export function parseUpdateOfferReleases(update: {
  version: string
  notes: string | null | undefined
}): ChangelogRelease[] {
  const notes = update.notes?.trim()
  if (!notes) return []
  return [
    {
      version: update.version.replace(/^v/i, "").trim(),
      date: null,
      ...parseReleaseBody(notes),
    },
  ]
}

/** Builds the `@fuzen/ui` `UpdateOfferState` shared by `WhatsNewDialog` and offer tests. */
export function buildUpdateOfferState({
  update,
  progress,
  error,
}: {
  update: { version: string }
  portable?: boolean
  progress: UpdateDownloadProgress | null
  error: ErrorDescription | null
}): UpdateOfferState {
  const phase = error ? "failed" : progress ? "downloading" : "available"

  return {
    phase,
    targetVersion: update.version.replace(/^v/i, "").trim(),
    releaseDate: null,
    sizeBytes: progress?.total ?? null,
    downloadedBytes: progress?.received ?? 0,
    sourceLabel: text.sourceLabel,
    errorMessage: error?.message ?? null,
    errorDetail: error?.detail ?? null,
  }
}

export interface TsundokuUpdaterContextValue {
  controller: FuzenUpdaterController | null
  /** Opens the offer dialog when an update is available, downloading, ready, or failed. */
  openOffer: () => void
  /** Downloads (if needed), confirms active downloads/torrents, and applies the staged update. */
  safeApplyUpdate: () => Promise<void>
  /** Confirms active downloads/torrents and launches the signed installer interactively to repair registration. */
  safeRepairInstall: () => Promise<void>
  /** Converts an orphaned installation to portable mode in place and refreshes `appInfo`. */
  safeSwitchToPortable: () => Promise<void>
  /** Confirms active downloads/torrents before restarting to move data storage. */
  confirmRunningBeforeRestart: () => Promise<boolean>
}

export const UpdaterContext = createContext<TsundokuUpdaterContextValue>({
  controller: null,
  openOffer: () => {},
  safeApplyUpdate: async () => {},
  safeRepairInstall: async () => {},
  safeSwitchToPortable: async () => {},
  confirmRunningBeforeRestart: async () => true,
})

export function useTsundokuUpdater(): TsundokuUpdaterContextValue {
  return useContext(UpdaterContext)
}
