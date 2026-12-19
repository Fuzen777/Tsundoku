import { useEffect, useState } from "react"
import { Globe } from "lucide-react"
import { useQueryClient } from "@tanstack/react-query"
import {
  cancelSiteSignIn,
  checkPixivMessages,
  chooseCookiesFile,
  finishSiteSignIn,
  focusSiteSignIn,
  importSiteCookies,
  navigateSiteSignIn,
  onFanboxSignInChanged,
  onFanboxSignInFailed,
  onPixivSignInFailed,
  queryKeys,
  removeSiteSignIn,
  renameSiteSignIn,
  signInToFanbox,
  signInToPixiv,
  signOutOfFanbox,
  signOutOfPixiv,
  startSiteSignIn,
} from "../../api"
import type { AccountError } from "../../bindings/AccountError"
import type { SiteSignIn } from "../../bindings/SiteSignIn"
import type { SiteSignInSessionState } from "../../bindings/SiteSignInSessionState"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { SiteIcon } from "../../components/SiteIcon"
import { StatusMessage } from "../../components/StatusMessage"
import type { ErrorDescription } from "../../errors"
import { formatTimeAgo } from "../../format"
import { useActiveSiteSignIn, useFanboxSignIn, usePixivAccount, usePixivWarning, useSiteSignIns } from "../../queries"
import { describeSiteSignInError, isDistinctLabel } from "../../siteSignIns"
import { strings } from "../../strings"

const text = strings.settings.signIns

/**
 * Sign-ins Tsundoku keeps itself, for sites a browser's cookies can't open: Pixiv's. Sign In opens Pixiv's login page in
 * a window of Tsundoku's (`accounts.rs`); the app's event updates the line once it's done, and a failure says why
 * under it. While the window is open, the line says to finish there. Signed in, a line under it tells the check of
 * Pixiv's messages for a warning (`pixiv_messages.rs`), with Check Now.
 */
export function SignInsSection() {
  const queryClient = useQueryClient()
  const { data: account } = usePixivAccount()
  const [waiting, setWaiting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    const failed = onPixivSignInFailed((failure) => {
      setWaiting(false)
      setError(describeAccountError(failure))
    })
    return () => void failed.then((unlisten) => unlisten())
  }, [])

  async function signIn() {
    setError(null)
    try {
      await signInToPixiv()
      setWaiting(true)
    } catch (caught) {
      setError(String(caught))
    }
  }

  async function signOut() {
    setError(null)
    setWaiting(false)
    try {
      await signOutOfPixiv()
      queryClient.setQueryData(queryKeys.pixivAccount, null)
    } catch (caught) {
      setError(isAccountError(caught) ? describeAccountError(caught) : String(caught))
    }
  }

  return (
    <Section title={text.title}>
      <SiteSignInsCard />
      <Card className="mt-3 flex flex-col gap-3 p-4">
        <div className="flex items-center gap-3">
          <div className="min-w-0 flex-1">
            <p className="font-medium">{text.pixiv}</p>
            <p className="truncate text-fg-secondary">
              {account ? text.signedInAs(account.name, account.account) : text.signedOut}
            </p>
          </div>
          {account ? (
            <Button size="sm" onClick={() => void signOut()}>
              {text.signOut}
            </Button>
          ) : (
            <Button size="sm" variant="primary" onClick={() => void signIn()}>
              {text.signIn}
            </Button>
          )}
        </div>
        <p className="text-xs text-fg-muted">{text.pixivHint}</p>
        {waiting && !account && <StatusMessage tone="neutral" message={text.waiting} />}
        {error && <StatusMessage tone="danger" message={error} />}
        {account && <WarningCheck onSignIn={() => void signIn()} />}
      </Card>
      <FanboxSignInCard />
    </Section>
  )
}

/** Fanbox's line: signed in or not, with Sign In, Sign In Again and Sign Out, which manage Fanbox's own session
 * (`accounts.rs`). Signing out of Fanbox leaves Pixiv signed in; signing out of Pixiv signs out of Fanbox too, as
 * both live in that window's profile. */
