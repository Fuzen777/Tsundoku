import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react"
import { createPortal } from "react-dom"
import { FileSearch, Loader2 } from "lucide-react"
import { addPageFiles, lookForPageFiles } from "../api"
import type { PageFiles } from "../bindings/PageFiles"
import { describeDownloadError, describePreviewError, type ErrorDescription } from "../errors"
import { pageListFiles } from "../pageFiles"
import { strings } from "../strings"
import { useOfferToast } from "../undo"
import { Button } from "./Button"
import { EmptyState } from "./EmptyState"
import { TextInput } from "./Field"
import { ToggleButton } from "./SegmentedControl"
import { SharedFilesList } from "./SharedFilesList"
import { StatusMessage } from "./StatusMessage"

const text = strings.pageFiles

type Look = { stage: "looking" } | { stage: "failed"; error: ErrorDescription } | { stage: "found"; page: PageFiles }

interface PageFilesPickerProps {
  /** The link whose page no tool reads. */
  link: string
  /** Its ID in Pending, which it leaves once its files are added; null from the preview card. */
  pendingId: number | null
  onClose: () => void
  /** What was picked is added; the dialog has closed. */
  onAdded?: () => void
}

/**
 * Look for Files on This Page: the page's files and supported links, read as the dialog opens, to tick by type or one by
 * one. Nothing is ticked at first, since a page holds a lot that isn't wanted. What's picked goes to Pending in one
 * package, named after the page.
 */
export function PageFilesPicker({ link, pendingId, onClose, onAdded }: PageFilesPickerProps) {
  const [look, setLook] = useState<Look>({ stage: "looking" })
  const [attempt, setAttempt] = useState(0)
  const [picked, setPicked] = useState<ReadonlySet<number>>(new Set())
  const [groupByType, setGroupByType] = useState(true)
  const [packageName, setPackageName] = useState("")
  const [adding, setAdding] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const offerToast = useOfferToast()
  const dialog = useRef<HTMLFormElement>(null)
  const titleId = useId()
  const packageId = useId()

  useEffect(() => {
    let open = true
    lookForPageFiles(link).then(
      (page) => {
        if (!open) return
        setLook({ stage: "found", page })
        setPackageName(page.title)
      },
      (caught: unknown) => {
        if (open) setLook({ stage: "failed", error: describePreviewError(caught) })
      },
    )
    return () => {
      open = false
    }
  }, [link, attempt])

  useEffect(() => dialog.current?.focus(), [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.defaultPrevented || adding) return
      event.preventDefault()
      onClose()
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [adding, onClose])

  const page = look.stage === "found" ? look.page : null
  const files = useMemo(() => pageListFiles(page?.items ?? []), [page])
  const canAdd = page !== null && picked.size > 0 && packageName.trim() !== "" && !adding

  async function add(event: FormEvent) {
    event.preventDefault()
    if (!page || !canAdd) return
    setAdding(true)
    setError(null)
    try {
      const urls = page.items.filter((_, index) => picked.has(index)).map((item) => item.url)
      const added = await addPageFiles({ link, pendingId, urls, packageName: packageName.trim() })
      offerToast({ message: text.added(added.added, added.torrents, added.alreadyHere) })
      onClose()
      onAdded?.()
    } catch (caught: unknown) {
      setError(describeDownloadError(caught))
      setAdding(false)
    }
  }

  const tryAgain = () => {
    setLook({ stage: "looking" })
    setAttempt((count) => count + 1)
  }

  return createPortal(
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4 backdrop-blur-xs"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !adding) onClose()
      }}
    >
      <form
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onSubmit={(event) => void add(event)}
        className="flex h-[min(44rem,85vh)] w-3xl max-w-[calc(100vw-2rem)] flex-col gap-3 rounded-md border border-line-strong bg-bg p-5 shadow-lg outline-none"
      >
        <div className="flex min-w-0 flex-col gap-0.5">
          <h2 id={titleId} className="truncate text-base font-semibold text-fg" data-tooltip={page?.title}>
            {page?.title ?? text.title}
          </h2>
          <p className="truncate text-xs text-fg-secondary" data-tooltip={page?.url ?? link}>
            {page ? text.summary(page.site, page.items.length) : link}
          </p>
        </div>
        {look.stage === "looking" && (
          <p className="flex flex-1 items-center justify-center gap-2 text-fg-secondary">
            <Loader2 size={16} className="motion-safe:animate-spin" aria-hidden />
            {text.looking}
          </p>
        )}
        {look.stage === "failed" && (
          <div className="flex-1">
            <StatusMessage tone="danger" {...look.error}>
              <Button size="sm" variant="secondary" onClick={tryAgain}>
                {text.tryAgain}
              </Button>
            </StatusMessage>
          </div>
        )}
        {page &&
          (files.length === 0 ? (
            <div className="flex-1">
              <EmptyState icon={FileSearch} title={text.noneTitle} body={page.fromBrowser ? text.none : text.noneSignedOut} />
            </div>
          ) : (
            <SharedFilesList
              files={files}
              picked={picked}
              leftOut={null}
              downloadedBefore={false}
              disabled={adding}
              groupByType={groupByType}
              fill
              controls={
                <ToggleButton
                  label={strings.sharedFiles.groupByType}
                  hint={strings.sharedFiles.groupByTypeHint}
                  pressed={groupByType}
                  onChange={setGroupByType}
                />
              }
              onChange={setPicked}
            />
          ))}
        {error && <StatusMessage tone="danger" {...error} />}
        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-line pt-3">
          {files.length > 0 && (
            <label htmlFor={packageId} className="mr-auto flex min-w-0 flex-1 items-center gap-2 text-xs text-fg-secondary">
              <span data-tooltip={text.packageHint}>{text.package}</span>
              <TextInput
                id={packageId}
                className="max-w-80 min-w-32 flex-1"
                value={packageName}
                disabled={adding}
                onChange={(event) => setPackageName(event.target.value)}
              />
            </label>
          )}
          <Button type="button" variant="ghost" disabled={adding} onClick={onClose}>
            {text.cancel}
          </Button>
          <Button type="submit" variant="primary" disabled={!canAdd} loading={adding}>
            {text.add(picked.size)}
          </Button>
        </div>
      </form>
    </div>,
    document.body,
  )
}
