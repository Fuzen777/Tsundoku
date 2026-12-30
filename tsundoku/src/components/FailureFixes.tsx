import { useEffect, useRef, useState } from "react"
import { useQueryClient } from "@tanstack/react-query"
import {
  cancelSiteSignIn,
  finishSiteSignIn,
  focusSiteSignIn,
  installTool,
  onFanboxSignInChanged,
  onFanboxSignInFailed,
  onPixivAccountChanged,
  onPixivSignInFailed,
  openWebPage,
  queryKeys,
  setYtDlpChannel,
  signInToFanbox,
  signInToPixiv,
  startSiteSignIn,
  updateGalleryDl,
  updateYtDlp,
} from "../api"
import type { DownloadError } from "../bindings/DownloadError"
import type { MirrorEntry } from "../bindings/MirrorEntry"
import type { ToolId } from "../bindings/ToolId"
import { describeToolError, fixFor, isCancelled, isCoreError, mayHoldPageFiles, type ErrorDescription } from "../errors"
import { alternateMirrors, availableAlternateCount, nextUntriedMirror } from "../mirrors"
import { useAppActions } from "../navigation"
import { useActiveSiteSignIn, useDownloadOptions, useStoreToolStatus, useStoreYtDlpChannel, useToolsOverview } from "../queries"
import { describeSiteSignInError, siteSignInTarget, type SiteSignInTarget } from "../siteSignIns"
import { strings } from "../strings"
import { Button } from "./Button"
import { MirrorsPopover } from "./MirrorsPill"
import { PasswordForm } from "./PasswordForm"
import { StatusMessage } from "./StatusMessage"

/**
 * Buttons that may fix a failed preview or download (see `fixFor`): Update yt-dlp, or Try Nightly, or Update
 * gallery-dl, when a site's page couldn't be read; Set Up Cookies when a signed-in account is needed and cookies are
 * off; Try Again once signed in, when no browser is signed in to the site or its sign-in was refused; Sign In to Pixiv
 * or to Fanbox, which opens the sign-in window itself and tries again once it's done (`SignInFix`), when the site needs
 * Tsundoku's own sign-in; Set Up Image
 * Downloads for a post of images while gallery-dl isn't set up; a field for the password of an archive a download
 * brought, which `onArchivePassword` takes (the queue's row: it retries, which only unpacks); and mirror fallback
 * controls (`Try Another Mirror` / `Switch Mirror`) when alternate mirrors are known; and Look for Files on This Page for
 * a page no tool reads, where `onLookForFiles` is given (a link the person added). Nothing for other failures.
 */