function FanboxSignInCard() {
  const queryClient = useQueryClient()
  const { data: fanboxSignIn } = useFanboxSignIn()
  const [waiting, setWaiting] = useState(false)
  const [error, setError] = useState<{ message: string; detail?: string } | null>(null)

  useEffect(() => {
    const changed = onFanboxSignInChanged((signIn) => {
      if (signIn !== null) setWaiting(false)
    })
    const failed = onFanboxSignInFailed((reason) => {
      setWaiting(false)
      setError({ message: text.fanboxFailed, detail: reason })
    })
    return () => {
      void changed.then((unlisten) => unlisten())
      void failed.then((unlisten) => unlisten())
    }
  }, [])

  async function startSignIn() {
    setError(null)
    try {
      await signInToFanbox()
      setWaiting(true)
    } catch (caught) {
      setError({ message: text.fanboxFailed, detail: String(caught) })
    }
  }

  async function signOut() {
    setError(null)
    setWaiting(false)
    try {
      await signOutOfFanbox()
      queryClient.setQueryData(queryKeys.fanboxSignIn, null)
    } catch (caught) {
      setError({ message: text.fanboxFailed, detail: String(caught) })
    }
  }

  return (
    <Card className="mt-3 flex flex-col gap-3 p-4">
      <div className="flex items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="font-medium">{text.fanbox}</p>
          <p className="truncate text-fg-secondary">{fanboxSignIn ? text.fanboxSignedIn : text.signedOut}</p>
        </div>
        {fanboxSignIn ? (
          <div className="flex shrink-0 items-center gap-2">
            <Button size="sm" variant="ghost" onClick={() => void startSignIn()}>
              {text.signInAgain}
            </Button>
            <Button size="sm" onClick={() => void signOut()}>
              {text.signOut}
            </Button>
          </div>
        ) : (
          <Button size="sm" variant="primary" onClick={() => void startSignIn()}>
            {text.signIn}
          </Button>
        )}
      </div>
      <p className="text-xs text-fg-muted">{text.fanboxHint}</p>
      {waiting && <StatusMessage tone="neutral" message={text.fanboxWaiting} />}
      {error && <StatusMessage tone="danger" {...error} />}
    </Card>
  )
}

/** Where the check of Pixiv's messages for a warning stands, with Check Now, under a divider. */
function WarningCheck({ onSignIn }: { onSignIn: () => void }) {
  const queryClient = useQueryClient()
  const { data: status } = usePixivWarning()
  const [failed, setFailed] = useState<string | null>(null)
  if (!status) return null

  async function checkNow() {
    setFailed(null)
    try {
      queryClient.setQueryData(queryKeys.pixivWarning, await checkPixivMessages())
    } catch (caught) {
      setFailed(String(caught))
    }
  }

  const line = status.checking
    ? text.checking
    : status.checkedAt === null
      ? text.notChecked
      : text.checked(formatTimeAgo(status.checkedAt / 1000))
  return (
    <div className="flex flex-col gap-2 border-t border-line pt-3">
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 text-fg-secondary">{status.warning ? text.warned : line}</p>
        <Button size="sm" variant="ghost" loading={status.checking} onClick={() => void checkNow()}>
          {text.checkNow}
        </Button>
      </div>
      <p className="text-xs text-fg-muted">{text.checkHint}</p>
      {status.problem?.kind === "notSignedIn" && (
        <StatusMessage tone="warning" message={text.notSignedIn}>
          <Button size="sm" onClick={onSignIn}>
            {text.signInAgain}
          </Button>
        </StatusMessage>
      )}
      {status.problem?.kind === "failed" && (
        <StatusMessage tone="warning" message={text.checkFailed} detail={status.problem.detail} />
      )}
      {failed && <StatusMessage tone="danger" message={text.checkFailed} detail={failed} />}
    </div>
  )
}

