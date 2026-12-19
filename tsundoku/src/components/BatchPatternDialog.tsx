import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react"
import { HelpCircle, Package, X } from "lucide-react"
import { addPendingLinks, confirmWithUser, createPackage } from "../api"
import {
  BATCH_CONFIRM_OVER,
  expandBatchPattern,
  previewBatchPattern,
  type BatchPatternError,
} from "../batchPattern"
import { describeDownloadError, describePackageError, type ErrorDescription } from "../errors"
import { checkingTime } from "../linkFiles"
import { exactInactivePackage } from "../packages"
import { usePackages, usePresets } from "../queries"
import { strings } from "../strings"
import { useDebouncedValue } from "../useDebouncedValue"
import { Button } from "./Button"
import { TextInput } from "./Field"
import { IconButton } from "./IconButton"
import { StatusMessage } from "./StatusMessage"

const text = strings.addBar.batchPattern

function describePatternError(error: BatchPatternError): string | null {
  switch (error.kind) {
    case "empty":
      return null
    case "unclosedBracket":
      return text.errors.unclosedBracket(error.char)
    case "invalidRange":
      return text.errors.invalidRange(error.token)
    case "invalidStep":
      return text.errors.invalidStep(error.token)
    case "emptyBrace":
      return text.errors.emptyBrace(error.token)
    case "invalidUrl":
      return text.errors.invalidUrl
    case "tooMany":
      return text.errors.tooMany(error.count, error.max)
  }
}

interface BatchPatternDialogProps {
  onClose: () => void
  onAdded: () => void
}