export function FailureFixes({
  error,
  link,
  onRetry,
  onRelink,
  onSignInDone,
  onArchivePassword,
  mirrors,
  activeUrl,
  activeHostName,
  onTryAnotherMirror,
  onSwitchMirror,
  onLookForFiles,
}: {
  error: unknown
  link?: string
  onRetry?: () => void
  onRelink?: () => void
  onSignInDone?: () => void
  onArchivePassword?: (password: string) => void
  mirrors?: readonly MirrorEntry[]
  activeUrl?: string
  activeHostName?: string
  onTryAnotherMirror?: () => void
  onSwitchMirror?: (mirrorUrl: string) => void
  onLookForFiles?: () => void
}) {
  const fix = fixFor(error)
  const { navigate } = useAppActions()
  const siteTarget = fix === "cookies" || fix === "signIn" ? siteSignInTarget(error, link) : null
  const completeSignIn = onSignInDone ?? onRetry
  const effectiveActiveUrl = activeUrl ?? link ?? ""
  const hasMirrorControls =
    Boolean(mirrors && effectiveActiveUrl) &&
    alternateMirrors(mirrors ?? [], effectiveActiveUrl).length > 0 &&
    Boolean(onTryAnotherMirror || onSwitchMirror)

  const fixNode = (() => {
    if (fix === "cookies") {
      return (
        <>
          {siteTarget && <SiteSignInFix target={siteTarget} onDone={completeSignIn} />}
          <Button size="sm" variant={siteTarget ? "ghost" : "secondary"} onClick={() => navigate("settings", "settings-cookies")}>
            {strings.queue.fixes.setUpCookies}
          </Button>
        </>
      )
    }
    if (fix === "signIn") {
      return (
        <>
          {onRetry && (
            <Button size="sm" onClick={onRetry}>
              {strings.queue.fixes.tryAgain}
            </Button>
          )}
          {siteTarget && <SiteSignInFix target={siteTarget} onDone={completeSignIn} />}
          <Button size="sm" variant="ghost" onClick={() => navigate("settings", "settings-cookies")}>
            {strings.queue.fixes.cookieSettings}
          </Button>
        </>
      )
    }
    if (fix === "pixivSignIn" || fix === "fanboxSignIn") {
      return <SignInFix site={fix === "pixivSignIn" ? "pixiv" : "fanbox"} onRetry={onRetry} />
    }
    if (fix === "updateYtDlp") return <UpdateYtDlp />
    if (fix === "updateGalleryDl") {
      return <InstallTool tool="galleryDl" label={strings.queue.fixes.updateGalleryDl} updateOwnCopy onDone={onRetry} />
    }
    if (fix === "setUpImages") {
      return <InstallTool tool="galleryDl" label={strings.queue.fixes.setUpImages} onDone={onRetry} />
    }
    if (fix === null && onLookForFiles && mayHoldPageFiles(error)) {
      return (
        <Button size="sm" variant="secondary" onClick={onLookForFiles}>
          {strings.pageFiles.look}
        </Button>
      )
    }
    if (fix === "archivePassword" && onArchivePassword) return <EnterArchivePassword onEnter={onArchivePassword} />
    if (fix === "openSourcePage" && isCoreError<DownloadError>(error) && error.kind === "directLinkExpired") {
      return (
        <Button size="sm" variant={onRelink ? "secondary" : "primary"} onClick={() => void openWebPage(error.page)}>
          {strings.queue.fixes.openSourcePage}
        </Button>
      )
    }
    return null
  })()

  if (!fixNode && !hasMirrorControls && !onRelink) return null
  return (
    <div className="flex flex-wrap items-center gap-2">
      {onRelink && (
        <Button size="sm" variant={hasMirrorControls ? "secondary" : "primary"} onClick={onRelink}>
          {strings.queue.relink.action}
        </Button>
      )}
      {hasMirrorControls && mirrors && (
        <MirrorFallbackControls
          mirrors={mirrors}
          activeUrl={effectiveActiveUrl}
          activeHostName={activeHostName}
          onTryAnotherMirror={onTryAnotherMirror}
          onSwitchMirror={onSwitchMirror}
        />
      )}
      {fixNode}
    </div>
  )
}

function MirrorFallbackControls({
  mirrors,
  activeUrl,
  activeHostName,
  onTryAnotherMirror,
  onSwitchMirror,
}: {
  mirrors: readonly MirrorEntry[]
  activeUrl: string
  activeHostName?: string
  onTryAnotherMirror?: () => void
  onSwitchMirror?: (mirrorUrl: string) => void
}) {
  const buttonRef = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  const available = availableAlternateCount(mirrors, activeUrl)
  const nextMirror = nextUntriedMirror(mirrors, activeUrl)
  return (
    <>
      {nextMirror && onTryAnotherMirror && (
        <Button size="sm" variant="primary" onClick={onTryAnotherMirror}>
          {strings.mirrors.tryAnotherMirror}
        </Button>
      )}
      {onSwitchMirror && (
        <>
          <Button
            ref={buttonRef}
            size="sm"
            variant="secondary"
            aria-expanded={open}
            aria-haspopup="dialog"
            onClick={() => setOpen((current) => !current)}
          >
            {available > 0 ? strings.mirrors.switchMirrorAvailable(available) : strings.mirrors.switchMirror}
          </Button>
          {open && (
            <MirrorsPopover
              anchorRef={buttonRef}
              mirrors={mirrors}
              activeUrl={activeUrl}
              activeHostName={activeHostName}
              onSwitch={onSwitchMirror}
              onClose={() => setOpen(false)}
            />
          )}
        </>
      )}
    </>
  )
}

