import { useEffect, useId, useRef, useState, type FormEvent } from "react"
import { describeDownloadError, describeHistoryError, type ErrorDescription } from "../errors"
import { validateRenameInput, type RenameTarget } from "../rename"
import { strings } from "../strings"
import { Button } from "./Button"
import { TextInput } from "./Field"
import { StatusMessage } from "./StatusMessage"

interface RenameDialogProps {
  target: RenameTarget
  errorMode?: "download" | "history"
  onRename: (newName: string) => Promise<void>
  onClose: () => void
}

/** Modal dialog for renaming a single file stem (with non-editable extension badge) or multi-file folder. */
export function RenameDialog({ target, errorMode = "download", onRename, onClose }: RenameDialogProps) {
  const [value, setValue] = useState(target.currentName)
  const [validationError, setValidationError] = useState<string | null>(null)
  const [serverError, setServerError] = useState<ErrorDescription | null>(null)
  const [submitting, setSubmitting] = useState(false)
  const fieldRef = useRef<HTMLInputElement>(null)
  const titleId = useId()
  const fieldId = useId()

  useEffect(() => {
    const input = fieldRef.current
    if (!input) return
    input.focus()
    input.select()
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

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (submitting) return
    const clientError = validateRenameInput(value)
    if (clientError) {
      setValidationError(clientError)
      setServerError(null)
      return
    }
    setValidationError(null)
    setServerError(null)
    setSubmitting(true)
    try {
      await onRename(value.trim())
      onClose()
    } catch (caught: unknown) {
      setServerError(errorMode === "history" ? describeHistoryError(caught) : describeDownloadError(caught))
    } finally {
      setSubmitting(false)
    }
  }

  const text = strings.rename
  const title = target.kind === "file" ? text.fileTitle : text.folderTitle
  const showExtension = target.kind === "file" && target.extension.length > 0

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
        <h2 id={titleId} className="text-base font-semibold text-fg">
          {title}
        </h2>
        <div className="flex flex-col gap-1.5">
          <label htmlFor={fieldId} className="text-xs font-medium text-fg-secondary">
            {text.fieldLabel}
          </label>
          <div className="flex items-center gap-2">
            <TextInput
              id={fieldId}
              ref={fieldRef}
              value={value}
              disabled={submitting}
              onChange={(event) => {
                const next = event.target.value
                setValue(next)
                setValidationError(validateRenameInput(next))
                if (serverError) setServerError(null)
              }}
              className="min-w-0 flex-1"
            />
            {showExtension && (
              <span className="shrink-0 rounded-md border border-line bg-bg-subtle px-2.5 py-1 text-xs font-medium text-fg-secondary tabular-nums">
                {target.extension}
              </span>
            )}
          </div>
          {target.note && <p className="text-xs text-fg-muted">{target.note}</p>}
          {validationError && <p className="text-xs text-danger">{validationError}</p>}
        </div>
        {serverError && <StatusMessage tone="danger" {...serverError} />}
        <div className="flex justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" disabled={submitting} onClick={onClose}>
            {strings.dialogs.cancel}
          </Button>
          <Button
            type="submit"
            variant="primary"
            loading={submitting}
            disabled={submitting || validateRenameInput(value) !== null}
          >
            {text.save}
          </Button>
        </div>
      </form>
    </div>
  )
}
