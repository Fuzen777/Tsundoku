import { useState } from "react"
import { Card } from "../../components/Card"
import { Field, TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { useFieldDraft } from "../../fieldDraft"
import { useSaveAppearanceOptions } from "../../queries"
import { strings } from "../../strings"
import { DEFAULT_VIRTUALIZE_ABOVE } from "../../virtualGroups"

const text = strings.settings

/** Settings → Advanced → Performance: list virtualization threshold for Pending, Downloads, and Torrents. */
export function PerformanceSection() {
  const { options, save, error } = useSaveAppearanceOptions()
  const [invalidThreshold, setInvalidThreshold] = useState(false)
  const threshold = useFieldDraft(String(options?.virtualizeAbove ?? DEFAULT_VIRTUALIZE_ABOVE), async (typed) => {
    const trimmed = typed.trim()
    const parsed = /^\d+$/.test(trimmed) ? Number(trimmed) : Number.NaN
    const valid = Number.isInteger(parsed) && parsed >= 0 && parsed <= 5000
    setInvalidThreshold(!valid)
    if (!valid) return false
    return save({ virtualizeAbove: parsed })
  })

  return (
    <Section title={text.performance}>
      <Card className="flex flex-col gap-4 p-4">
        <Field label={text.virtualizeAbove} hint={text.virtualizeAboveHint} htmlFor="virtualize-above">
          <div className="flex flex-col gap-1">
            <div className="flex items-center gap-2">
              <TextInput
                id="virtualize-above"
                inputMode="numeric"
                className="w-24 text-right tabular-nums"
                disabled={!options}
                aria-invalid={invalidThreshold || undefined}
                {...threshold.inputProps}
              />
              <span className="text-sm text-fg-secondary">{text.virtualizeAboveUnit}</span>
            </div>
            {invalidThreshold && <p className="text-xs text-danger">{text.virtualizeAboveInvalid}</p>}
          </div>
        </Field>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}