function SiteSignInFix({ target, onDone }: { target: SiteSignInTarget; onDone?: () => void }) {
  const queryClient = useQueryClient()
  const { data: activeSession = null } = useActiveSiteSignIn()
  const [busy, setBusy] = useState<"opening" | "saving" | null>(null)
  const [failed, setFailed] = useState<ErrorDescription | null>(null)

  const matchesSite =
    activeSession !== null &&
    (activeSession.site === target.site ||
      activeSession.site.endsWith(`.${target.site}`) ||
      target.site.endsWith(`.${activeSession.site}`))

  async function openWindow() {
    setFailed(null)
    setBusy("opening")
    try {
      const session = await startSiteSignIn({
        url: target.loginUrl,
        site: target.site,
        label: target.displayName,
      })
      queryClient.setQueryData(queryKeys.activeSiteSignIn, session)
    } catch (caught) {
      setFailed(describeSiteSignInError(caught))
    } finally {
      setBusy(null)
    }
  }

  async function saveSession() {
    setFailed(null)
    setBusy("saving")
    try {
      await finishSiteSignIn()
      queryClient.setQueryData(queryKeys.activeSiteSignIn, null)
      void queryClient.invalidateQueries({ queryKey: queryKeys.siteSignIns })
      void queryClient.invalidateQueries({ queryKey: queryKeys.browserCookieSources })
      void queryClient.invalidateQueries({ queryKey: queryKeys.supportedSites })
      onDone?.()
    } catch (caught) {
      setFailed(describeSiteSignInError(caught))
    } finally {
      setBusy(null)
    }
  }

  async function cancelSession() {
    setFailed(null)
    await cancelSiteSignIn().catch(() => {})
    queryClient.setQueryData(queryKeys.activeSiteSignIn, null)
  }

  if (!matchesSite) {
    return (
      <div className="flex flex-col gap-1.5">
        <Button size="sm" loading={busy === "opening"} onClick={() => void openWindow()}>
          {strings.queue.fixes.signInToSite(target.displayName)}
        </Button>
        {failed && <StatusMessage tone="danger" {...failed} />}
      </div>
    )
  }

  return (
    <div className="flex w-full flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="primary" loading={busy === "saving"} onClick={() => void saveSession()}>
          {strings.queue.fixes.saveSignIn}
        </Button>
        {activeSession.windowOpen && (
          <Button size="sm" variant="ghost" onClick={() => void focusSiteSignIn().catch(() => {})}>
            {strings.queue.fixes.siteSignInShowWindow}
          </Button>
        )}
        <Button size="sm" variant="ghost" onClick={() => void cancelSession()}>
          {strings.queue.fixes.cancelSignIn}
        </Button>
      </div>
      <StatusMessage
        tone="neutral"
        message={
          activeSession.windowOpen
            ? strings.queue.fixes.siteSignInWaiting(target.displayName)
            : strings.queue.fixes.siteSignInCaptured(activeSession.capturedCount)
        }
      />
      {failed && <StatusMessage tone="danger" {...failed} />}
    </div>
  )
}

/** Each site's sign-in window and what it says once it ends. */
const SIGN_INS = {
  pixiv: {
    open: signInToPixiv,
    onDone: (handler: () => void) => onPixivAccountChanged((account) => account && handler()),
    onFailed: (handler: () => void) => onPixivSignInFailed(handler),
    label: strings.queue.fixes.signInToPixiv,
    waiting: strings.settings.signIns.waiting,
  },
  fanbox: {
    open: signInToFanbox,
    onDone: (handler: () => void) => onFanboxSignInChanged((signIn) => signIn && handler()),
    onFailed: (handler: () => void) => onFanboxSignInFailed(handler),
    label: strings.queue.fixes.signInToFanbox,
    waiting: strings.settings.signIns.fanboxWaiting,
  },
} as const

/** Sign In to Pixiv or to Fanbox: opens the site's sign-in window right here, rather than Settings, and tries again
 * (`onRetry`) once the window says it's signed in. A sign-in that fails says so, with Settings → Sign-Ins at hand. */
