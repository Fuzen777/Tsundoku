import { useState, type ChangeEvent } from "react"
import { Check } from "lucide-react"
import { useFieldDraft } from "../fieldDraft"
import { liveSpeedLimitReadout, parseDownloadRateLimit, parseTorrentSpeedLimit } from "../speedLimits"
import { strings } from "../strings"
import { Field, TextInput } from "./Field"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

type SpeedLimitFieldProps = {
  id: string
  label: string
  hint?: string
  saved: string
  disabled: boolean
  compact?: boolean
  inputClassName?: string
} & (
  | { plainUnit: "B"; onSave: (limit: string | null) => Promise<boolean> }
  | { plainUnit: "K"; onSave: (limit: number | null) => Promise<boolean> }
)

/**
 * A speed limit field with a live IEC binary readout (`= 10 MiB/s`) shown as the user types and beside any saved
 * limit, saving when left or Enter is pressed. Used by Settings → Downloads, Settings → Torrents, and the title bar's
 * bandwidth popover.
 */
export function SpeedLimitField(props: SpeedLimitFieldProps) {
  const { id, label, hint, saved, plainUnit, disabled, compact = false, inputClassName, onSave } = props
  const [invalid, setInvalid] = useState(false)

  const draft = useFieldDraft(saved, async (typed) => {
    if (plainUnit === "B") {
      const parsed = parseDownloadRateLimit(typed)
      if (parsed.kind === "invalid") {
        setInvalid(true)
        return false
      }
      setInvalid(false)
      return onSave(parsed.kind === "empty" ? null : parsed.normalized)
    }
    const parsed = parseTorrentSpeedLimit(typed)
    if (parsed.kind === "invalid") {
      setInvalid(true)
      return false
    }
    setInvalid(false)
    return onSave(parsed.kind === "empty" ? null : parsed.bytes)
  })

  const inputProps = {
    ...draft.inputProps,
    onChange: (event: ChangeEvent<HTMLInputElement>) => {
      setInvalid(false)
      draft.inputProps.onChange(event)
    },
  }

  const readout = liveSpeedLimitReadout(draft.inputProps.value, plainUnit)
  const invalidMessage =
    plainUnit === "B" ? strings.settings.invalidDownloadRateLimit : strings.settings.invalidTorrentSpeedLimit

  if (compact) {
    return (
      <div className="flex flex-col gap-1">
        <label htmlFor={id} className="text-xs font-medium text-fg">
          {label}
        </label>
        <div className="flex items-center gap-2">
          <TextInput
            id={id}
            className={classes("w-32 font-mono tabular-nums", inputClassName)}
            placeholder={strings.settings.rateLimitPlaceholder}
            disabled={disabled}
            aria-invalid={invalid}
            {...inputProps}
          />
          {readout && <span className="shrink-0 whitespace-nowrap text-xs text-fg-secondary tabular-nums">{readout}</span>}
          {draft.justSaved && (
            <span role="status" aria-label={strings.settings.saved} className="inline-flex shrink-0 text-success">
              <Check size={14} aria-hidden />
            </span>
          )}
        </div>
        {invalid && (
          <p role="alert" className="text-xs text-danger">
            {invalidMessage}
          </p>
        )}
      </div>
    )
  }

  return (
    <Field label={label} hint={hint} error={invalid ? invalidMessage : undefined} htmlFor={id}>
      <div className="flex items-center gap-3">
        <TextInput
          id={id}
          className={classes("w-40 font-mono tabular-nums", inputClassName)}
          placeholder={strings.settings.rateLimitPlaceholder}
          disabled={disabled}
          aria-invalid={invalid}
          {...inputProps}
        />
        {readout && <span className="shrink-0 whitespace-nowrap text-xs text-fg-secondary tabular-nums">{readout}</span>}
        {draft.justSaved && <StatusMessage tone="success" message={strings.settings.saved} />}
      </div>
    </Field>
  )
}
