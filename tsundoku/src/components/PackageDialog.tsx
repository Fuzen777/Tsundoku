import { useEffect, useId, useRef, useState, type FormEvent } from "react"
import { Folder, History, Sparkles } from "lucide-react"
import { createPackage, editPackage, pickFolder } from "../api"
import type { Package } from "../bindings/Package"
import type { PackageEditSummary } from "../bindings/PackageEditSummary"
import { describeDownloadError, describePackageError, type ErrorDescription } from "../errors"
import { exactInactivePackage, matchingInactivePackages, resolvePackageFolder } from "../packages"
import { usePackages, usePresets } from "../queries"
import { strings } from "../strings"
import { Button } from "./Button"
import { Checkbox, TextInput } from "./Field"
import { StatusMessage } from "./StatusMessage"

type PackageDialogProps = (
  | {
      mode: "create"
      initialBaseFolder: string
      onCreated: (pkg: Package) => Promise<void> | void
      pkg?: never
      doneCount?: never
      runningCount?: never
      onSaved?: never
    }
  | {
      mode: "edit"
      pkg: Package
      doneCount: number
      runningCount: number
      onSaved: (summary: PackageEditSummary) => void
      initialBaseFolder?: never
      onCreated?: never
    }
) & {
  onClose: () => void
}

const text = strings.packages.dialog