/** Modal expanding URL templates (`[001-100]`, `[a-z]`, `{mp4,mkv}`) straight into Pending with optional package grouping. */
export function BatchPatternDialog({ onClose, onAdded }: BatchPatternDialogProps) {
  const { data: packagesOverview } = usePackages()
  const { data: presets } = usePresets()
  const defaultFolder = presets?.defaultFolder ?? ""

  const [template, setTemplate] = useState("")
  const [packageName, setPackageName] = useState("")
  const [showHelp, setShowHelp] = useState(false)
  const [submitting, setSubmitting] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)

  const inputRef = useRef<HTMLInputElement>(null)
  const titleId = useId()
  const urlId = useId()
  const packageId = useId()
  const datalistId = useId()

  const debouncedTemplate = useDebouncedValue(template, 150)
  const preview = useMemo(() => previewBatchPattern(debouncedTemplate), [debouncedTemplate])
  const liveCount = useMemo(() => {
    const result = previewBatchPattern(template)
    return result.ok ? result.total : null
  }, [template])

  const packageSuggestions = useMemo(() => {
    const seen = new Set<string>()
    const names: string[] = []
    for (const pkg of [...(packagesOverview?.active ?? []), ...(packagesOverview?.inactive ?? [])]) {
      const key = pkg.name.toLowerCase()
      if (!seen.has(key)) {
        seen.add(key)
        names.push(pkg.name)
      }
    }
    return names
  }, [packagesOverview])

  useEffect(() => {
    inputRef.current?.focus()
  }, [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || submitting) return
      event.preventDefault()
      onClose()
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [onClose, submitting])

  async function handleSubmit(event: FormEvent) {
    event.preventDefault()
    if (submitting) return
    setError(null)

    const expanded = expandBatchPattern(template)
    if (!expanded.ok) {
      const message = describePatternError(expanded.error)
      if (message) setError({ message })
      return
    }

    if (
      expanded.total > BATCH_CONFIRM_OVER &&
      !(await confirmWithUser({
        title: text.manyTitle(expanded.total),
        message: text.manyMessage(expanded.total, checkingTime(expanded.total)),
        confirmLabel: strings.addBar.files.addThem,
        cancelLabel: strings.dialogs.cancel,
      }))
    ) {
      return
    }

    setSubmitting(true)
    try {
      let assignedPackageId: number | null = null
      const trimmedPackage = packageName.trim()
      if (trimmedPackage.length > 0) {
        const activeMatch = packagesOverview?.active.find(
          (candidate) => candidate.name.toLowerCase() === trimmedPackage.toLowerCase(),
        )
        if (activeMatch) {
          assignedPackageId = activeMatch.id
        } else {
          const inactiveMatch = exactInactivePackage(packagesOverview?.inactive ?? [], trimmedPackage)
          const created = await createPackage(
            trimmedPackage,
            inactiveMatch?.baseFolder ?? defaultFolder,
            inactiveMatch?.subfolderByName ?? true,
            inactiveMatch?.id ?? null,
          ).catch((caught: unknown) => {
            throw describePackageError(caught)
          })
          assignedPackageId = created.id
        }
      }
      await addPendingLinks(expanded.urls, assignedPackageId)
      onAdded()
    } catch (caught: unknown) {
      if (caught && typeof caught === "object" && "message" in caught && typeof caught.message === "string") {
        setError(caught as ErrorDescription)
      } else {
        setError(describeDownloadError(caught))
      }
    } finally {
      setSubmitting(false)
    }
  }

  const patternErrorMessage = !preview.ok ? describePatternError(preview.error) : null

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-scrim p-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !submitting) onClose()
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onSubmit={(event) => void handleSubmit(event)}
        className="flex max-h-[calc(100vh-2rem)] w-full max-w-xl flex-col gap-4 overflow-y-auto rounded-lg border border-line-strong bg-bg p-5 shadow-xl"
      >
        <div className="flex items-center justify-between gap-2">
          <h2 id={titleId} className="text-base font-semibold text-fg">
            {text.title}
          </h2>
          <IconButton label={strings.addBar.close} icon={X} disabled={submitting} onClick={onClose} />
        </div>

        <div className="flex flex-col gap-1.5">
          <div className="flex items-center justify-between gap-2">
            <label htmlFor={urlId} className="text-xs font-medium text-fg-secondary">
              {text.urlLabel}
            </label>
            <Button
              size="sm"
              variant="ghost"
              aria-expanded={showHelp}
              onClick={() => setShowHelp((open) => !open)}
            >
              <HelpCircle size={14} aria-hidden />
              {text.syntaxHelp}
            </Button>
          </div>
          <TextInput
            ref={inputRef}
            id={urlId}
            value={template}
            disabled={submitting}
            placeholder={text.urlPlaceholder}
            onChange={(event) => {
              setTemplate(event.target.value)
              setError(null)
            }}
            className="w-full font-mono text-xs"
          />
          {showHelp && (
            <ul className="flex flex-col gap-0.5 rounded-md border border-line bg-surface px-3 py-2 text-xs text-fg-secondary">
              {text.syntaxExamples.map((example) => (
                <li key={example} className="font-mono">
                  {example}
                </li>
              ))}
            </ul>
          )}
        </div>

        {patternErrorMessage && <StatusMessage tone="danger" message={patternErrorMessage} />}

        {preview.ok && (
          <div className="flex flex-col gap-1.5 rounded-md border border-line bg-surface p-3">
            <div className="flex items-center justify-between gap-2 text-xs">
              <span className="font-semibold text-fg-secondary">{text.previewTitle}</span>
              <span className="font-medium text-fg tabular-nums">{text.linkCount(preview.total)}</span>
            </div>
            <ul className="flex max-h-48 flex-col gap-0.5 overflow-y-auto font-mono text-xs text-fg-secondary">
              {preview.head.map((url) => (
                <li key={url} className="truncate select-text" data-tooltip={url}>
                  {url}
                </li>
              ))}
              {preview.tail && (
                <>
                  <li className="text-fg-muted">…</li>
                  <li className="truncate select-text" data-tooltip={preview.tail}>
                    {preview.tail}
                  </li>
                </>
              )}
            </ul>
            {preview.total > BATCH_CONFIRM_OVER && (
              <p className="text-xs text-warning">{text.largeBatchHint(preview.total, BATCH_CONFIRM_OVER)}</p>
            )}
          </div>
        )}

        <div className="flex flex-col gap-1.5">
          <label htmlFor={packageId} className="flex items-center gap-1.5 text-xs font-medium text-fg-secondary">
            <Package size={14} aria-hidden />
            {text.packageLabel}
          </label>
          <TextInput
            id={packageId}
            list={datalistId}
            value={packageName}
            disabled={submitting}
            placeholder={text.packagePlaceholder}
            onChange={(event) => {
              setPackageName(event.target.value)
              setError(null)
            }}
            className="w-full"
          />
          <datalist id={datalistId}>
            {packageSuggestions.map((name) => (
              <option key={name} value={name} />
            ))}
          </datalist>
          <p className="text-xs text-fg-muted">{text.packageHint}</p>
        </div>

        {error && <StatusMessage tone="danger" {...error} />}

        <div className="flex justify-end gap-2 pt-1">
          <Button variant="ghost" disabled={submitting} onClick={onClose}>
            {strings.dialogs.cancel}
          </Button>
          <Button type="submit" variant="primary" loading={submitting} disabled={liveCount === null || submitting}>
            {liveCount !== null ? text.addButton(liveCount) : text.addEmpty}
          </Button>
        </div>
      </form>
    </div>
  )
}
