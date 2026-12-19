import { useEffect, useId, useRef, useState, type FormEvent } from "react"
import { ChevronDown, ChevronRight, ClipboardPaste } from "lucide-react"
import { clipboardText, relinkDownload } from "../api"
import type { QueueItem } from "../bindings/QueueItem"
import { describeDownloadError, type ErrorDescription } from "../errors"
import { relinkSummaryLine, validateExtraHeaders, validateRelinkUrl } from "../relink"
import { strings } from "../strings"
import { Button } from "./Button"
import { TextInput } from "./Field"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

interface RelinkDialogProps {
  item: QueueItem
  onClose: () => void
}

/** Modal dialog for refreshing an expired or broken single-file download URL while keeping partial bytes on disk. */
export function RelinkDialog({ item, onClose }: RelinkDialogProps) {
  const [url, setUrl] = useState("")
  const [headersOpen, setHeadersOpen] = useState(false)
  const [cookie, setCookie] = useState("")
  const [referer, setReferer] = useState("")
  const [extraHeaders, setExtraHeaders] = useState("")
  const [validationError, setValidationError] = useState<string | null>(null)
  const [headerError, setHeaderError] = useState<string | null>(null)
  const [serverError, setServerError] = useState<ErrorDescription | null>(null)
  const [submitting, setSubmitting] = useState(false)

  const urlInputRef = useRef<HTMLInputElement>(null)
  const titleId = useId()
  const urlId = useId()
  const cookieId = useId()
  const refererId = useId()
  const extraHeadersId = useId()
  const text = strings.queue.relink

  useEffect(() => {
    urlInputRef.current?.focus()
  }, [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !submitting) {
        event.preventDefault()
        onClose()
      }
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [onClose, submitting])

  async function pasteFromClipboard() {
    const raw = await clipboardText().catch(() => null)
    if (!raw) return
    const first =
      raw
        .split(/\r?\n/)
        .map((line) => line.trim())
        .find((line) => line.length > 0) ?? ""
    if (!first) return
    setUrl(first)
    setValidationError(validateRelinkUrl(first))
    if (serverError) setServerError(null)
    urlInputRef.current?.focus()
  }

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (submitting) return
    const nextUrlError = validateRelinkUrl(url)
    const nextHeaderError = headersOpen || extraHeaders.trim() ? validateExtraHeaders(extraHeaders) : null
    setValidationError(nextUrlError)
    setHeaderError(nextHeaderError)
    setServerError(null)
    if (nextUrlError || nextHeaderError) return

    setSubmitting(true)
    try {
      await relinkDownload(item.id, {
        url: url.trim(),
        cookie: cookie.trim() || null,
        referer: referer.trim() || null,
        extraHeaders: extraHeaders.trim() || null,
      })
      onClose()
    } catch (caught: unknown) {
      setServerError(describeDownloadError(caught))
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-bg-subtle/75 p-4 backdrop-blur-xs"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !submitting) onClose()
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onSubmit={(event) => void submit(event)}
        className="flex w-md max-w-[calc(100vw-2rem)] flex-col gap-3 rounded-md border border-line-strong bg-bg p-5 shadow-lg"
      >
        <div className="flex flex-col gap-1">
          <h2 id={titleId} className="text-base font-semibold text-fg">
            {text.title}
          </h2>
          <p className="truncate text-xs font-medium text-fg-secondary" data-tooltip={item.video.title}>
            {item.video.title}
          </p>
          <p className="text-xs text-fg-muted">{relinkSummaryLine(item)}</p>
        </div>

        <div className="flex flex-col gap-1.5">
          <label htmlFor={urlId} className="text-xs font-medium text-fg-secondary">
            {text.urlLabel}
          </label>
          <div className="flex items-center gap-2">
            <TextInput
              id={urlId}
              ref={urlInputRef}
              value={url}
              disabled={submitting}
              placeholder={text.urlPlaceholder}
              onChange={(event) => {
                const next = event.target.value
                setUrl(next)
                if (validationError) setValidationError(validateRelinkUrl(next))
                if (serverError) setServerError(null)
              }}
              className="min-w-0 flex-1"
            />
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={submitting}
              onClick={() => void pasteFromClipboard()}
            >
              <ClipboardPaste size={14} />
              {text.paste}
            </Button>
          </div>
          {validationError && <p className="text-xs text-danger">{validationError}</p>}
        </div>

        <div className="flex flex-col gap-2 rounded-md border border-line bg-bg-subtle/60 p-3">
          <button
            type="button"
            className="flex items-center gap-1.5 text-left text-xs font-medium text-fg-secondary hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
            aria-expanded={headersOpen}
            disabled={submitting}
            onClick={() => setHeadersOpen((open) => !open)}
          >
            {headersOpen ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
            {text.headersToggle}
          </button>
          {headersOpen && (
            <div className="flex flex-col gap-2.5 pt-1">
              <p className="text-xs text-fg-muted">{text.headersNote}</p>
              <div className="flex flex-col gap-1">
                <label htmlFor={cookieId} className="text-xs font-medium text-fg-secondary">
                  {text.cookieLabel}
                </label>
                <TextInput
                  id={cookieId}
                  value={cookie}
                  disabled={submitting}
                  placeholder={text.cookiePlaceholder}
                  onChange={(event) => {
                    setCookie(event.target.value)
                    if (serverError) setServerError(null)
                  }}
                />
              </div>
              <div className="flex flex-col gap-1">
                <label htmlFor={refererId} className="text-xs font-medium text-fg-secondary">
                  {text.refererLabel}
                </label>
                <TextInput
                  id={refererId}
                  value={referer}
                  disabled={submitting}
                  placeholder={text.refererPlaceholder}
                  onChange={(event) => {
                    setReferer(event.target.value)
                    if (serverError) setServerError(null)
                  }}
                />
              </div>
              <div className="flex flex-col gap-1">
                <label htmlFor={extraHeadersId} className="text-xs font-medium text-fg-secondary">
                  {text.extraHeadersLabel}
                </label>
                <textarea
                  id={extraHeadersId}
                  rows={3}
                  value={extraHeaders}
                  disabled={submitting}
                  placeholder={text.extraHeadersPlaceholder}
                  onChange={(event) => {
                    const next = event.target.value
                    setExtraHeaders(next)
                    if (headerError) setHeaderError(validateExtraHeaders(next))
                    if (serverError) setServerError(null)
                  }}
                  className={classes(
                    "w-full resize-y rounded-md border border-line-strong bg-bg px-3 py-1.5 font-mono text-xs text-fg placeholder:text-fg-muted",
                    "focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-50",
                  )}
                />
                <p className="text-xs text-fg-muted">{text.extraHeadersHint}</p>
                {headerError && <p className="text-xs text-danger">{headerError}</p>}
              </div>
            </div>
          )}
        </div>

        {serverError && <StatusMessage tone="danger" {...serverError} />}

        <div className="flex justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" disabled={submitting} onClick={onClose}>
            {strings.dialogs.cancel}
          </Button>
          <Button type="submit" variant="primary" loading={submitting} disabled={submitting || !url.trim()}>
            {submitting ? text.submitting : text.submit}
          </Button>
        </div>
      </form>
    </div>
  )
}
