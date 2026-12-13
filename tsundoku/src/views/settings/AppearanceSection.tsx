import { useState } from "react"
import { Check, Pipette } from "lucide-react"
import type { Accent } from "../../bindings/Accent"
import type { AppearanceSettings } from "../../bindings/AppearanceSettings"
import type { Theme } from "../../bindings/Theme"
import type { WindowBackdrop } from "../../bindings/WindowBackdrop"
import { pickColor } from "../../api"
import { Card } from "../../components/Card"
import { Field, TextInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import { Tooltip } from "../../components/Tooltip"
import { useFieldDraft } from "../../fieldDraft"
import { useAppInfo, useSaveAppearanceOptions } from "../../queries"
import { strings } from "../../strings"
import { effectiveWindowBackdrop } from "../../theme"
import { DEFAULT_VIRTUALIZE_ABOVE } from "../../virtualGroups"

const text = strings.settings

const THEME_OPTIONS = [
  { value: "auto", label: text.themes.auto },
  { value: "light", label: text.themes.light },
  { value: "dark", label: text.themes.dark },
] as const satisfies readonly { value: Theme; label: string }[]

const ACCENTS: readonly Accent[] = ["indigo", "teal", "green", "amber", "rose", "purple"]

const SWATCH_CLASSES =
  "flex size-7 items-center justify-center rounded-full bg-accent-fill text-on-accent transition-transform hover:scale-110 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent disabled:opacity-40"
const SELECTED_SWATCH_CLASSES = "outline-2 outline-offset-2 outline-fg-secondary"

/** Settings → Appearance: theme, window backdrop, and accent color, each applied live. */
export function AppearanceSection() {
  const { data: appInfo } = useAppInfo()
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

  const supportsMica = appInfo?.supportsMicaBackdrop ?? true
  const supportsTranslucent = appInfo?.supportsTranslucentBackdrop ?? true
  const backdropOptions = [
    {
      value: "mica" as const,
      label: text.backdrops.mica,
      hint: supportsMica ? text.backdropOptionHints.mica : text.backdropOptionHints.micaUnavailable,
      disabled: !supportsMica,
    },
    {
      value: "translucent" as const,
      label: text.backdrops.translucent,
      hint: supportsTranslucent
        ? text.backdropOptionHints.translucent
        : text.backdropOptionHints.translucentUnavailable,
      disabled: !supportsTranslucent,
    },
    {
      value: "off" as const,
      label: text.backdrops.off,
      hint: text.backdropOptionHints.off,
    },
  ] satisfies readonly { value: WindowBackdrop; label: string; hint: string; disabled?: boolean }[]

  const backdropHint = !supportsTranslucent
    ? text.backdropHintUnsupported
    : !supportsMica
      ? text.backdropHintNoMica
      : text.backdropHint

  return (
    <Section title={text.appearance}>
      <Card className="flex flex-col gap-4 p-4">
        <Field label={text.theme} hint={text.themeHint}>
          <SegmentedControl
            label={text.theme}
            options={THEME_OPTIONS}
            value={options?.theme ?? "auto"}
            disabled={!options}
            onChange={(theme) => void save({ theme })}
          />
        </Field>
        <Field label={text.backdrop} hint={backdropHint}>
          <SegmentedControl
            label={text.backdrop}
            options={backdropOptions}
            value={effectiveWindowBackdrop(options?.backdrop ?? "off", appInfo)}
            disabled={!options}
            onChange={(backdrop) => void save({ backdrop })}
          />
        </Field>
        <Field label={text.accent} hint={text.accentHint}>
          <div role="radiogroup" aria-label={text.accent} className="flex flex-wrap gap-2">
            {ACCENTS.map((accent) => {
              const selected = (options?.accent ?? "indigo") === accent
              return (
                <Tooltip key={accent} label={text.accents[accent]}>
                  <button
                    type="button"
                    role="radio"
                    aria-checked={selected}
                    aria-label={text.accents[accent]}
                    data-accent={accent}
                    disabled={!options}
                    onClick={() => {
                      if (!selected) void save({ accent })
                    }}
                    className={`${SWATCH_CLASSES} ${selected ? SELECTED_SWATCH_CLASSES : ""}`}
                  >
                    {selected && <Check size={14} aria-hidden />}
                  </button>
                </Tooltip>
              )
            })}
            <CustomAccentSwatch options={options} onPick={(customAccent) => void save({ accent: "custom", customAccent })} />
          </div>
        </Field>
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

/**
 * The last swatch: any color, from Windows' color picker. It shows the color picked last; picking one, or clicking it
 * once it's the accent, opens the picker on that color, and the color is saved once the picker closes on it.
 */
function CustomAccentSwatch({
  options,
  onPick,
}: {
  options: AppearanceSettings | undefined
  onPick: (color: string) => void
}) {
  const selected = options?.accent === "custom"
  const [picking, setPicking] = useState(false)

  const openPicker = async () => {
    if (!options) return
    setPicking(true)
    try {
      const color = await pickColor(options.customAccent)
      if (color) onPick(color)
    } finally {
      setPicking(false)
    }
  }

  return (
    <Tooltip label={text.accents.custom}>
      <button
        type="button"
        role="radio"
        aria-checked={selected}
        aria-label={text.accents.custom}
        data-accent="custom"
        disabled={!options || picking}
        onClick={() => void openPicker()}
        className={`${SWATCH_CLASSES} ${selected ? SELECTED_SWATCH_CLASSES : ""}`}
      >
        {selected ? <Check size={14} aria-hidden /> : <Pipette size={14} aria-hidden />}
      </button>
    </Tooltip>
  )
}