function SiteSignInsCard() {
  const queryClient = useQueryClient()
  const { data: signIns = [] } = useSiteSignIns()
  const { data: activeSession = null } = useActiveSiteSignIn()
  const [panel, setPanel] = useState<"web" | "import" | null>(null)
  const [targetId, setTargetId] = useState<string | null>(null)
  const [siteUrl, setSiteUrl] = useState("")
  const [siteDomainOverride, setSiteDomainOverride] = useState("")
  const [labelInput, setLabelInput] = useState("")
  const [importPath, setImportPath] = useState<string | null>(null)
  const [renamingId, setRenamingId] = useState<string | null>(null)
  const [renameValue, setRenameValue] = useState("")
  const [busy, setBusy] = useState<"opening" | "navigating" | "saving" | "importing" | null>(null)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  function refreshCaches() {
    void queryClient.invalidateQueries({ queryKey: queryKeys.siteSignIns })
    void queryClient.invalidateQueries({ queryKey: queryKeys.activeSiteSignIn })
    void queryClient.invalidateQueries({ queryKey: queryKeys.browserCookieSources })
    void queryClient.invalidateQueries({ queryKey: queryKeys.supportedSites })
  }

  function openWebForm(entry?: SiteSignIn) {
    setError(null)
    setNotice(null)
    setPanel("web")
    setTargetId(entry?.id ?? null)
    setSiteDomainOverride(entry?.site ?? "")
    setSiteUrl(entry ? `https://${entry.site}/` : "")
    setLabelInput(entry ? entry.label : "")
  }

  async function openImportForm(entry?: SiteSignIn) {
    setError(null)
    setNotice(null)
    const picked = await chooseCookiesFile(text.chooseCookiesFileTitle, text.cookiesFileFilter)
    if (!picked && !entry) return
    setPanel("import")
    setTargetId(entry?.id ?? null)
    setSiteDomainOverride(entry?.site ?? "")
    setLabelInput(entry ? entry.label : "")
    setImportPath(picked)
  }

  function closePanel() {
    setPanel(null)
    setTargetId(null)
  }

  async function startWebSignIn() {
    setError(null)
    setNotice(null)
    setBusy("opening")
    try {
      const session = await startSiteSignIn({
        url: siteUrl,
        site: siteDomainOverride || null,
        label: labelInput || null,
        existingId: targetId,
      })
      queryClient.setQueryData(queryKeys.activeSiteSignIn, session)
      closePanel()
    } catch (caught) {
      setError(describeSiteSignInError(caught))
    } finally {
      setBusy(null)
    }
  }

  async function saveActiveSession() {
    setError(null)
    setNotice(null)
    setBusy("saving")
    try {
      const saved = await finishSiteSignIn()
      queryClient.setQueryData(queryKeys.activeSiteSignIn, null)
      refreshCaches()
      setNotice(text.siteSignInSaved(saved.label))
    } catch (caught) {
      setError(describeSiteSignInError(caught))
    } finally {
      setBusy(null)
    }
  }

  async function discardActiveSession() {
    setError(null)
    try {
      await cancelSiteSignIn()
      queryClient.setQueryData(queryKeys.activeSiteSignIn, null)
    } catch (caught) {
      setError(describeSiteSignInError(caught))
    }
  }

  async function pickImportFile() {
    const picked = await chooseCookiesFile(text.chooseCookiesFileTitle, text.cookiesFileFilter)
    if (picked) setImportPath(picked)
  }

  async function runImport() {
    if (!importPath) {
      setError({ message: text.siteErrors.chooseFileFirst })
      return
    }
    setError(null)
    setNotice(null)
    setBusy("importing")
    try {
      const saved = await importSiteCookies({
        path: importPath,
        site: siteDomainOverride || null,
        label: labelInput || null,
        existingId: targetId,
      })
      refreshCaches()
      closePanel()
      setImportPath(null)
      setNotice(text.siteSignInSaved(saved.label))
    } catch (caught) {
      setError(describeSiteSignInError(caught))
    } finally {
      setBusy(null)
    }
  }

  async function saveRename(entry: SiteSignIn) {
    setError(null)
    try {
      await renameSiteSignIn(entry.id, renameValue)
      setRenamingId(null)
      refreshCaches()
    } catch (caught) {
      setError(describeSiteSignInError(caught))
    }
  }

  async function removeEntry(entry: SiteSignIn) {
    setError(null)
    setNotice(null)
    try {
      await removeSiteSignIn(entry.id)
      refreshCaches()
      setNotice(text.siteSignInRemoved(entry.label))
    } catch (caught) {
      setError(describeSiteSignInError(caught))
    }
  }

  return (
    <Card className="flex flex-col gap-3 p-4">
      <div className="flex flex-wrap items-start gap-3">
        <div className="min-w-0 flex-1 basis-64">
          <p className="font-medium">{text.siteSignIns}</p>
          <p className="text-xs text-fg-muted">{text.siteSignInsHint}</p>
        </div>
        <div className="flex shrink-0 flex-wrap items-center gap-2">
          <Button size="sm" variant="primary" onClick={() => openWebForm()}>
            {text.signInToSite}
          </Button>
          <Button size="sm" onClick={() => void openImportForm()}>
            {text.importCookiesFile}
          </Button>
        </div>
      </div>

      {activeSession && (
        <ActiveSiteSessionBanner
          session={activeSession}
          busy={busy}
          onNavigate={async (url) => {
            setError(null)
            setBusy("navigating")
            try {
              const updated = await navigateSiteSignIn(url)
              queryClient.setQueryData(queryKeys.activeSiteSignIn, updated)
            } catch (caught) {
              setError(describeSiteSignInError(caught))
            } finally {
              setBusy(null)
            }
          }}
          onFocus={() => {
            void focusSiteSignIn().catch((caught) => setError(describeSiteSignInError(caught)))
          }}
          onSave={() => void saveActiveSession()}
          onCancel={() => void discardActiveSession()}
        />
      )}

      {panel === "web" && (
        <div className="flex flex-col gap-2.5 rounded-md border border-line bg-surface p-3">
          <div className="grid gap-2.5 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <label htmlFor="site-sign-in-url" className="text-xs font-medium text-fg-secondary">
                {text.siteUrlLabel}
              </label>
              <TextInput
                id="site-sign-in-url"
                className="font-mono"
                placeholder={text.siteUrlPlaceholder}
                value={siteUrl}
                onChange={(event) => setSiteUrl(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && siteUrl.trim()) {
                    event.preventDefault()
                    void startWebSignIn()
                  }
                }}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label htmlFor="site-sign-in-label" className="text-xs font-medium text-fg-secondary">
                {text.labelFieldLabel}
              </label>
              <TextInput
                id="site-sign-in-label"
                placeholder={text.labelPlaceholder}
                value={labelInput}
                onChange={(event) => setLabelInput(event.target.value)}
              />
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="primary"
              loading={busy === "opening"}
              disabled={!siteUrl.trim()}
              onClick={() => void startWebSignIn()}
            >
              {text.openSignInWindow}
            </Button>
            <Button size="sm" variant="ghost" onClick={closePanel}>
              {text.cancelAction}
            </Button>
          </div>
        </div>
      )}

      {panel === "import" && (
        <div className="flex flex-col gap-2.5 rounded-md border border-line bg-surface p-3">
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" onClick={() => void pickImportFile()}>
              {text.chooseFileButton}
            </Button>
            <span className="min-w-0 flex-1 truncate font-mono text-xs text-fg-secondary">
              {importPath ? text.chosenFileLabel(importPath) : text.siteErrors.chooseFileFirst}
            </span>
          </div>
          <div className="grid gap-2.5 sm:grid-cols-2">
            <div className="flex flex-col gap-1">
              <label htmlFor="import-site-domain" className="text-xs font-medium text-fg-secondary">
                {text.siteDomainOptionalLabel}
              </label>
              <TextInput
                id="import-site-domain"
                className="font-mono"
                placeholder={text.siteDomainOptionalPlaceholder}
                value={siteDomainOverride}
                onChange={(event) => setSiteDomainOverride(event.target.value)}
              />
            </div>
            <div className="flex flex-col gap-1">
              <label htmlFor="import-site-label" className="text-xs font-medium text-fg-secondary">
                {text.labelFieldLabel}
              </label>
              <TextInput
                id="import-site-label"
                placeholder={text.labelPlaceholder}
                value={labelInput}
                onChange={(event) => setLabelInput(event.target.value)}
              />
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="primary"
              loading={busy === "importing"}
              disabled={!importPath}
              onClick={() => void runImport()}
            >
              {text.importAction}
            </Button>
            <Button size="sm" variant="ghost" onClick={closePanel}>
              {text.cancelAction}
            </Button>
          </div>
        </div>
      )}

      {error && <StatusMessage tone="danger" {...error} />}
      {notice && <StatusMessage tone="success" message={notice} />}

      <div className="flex flex-col gap-2 border-t border-line pt-3">
        {signIns.length === 0 ? (
          <p className="text-xs text-fg-muted">{text.emptySiteSignIns}</p>
        ) : (
          signIns.map((entry) => (
            <div
              key={entry.id}
              className="flex flex-wrap items-center gap-3 rounded-md border border-line bg-surface px-3 py-2"
            >
              <SiteIcon
                page={`https://${entry.site}/`}
                site={entry.site}
                className="size-4"
                fallback={<Globe size={16} className="shrink-0 text-fg-muted" />}
              />
              <div className="min-w-0 flex-1 basis-48">
                {renamingId === entry.id ? (
                  <div className="flex flex-wrap items-center gap-1.5">
                    <TextInput
                      aria-label={text.labelFieldLabel}
                      className="w-48"
                      value={renameValue}
                      onChange={(event) => setRenameValue(event.target.value)}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") {
                          event.preventDefault()
                          void saveRename(entry)
                        } else if (event.key === "Escape") {
                          setRenamingId(null)
                        }
                      }}
                    />
                    <Button size="sm" variant="primary" onClick={() => void saveRename(entry)}>
                      {text.saveNameAction}
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setRenamingId(null)}>
                      {text.cancelAction}
                    </Button>
                  </div>
                ) : (
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="truncate font-medium">{entry.label}</span>
                    {isDistinctLabel(entry) && (
                      <span className="truncate font-mono text-xs text-fg-secondary">{entry.site}</span>
                    )}
                    <span className="rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
                      {entry.kind === "builtIn" ? text.builtInBadge : text.importedBadge}
                    </span>
                  </div>
                )}
                <p className="text-xs text-fg-muted">
                  {text.cookieCount(entry.cookieCount)} · {text.updatedAgo(formatTimeAgo(entry.updatedAt / 1000))}
                </p>
              </div>
              <div className="flex shrink-0 flex-wrap items-center gap-1">
                <Button size="sm" variant="ghost" onClick={() => openWebForm(entry)}>
                  {text.refreshAction}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void openImportForm(entry)}>
                  {text.replaceAction}
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setRenamingId(entry.id)
                    setRenameValue(entry.label)
                  }}
                >
                  {text.renameAction}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void removeEntry(entry)}>
                  {text.removeAction}
                </Button>
              </div>
            </div>
          ))
        )}
      </div>
    </Card>
  )
}

