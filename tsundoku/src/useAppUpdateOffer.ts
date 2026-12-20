import { useCallback, useMemo, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { parseReleaseBody, type ChangelogRelease, type UpdateOfferState } from "@fuzen/ui/core"
import { confirmWithUser, queryKeys, type AppUpdate } from "./api"
import type { QueueItem } from "./bindings/QueueItem"
import type { Torrent } from "./bindings/Torrent"
import type { ErrorDescription } from "./errors"
import { useAppUpdate } from "./queries"
import { strings } from "./strings"
import { torrentRuns } from "./torrents"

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
  progress,
  error,
}: {
  update: Pick<AppUpdate, "version">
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
  const queryClient = useQueryClient()
  const { data: update = null } = useAppUpdate()
  const [dismissedVersion, setDismissedVersion] = useState<string | null>(null)
  const [offerOpen, setOfferOpen] = useState(false)
  const [progress, setProgress] = useState<UpdateDownloadProgress | null>(null)
  const [error, setError] = useState<ErrorDescription | null>(null)

  const install = useCallback(async () => {
    if (!update) return
    const items = queryClient.getQueryData<QueueItem[]>(queryKeys.queue) ?? []
    const torrents = queryClient.getQueryData<Torrent[]>(queryKeys.torrents) ?? []
    const running =
      items.filter((item) => item.state === "running").length +
      torrents.filter((torrent) => torrentRuns(torrent)).length
    if (running > 0) {
      const confirmed = await confirmWithUser({
        title: text.restartWhileRunningTitle,
        message: text.restartWhileRunningMessage(running),
        confirmLabel: text.install,
        cancelLabel: strings.dialogs.cancel,
      })
      if (!confirmed) return
    }
    setError(null)
    setProgress({ received: 0, total: null })
    try {
      await update.install((received, total) => setProgress({ received, total }))
    } catch (caught) {
      setProgress(null)
      setError({ message: text.failed, detail: String(caught) })
    }
  }, [queryClient, update])

  const openOffer = useCallback(() => {
    if (update) setOfferOpen(true)
  }, [update])

  const closeOffer = useCallback(() => setOfferOpen(false), [])

  const dismissBanner = useCallback(() => {
    if (update) setDismissedVersion(update.version)
  }, [update])

  const offerState = useMemo(
    () => (update ? buildUpdateOfferState({ update, progress, error }) : null),
    [update, progress, error],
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