function SignInFix({ site, onRetry }: { site: keyof typeof SIGN_INS; onRetry?: () => void }) {
  const { navigate } = useAppActions()
  const signIn = SIGN_INS[site]
  const [waiting, setWaiting] = useState(false)
  const [failed, setFailed] = useState<string | null>(null)
  // The latest retry, so the event's listener, set up once, calls the one the row has now.
  const retry = useRef(onRetry)
  useEffect(() => {
    retry.current = onRetry
  }, [onRetry])

  useEffect(() => {
    if (!waiting) return
    const done = signIn.onDone(() => {
      setWaiting(false)
      retry.current?.()
    })
    const failure = signIn.onFailed(() => {
      setWaiting(false)
      setFailed(strings.queue.fixes.signInFailed)
    })
    return () => {
      void done.then((unlisten) => unlisten())
      void failure.then((unlisten) => unlisten())
    }
  }, [waiting, signIn])

  async function open() {
    setFailed(null)
    try {
      await signIn.open()
      setWaiting(true)
    } catch (caught) {
      setFailed(String(caught))
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap gap-2">
        <Button size="sm" onClick={() => void open()}>
          {signIn.label}
        </Button>
        {failed && (
          <Button size="sm" variant="ghost" onClick={() => navigate("settings", "settings-sign-ins")}>
            {strings.queue.fixes.signInSettings}
          </Button>
        )}
      </div>
      {waiting && <StatusMessage tone="neutral" message={signIn.waiting} />}
      {failed && <StatusMessage tone="danger" message={failed} />}
    </div>
  )
}

/** The password of an archive none of the known ones opened: the field and Unlock as a link's (`PasswordForm`), then
 * the download retries with it, which only unpacks. It's never added to Settings' list; the line under the field says
 * whether it's kept as a past password (Save Past Passwords). */
function EnterArchivePassword({ onEnter }: { onEnter: (password: string) => void }) {
  const { navigate } = useAppActions()
  const { data: options } = useDownloadOptions()

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex flex-wrap items-center gap-2">
        <PasswordForm size="sm" autoFocus={false} onUnlock={onEnter} />
        <Button size="sm" variant="ghost" onClick={() => navigate("settings", "settings-passwords")}>
          {strings.queue.fixes.passwordSettings}
        </Button>
      </div>
      {options && (
        <p className="text-xs text-fg-muted">
          {options.savePastPasswords
            ? strings.queue.fixes.archivePasswordKept
            : strings.queue.fixes.archivePasswordNotKept}
        </p>
      )}
    </div>
  )
}

/**
 * Downloads Tsundoku's own copy of a tool, the latest one, then tries again when the caller can: gallery-dl for a
 * post of images, Deno from the preview card's warning. With `updateOwnCopy` (gallery-dl only), a copy that's already
 * Tsundoku's is updated instead, downloaded only when a newer one exists.
 */
export function InstallTool({
  tool,
  label,
  updateOwnCopy = false,
  onDone,
}: {
  tool: ToolId
  label: string
  updateOwnCopy?: boolean
  onDone?: () => void
}) {
  const { data: tools } = useToolsOverview()
  const storeToolStatus = useStoreToolStatus()
  const [installing, setInstalling] = useState(false)
  const [outcome, setOutcome] = useState<(ErrorDescription & { tone: "success" | "danger" }) | null>(null)
  const current = tools?.tools.find((each) => each.id === tool)
  const isOwnCopy = current?.setup === "managed"

  async function install() {
    setInstalling(true)
    setOutcome(null)
    try {
      const installed =
        updateOwnCopy && isOwnCopy && tool === "galleryDl" ? await updateGalleryDl() : await installTool(tool)
      storeToolStatus(installed)
      if (onDone) onDone()
      else setOutcome({ tone: "success", message: strings.queue.fixes.installed })
    } catch (error) {
      if (!isCancelled(error)) setOutcome({ tone: "danger", ...describeToolError(error, tool, current) })
    } finally {
      setInstalling(false)
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap gap-2">
        <Button size="sm" loading={installing} onClick={() => void install()}>
          {label}
        </Button>
      </div>
      {outcome && <StatusMessage {...outcome} />}
    </div>
  )
}

function UpdateYtDlp() {
  const { data: tools } = useToolsOverview()
  const storeToolStatus = useStoreToolStatus()
  const storeYtDlpChannel = useStoreYtDlpChannel()
  const [updating, setUpdating] = useState(false)
  const [outcome, setOutcome] = useState<(ErrorDescription & { tone: "success" | "danger" }) | null>(null)
  const ytDlp = tools?.tools.find((tool) => tool.id === "ytDlp")
  const canTryNightly = ytDlp?.setup === "managed" && tools?.ytDlpChannel === "stable"

  async function update(toNightly: boolean) {
    setUpdating(true)
    setOutcome(null)
    try {
      if (toNightly) {
        await setYtDlpChannel("nightly")
        storeYtDlpChannel("nightly")
      }
      const updated = await updateYtDlp()
      storeToolStatus(updated)
      setOutcome({ tone: "success", message: strings.queue.fixes.updated(updated.version) })
    } catch (error) {
      if (!isCancelled(error)) setOutcome({ tone: "danger", ...describeToolError(error, "ytDlp") })
    } finally {
      setUpdating(false)
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap gap-2">
        <Button size="sm" loading={updating} onClick={() => void update(false)}>
          {strings.queue.fixes.updateYtDlp}
        </Button>
        {canTryNightly && (
          <Button size="sm" variant="ghost" disabled={updating} onClick={() => void update(true)}>
            {strings.queue.fixes.tryNightly}
          </Button>
        )}
      </div>
      {outcome && <StatusMessage {...outcome} />}
    </div>
  )
}