/** Modal dialog for creating a package (with inactive-package resurrection autocomplete) or editing one. */
export function PackageDialog(props: PackageDialogProps) {
  const { mode, onClose } = props
  const { data: overview } = usePackages()
  const { data: presets } = usePresets()
  const defaultFolder = presets?.defaultFolder ?? ""

  const initialName = mode === "edit" ? props.pkg.name : ""
  const initialBase = mode === "edit" ? props.pkg.baseFolder : props.initialBaseFolder || defaultFolder
  const initialSubfolder = mode === "edit" ? props.pkg.subfolderByName : true

  const [name, setName] = useState(initialName)
  const [baseFolder, setBaseFolder] = useState(initialBase)
  const [subfolderByName, setSubfolderByName] = useState(initialSubfolder)
  const [resurrectId, setResurrectId] = useState<number | null>(null)
  const [confirmingDoneMove, setConfirmingDoneMove] = useState(false)
  const [error, setError] = useState<ErrorDescription | null>(null)
  const [submitting, setSubmitting] = useState(false)

  const nameRef = useRef<HTMLInputElement>(null)
  const titleId = useId()
  const nameId = useId()
  const folderId = useId()

  useEffect(() => {
    const input = nameRef.current
    if (!input) return
    input.focus()
    if (mode === "edit") input.select()
  }, [mode])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || submitting) return
      event.preventDefault()
      if (confirmingDoneMove) setConfirmingDoneMove(false)
      else onClose()
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [confirmingDoneMove, onClose, submitting])

  const trimmedName = name.trim()
  const effectiveBase = baseFolder.trim() || defaultFolder
  const resolvedPreview = resolvePackageFolder(effectiveBase, trimmedName, subfolderByName, defaultFolder)
  const inactive = overview?.inactive ?? []
  const exactInactive = mode === "create" ? exactInactivePackage(inactive, name) : null
  const suggestions =
    mode === "create"
      ? matchingInactivePackages(inactive, name).filter((candidate) => candidate.id !== exactInactive?.id)
      : []

  const folderChangedInEdit =
    mode === "edit" && resolvedPreview.toLowerCase() !== props.pkg.folder.toLowerCase()
  const canSubmit = trimmedName.length > 0 && effectiveBase.length > 0 && !submitting

  function applyInactiveChoice(candidate: Package) {
    setName(candidate.name)
    setBaseFolder(candidate.baseFolder)
    setSubfolderByName(candidate.subfolderByName)
    setResurrectId(candidate.id)
    setError(null)
  }

  async function browseFolder() {
    const picked = await pickFolder(text.browseTitle, effectiveBase || undefined)
    if (picked) {
      setBaseFolder(picked)
      setError(null)
    }
  }

  async function commitEdit(moveDoneFiles: boolean) {
    if (mode !== "edit") return
    setSubmitting(true)
    setError(null)
    try {
      const summary = await editPackage(props.pkg.id, trimmedName, effectiveBase, subfolderByName, moveDoneFiles)
      props.onSaved(summary)
      onClose()
    } catch (caught: unknown) {
      setError(describeDownloadError(caught))
      setConfirmingDoneMove(false)
    } finally {
      setSubmitting(false)
    }
  }

  async function submitForm(event: FormEvent) {
    event.preventDefault()
    if (!canSubmit) return
    setError(null)

    if (mode === "edit") {
      if (folderChangedInEdit && props.doneCount > 0 && !confirmingDoneMove) {
        setConfirmingDoneMove(true)
        return
      }
      await commitEdit(false)
      return
    }

    setSubmitting(true)
    try {
      const created = await createPackage(trimmedName, effectiveBase, subfolderByName, resurrectId)
      await props.onCreated(created)
      onClose()
    } catch (caught: unknown) {
      setError(describePackageError(caught))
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
        onSubmit={(event) => void submitForm(event)}
        className="flex w-lg max-w-[calc(100vw-2rem)] flex-col gap-3 rounded-md border border-line-strong bg-bg p-5 shadow-lg"
      >
        {confirmingDoneMove && mode === "edit" ? (
          <>
            <h2 id={titleId} className="text-base font-semibold text-fg">
              {text.doneMoveTitle}
            </h2>
            <p className="text-sm text-fg-secondary">{text.doneMoveMessage(props.doneCount, resolvedPreview)}</p>
            {error && <StatusMessage tone="danger" {...error} />}
            <div className="flex flex-wrap justify-end gap-2 pt-1">
              <Button
                type="button"
                variant="ghost"
                disabled={submitting}
                onClick={() => setConfirmingDoneMove(false)}
              >
                {text.back}
              </Button>
              <Button
                type="button"
                variant="secondary"
                disabled={submitting}
                onClick={() => void commitEdit(false)}
              >
                {text.leaveFiles}
              </Button>
              <Button type="button" variant="primary" loading={submitting} onClick={() => void commitEdit(true)}>
                {text.moveFiles}
              </Button>
            </div>
          </>
        ) : (
          <>
            <h2 id={titleId} className="text-base font-semibold text-fg">
              {mode === "create" ? text.newTitle : text.editTitle}
            </h2>

            <div className="flex flex-col gap-1.5">
              <label htmlFor={nameId} className="text-xs font-medium text-fg-secondary">
                {text.nameLabel}
              </label>
              <TextInput
                id={nameId}
                ref={nameRef}
                value={name}
                placeholder={text.namePlaceholder}
                disabled={submitting}
                onChange={(event) => {
                  const next = event.target.value
                  setName(next)
                  setResurrectId(null)
                  if (error) setError(null)
                }}
              />
              {exactInactive && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-line bg-bg-subtle px-2.5 py-2 text-xs">
                  <span className="flex min-w-0 items-center gap-1.5 text-fg-secondary">
                    <Sparkles size={13} className="shrink-0 text-accent" />
                    <span className="truncate" data-tooltip={exactInactive.folder}>
                      {resurrectId === exactInactive.id &&
                      effectiveBase.toLowerCase() === exactInactive.baseFolder.toLowerCase() &&
                      subfolderByName === exactInactive.subfolderByName
                        ? text.reusingBanner(exactInactive.name)
                        : text.previousMatchHint(exactInactive.folder)}
                    </span>
                  </span>
                  {(resurrectId !== exactInactive.id ||
                    effectiveBase.toLowerCase() !== exactInactive.baseFolder.toLowerCase() ||
                    subfolderByName !== exactInactive.subfolderByName) && (
                    <Button
                      type="button"
                      size="sm"
                      variant="secondary"
                      onClick={() => applyInactiveChoice(exactInactive)}
                    >
                      {text.reuseDestination}
                    </Button>
                  )}
                </div>
              )}
              {suggestions.length > 0 && (
                <div
                  aria-label={text.pastSuggestions}
                  className="flex flex-col gap-0.5 rounded-md border border-line bg-bg-subtle p-1"
                >
                  {suggestions.map((candidate) => (
                    <button
                      key={candidate.id}
                      type="button"
                      className="flex items-center gap-2 rounded px-2 py-1 text-left text-xs transition-colors hover:bg-input focus-visible:outline-2 focus-visible:outline-accent"
                      onClick={() => applyInactiveChoice(candidate)}
                    >
                      <History size={12} className="shrink-0 text-fg-muted" />
                      <span className="font-medium text-fg">{candidate.name}</span>
                      <span className="ml-auto truncate text-fg-muted" data-tooltip={candidate.folder}>
                        {candidate.folder}
                      </span>
                    </button>
                  ))}
                </div>
              )}
            </div>

            <div className="flex flex-col gap-1.5">
              <label htmlFor={folderId} className="text-xs font-medium text-fg-secondary">
                {text.baseFolderLabel}
              </label>
              <div className="flex items-center gap-2">
                <TextInput
                  id={folderId}
                  value={baseFolder}
                  disabled={submitting}
                  onChange={(event) => {
                    setBaseFolder(event.target.value)
                    if (error) setError(null)
                  }}
                  className="min-w-0 flex-1"
                />
                <Button type="button" variant="secondary" disabled={submitting} onClick={() => void browseFolder()}>
                  {text.browse}
                </Button>
              </div>
              <p className="text-xs text-fg-muted">{text.baseFolderHint}</p>
            </div>

            <Checkbox
              label={text.subfolderToggle}
              checked={subfolderByName}
              disabled={submitting}
              onChange={(checked) => setSubfolderByName(checked)}
            />

            {resolvedPreview && (
              <p className="flex items-center gap-1.5 text-xs text-fg-secondary">
                <Folder size={13} className="shrink-0" />
                <span className="truncate" data-tooltip={resolvedPreview}>
                  {text.previewLabel(resolvedPreview)}
                </span>
              </p>
            )}

            {mode === "edit" && props.runningCount > 0 && folderChangedInEdit && (
              <p className="text-xs text-fg-muted">{strings.packages.editResult.skippedRunning(props.runningCount)}</p>
            )}

            {error && <StatusMessage tone="danger" {...error} />}

            <div className="flex justify-end gap-2 pt-1">
              <Button type="button" variant="ghost" disabled={submitting} onClick={onClose}>
                {strings.dialogs.cancel}
              </Button>
              <Button type="submit" variant="primary" loading={submitting} disabled={!canSubmit}>
                {mode === "edit"
                  ? text.save
                  : resurrectId !== null
                    ? text.resurrect
                    : text.create}
              </Button>
            </div>
          </>
        )}
      </form>
    </div>
  )
}
