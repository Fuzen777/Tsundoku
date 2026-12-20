import { useCallback, useMemo, useState } from "react"
import { parseReleaseBody, type ChangelogRelease, type UpdateOfferState } from "@fuzen/ui/core"
import type { AppUpdate } from "./api"
import type { ErrorDescription } from "./errors"
import { useAppInfo, useAppUpdate } from "./queries"
import { strings } from "./strings"

const text = strings.appUpdate

export interface UpdateDownloadProgress {
  received: number
  total: number | null
}

/** Parses an updater release's Markdown body into a single `@fuzen/ui` release entry. */
export function parseUpdateOfferReleases(update: Pick<AppUpdate, "version" | "notes">): ChangelogRelease[] {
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

/** Builds the `@fuzen/ui` `UpdateOfferState` shared by `UpdateBanner` and `WhatsNewDialog`. */
export function buildUpdateOfferState({
  update,
  portable,
  progress,
  error,
}: {
  update: Pick<AppUpdate, "version">
  portable: boolean
  progress: UpdateDownloadProgress | null
  error: ErrorDescription | null
}): UpdateOfferState {
  const phase = portable
    ? "portable"
    : error
      ? "failed"
      : progress
        ? "downloading"
        : "available"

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

export interface AppUpdateOfferController {
  update: AppUpdate | null
  bannerVisible: boolean
  offerOpen: boolean
  progress: UpdateDownloadProgress | null
  error: ErrorDescription | null
  offerState: UpdateOfferState | null
  offerReleases: ChangelogRelease[]
  openOffer: () => void
  closeOffer: () => void
  dismissBanner: () => void
  install: () => Promise<void>
}

/** Coordinates the slim `UpdateBanner` and `<WhatsNewModal mode="offer">` from one shared state source. */
export function useAppUpdateOffer(): AppUpdateOfferController {
  const { data: update = null } = useAppUpdate()
  const { data: appInfo } = useAppInfo()
  const [dismissedVersion, setDismissedVersion] = useState<string | null>(null)
  const [offerOpen, setOfferOpen] = useState(false)
  const [progress, setProgress] = useState<UpdateDownloadProgress | null>(null)
  const [error, setError] = useState<ErrorDescription | null>(null)

  const install = useCallback(async () => {
    if (!update) return
    setError(null)
    setProgress({ received: 0, total: null })
    try {
      await update.install((received, total) => setProgress({ received, total }))
    } catch (caught) {
      setProgress(null)
      setError({ message: text.failed, detail: String(caught) })
    }
  }, [update])

  const openOffer = useCallback(() => {
    if (update) setOfferOpen(true)
  }, [update])

  const closeOffer = useCallback(() => setOfferOpen(false), [])

  const dismissBanner = useCallback(() => {
    if (update) setDismissedVersion(update.version)
  }, [update])

  const portable = appInfo?.portable ?? false
  const offerState = useMemo(
    () => (update ? buildUpdateOfferState({ update, portable, progress, error }) : null),
    [update, portable, progress, error],
  )
  const offerReleases = useMemo(() => (update ? parseUpdateOfferReleases(update) : []), [update])
  const bannerVisible = update !== null && dismissedVersion !== update.version

  return {
    update,
    bannerVisible,
    offerOpen,
    progress,
    error,
    offerState,
    offerReleases,
    openOffer,
    closeOffer,
    dismissBanner,
    install,
  }
}
