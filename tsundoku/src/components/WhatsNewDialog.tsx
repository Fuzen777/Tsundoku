import { useEffect, useMemo, useRef, useState } from "react"
import { fromChangelogSections, type ChangelogRelease } from "@fuzen/ui/core"
import { WhatsNewModal } from "@fuzen/ui/react"
import appIconSvg from "../../src-tauri/icons/source.svg?raw"
import { openWebPage } from "../api"
import { prefersReducedMotion } from "../motion"
import { useAppInfo, useDismissWhatsNew, useReleaseNotes, useWhatsNew } from "../queries"
import { strings } from "../strings"
import { useOfferToast } from "../undo"
import type { AppUpdateOfferController } from "../useAppUpdateOffer"

const REPO_URL = "https://github.com/Fuzen777/Tsundoku"
const FALLBACK_VERSION = "0.3.0"
const EMPTY_SECTIONS: readonly never[] = []

interface WhatsNewDialogProps {
  /** Opened from Settings → Info → About → What's New to browse full release history. */
  browsingHistory: boolean
  onCloseHistory: () => void
  onOpenHistory: () => void
  updateOffer: AppUpdateOfferController
}

/**
 * Unified `@fuzen/ui` What's New dialog handling all three modes:
 * - `offer`: opened from `UpdateBanner` or Settings → Info → About when a newer version is available.
 * - `history`: searchable changelog browser opened from Settings → Info → About or **Full Changelog**.
 * - `post-update`: automatically shown after an update (or triggered from the quiet fallback toast when
 *   **Show What's New After Updating** is turned off).
 */
export function WhatsNewDialog({
  browsingHistory,
  onCloseHistory,
  onOpenHistory,
  updateOffer,
}: WhatsNewDialogProps) {
  const { data: whatsNew } = useWhatsNew()
  const { data: releaseSections = [] } = useReleaseNotes()
  const { data: appInfo } = useAppInfo()
  const { dismiss } = useDismissWhatsNew()
  const offerToast = useOfferToast()

  const [postUpdateFromToast, setPostUpdateFromToast] = useState(false)
  const quietToastShownRef = useRef(false)

  const unseenSections = whatsNew?.sections ?? EMPTY_SECTIONS
  const hasUnseen = unseenSections.length > 0
  const autoOpen = whatsNew?.autoOpen ?? true

  const currentVersion = useMemo(() => {
    const version = appInfo?.version
    if (version && version !== "browser") return version
    return unseenSections[0]?.version ?? releaseSections[0]?.version ?? FALLBACK_VERSION
  }, [appInfo?.version, unseenSections, releaseSections])

  const postUpdateReleases: ChangelogRelease[] = useMemo(
    () => fromChangelogSections(unseenSections),
    [unseenSections],
  )
  const historyReleases: ChangelogRelease[] = useMemo(
    () => fromChangelogSections(releaseSections),
    [releaseSections],
  )

  useEffect(() => {
    if (!hasUnseen || autoOpen || quietToastShownRef.current) return
    quietToastShownRef.current = true
    offerToast({
      message: strings.whatsNew.fallbackToast(currentVersion, whatsNew?.previousVersion ?? null),
      action: {
        label: strings.whatsNew.open,
        run: () => setPostUpdateFromToast(true),
      },
    })
  }, [hasUnseen, autoOpen, currentVersion, whatsNew?.previousVersion, offerToast])

  const reducedMotion = prefersReducedMotion()
  const openExternal = (url: string) => {
    void openWebPage(url)
  }

  if (updateOffer.offerOpen && updateOffer.update && updateOffer.offerState) {
    return (
      <WhatsNewModal
        open
        mode="offer"
        appName={strings.appName}
        appIcon={appIconSvg}
        repoUrl={REPO_URL}
        currentVersion={currentVersion}
        releases={updateOffer.offerReleases}
        offer={updateOffer.offerState}
        reducedMotion={reducedMotion}
        manageTooltips={false}
        onClose={updateOffer.closeOffer}
        onOpenExternal={openExternal}
        onInstallUpdate={() => void updateOffer.install()}
        onCancelDownload={updateOffer.closeOffer}
        onRetryUpdate={() => void updateOffer.install()}
      />
    )
  }

  if (browsingHistory) {
    const closeHistory = () => {
      onCloseHistory()
      setPostUpdateFromToast(false)
      if (hasUnseen) void dismiss()
    }
    return (
      <WhatsNewModal
        open
        mode="history"
        appName={strings.appName}
        appIcon={appIconSvg}
        repoUrl={REPO_URL}
        currentVersion={currentVersion}
        releases={historyReleases}
        reducedMotion={reducedMotion}
        manageTooltips={false}
        onClose={closeHistory}
        onOpenExternal={openExternal}
      />
    )
  }

  if (hasUnseen && (autoOpen || postUpdateFromToast)) {
    const closePostUpdate = () => {
      setPostUpdateFromToast(false)
      void dismiss()
    }
    return (
      <WhatsNewModal
        open
        mode="post-update"
        appName={strings.appName}
        appIcon={appIconSvg}
        repoUrl={REPO_URL}
        currentVersion={currentVersion}
        previousVersion={whatsNew?.previousVersion ?? null}
        releases={postUpdateReleases}
        reducedMotion={reducedMotion}
        manageTooltips={false}
        onClose={closePostUpdate}
        onOpenHistory={onOpenHistory}
        onOpenExternal={openExternal}
      />
    )
  }

  return null
}