function ActiveSiteSessionBanner({
  session,
  busy,
  onNavigate,
  onFocus,
  onSave,
  onCancel,
}: {
  session: SiteSignInSessionState
  busy: "opening" | "navigating" | "saving" | "importing" | null
  onNavigate: (url: string) => Promise<void>
  onFocus: () => void
  onSave: () => void
  onCancel: () => void
}) {
  const [navEdit, setNavEdit] = useState<{ baseUrl: string; value: string } | null>(null)
  const navUrl = navEdit && navEdit.baseUrl === session.url ? navEdit.value : session.url

  return (
    <div className="flex flex-col gap-2.5 rounded-md border border-line bg-surface p-3">
      <p className="text-xs text-fg-secondary">
        {session.windowOpen
          ? text.activeWindowNotice(session.site)
          : text.closedWindowCaptured(session.site, session.capturedCount)}
      </p>
      {session.windowOpen && (
        <div className="flex flex-wrap items-center gap-2">
          <TextInput
            aria-label={text.navigateUrlLabel}
            placeholder={text.navigateUrlPlaceholder}
            className="min-w-48 flex-1 font-mono"
            value={navUrl}
            onChange={(event) => setNavEdit({ baseUrl: session.url, value: event.target.value })}
            onKeyDown={(event) => {
              if (event.key === "Enter" && navUrl.trim()) {
                event.preventDefault()
                void onNavigate(navUrl)
              }
            }}
          />
          <Button
            size="sm"
            loading={busy === "navigating"}
            disabled={!navUrl.trim()}
            onClick={() => void onNavigate(navUrl)}
          >
            {text.goAction}
          </Button>
          <Button size="sm" variant="ghost" onClick={onFocus}>
            {text.showWindowAction}
          </Button>
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="primary" loading={busy === "saving"} onClick={onSave}>
          {text.saveSignInAction}
        </Button>
        <Button size="sm" variant="ghost" onClick={onCancel}>
          {session.windowOpen ? text.cancelAction : text.discardAction}
        </Button>
      </div>
    </div>
  )
}

function isAccountError(value: unknown): value is AccountError {
  return typeof value === "object" && value !== null && "kind" in value
}

function describeAccountError(error: AccountError): string {
  return text.errors[error.kind]
}
