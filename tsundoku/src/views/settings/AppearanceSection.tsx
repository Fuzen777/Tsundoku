import { useRef, useState } from "react"
import { Check, Pipette } from "lucide-react"
import { ColorPickerPopover } from "@fuzen/ui/react"
import type { Accent } from "../../bindings/Accent"
import type { AppearanceSettings } from "../../bindings/AppearanceSettings"
import type { ProgressBarHeight } from "../../bindings/ProgressBarHeight"
import type { Theme } from "../../bindings/Theme"
import type { WindowBackdrop } from "../../bindings/WindowBackdrop"
import { Card } from "../../components/Card"
import { Field } from "../../components/Field"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import { Tooltip } from "../../components/Tooltip"
import { prefersReducedMotion } from "../../motion"
import { useAppInfo, useSaveAppearanceOptions } from "../../queries"
import { strings } from "../../strings"
import { applyAccent, effectiveWindowBackdrop } from "../../theme"

const text = strings.settings

const THEME_OPTIONS = [
  { value: "auto", label: text.themes.auto },
  { value: "light", label: text.themes.light },
  { value: "dark", label: text.themes.dark },
] as const satisfies readonly { value: Theme; label: string }[]

const ACCENTS: readonly Accent[] = ["indigo", "teal", "green", "amber", "rose", "purple"]

const PROGRESS_BAR_HEIGHT_OPTIONS = [
  { value: "normal", label: text.progressBarHeights.normal, hint: text.progressBarHeightHints.normal },
  { value: "medium", label: text.progressBarHeights.medium, hint: text.progressBarHeightHints.medium },
  { value: "tall", label: text.progressBarHeights.tall, hint: text.progressBarHeightHints.tall },
] as const satisfies readonly { value: ProgressBarHeight; label: string; hint: string }[]

const SWATCH_CLASSES =
  "flex size-7 items-center justify-center rounded-full bg-accent-fill text-on-accent transition-transform hover:scale-110 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent disabled:opacity-40"
const SELECTED_SWATCH_CLASSES = "outline-2 outline-offset-2 outline-fg-secondary"
const DEFAULT_CUSTOM_ACCENT = "#165e83"

/** Settings → General → Appearance: theme, window backdrop, and accent color, each applied live. */
export function AppearanceSection() {
  const { data: appInfo } = useAppInfo()
  const { options, save, error } = useSaveAppearanceOptions()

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
        <Field label={text.progressBarHeight} hint={text.progressBarHeightHint}>
          <SegmentedControl
            label={text.progressBarHeight}
            options={PROGRESS_BAR_HEIGHT_OPTIONS}
            value={options?.progressBarHeight ?? "normal"}
            disabled={!options}
            onChange={(progressBarHeight) => void save({ progressBarHeight })}
          />
        </Field>
        {error && <StatusMessage tone="danger" {...error} />}
      </Card>
    </Section>
  )
}

/** The custom swatch opening the shared `@fuzen/ui` color picker popover with live preview. */
function CustomAccentSwatch({
  options,
  onPick,
}: {
  options: AppearanceSettings | undefined
  onPick: (color: string) => void
}) {
  const selected = options?.accent === "custom"
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null)
  const triggerRef = useRef<HTMLButtonElement | null>(null)

  const handleClose = () => {
    setAnchor(null)
    if (options) {
      applyAccent(options.accent, options.customAccent)
    }
  }

  return (
    <>
      <Tooltip label={text.accents.custom}>
        <button
          ref={triggerRef}
          type="button"
          role="radio"
          aria-checked={selected}
          aria-expanded={anchor !== null}
          aria-label={text.accents.custom}
          data-accent="custom"
          disabled={!options}
          onClick={() => setAnchor((current) => (current ? null : triggerRef.current))}
          className={`${SWATCH_CLASSES} ${selected ? SELECTED_SWATCH_CLASSES : ""}`}
        >
          {selected ? <Check size={14} aria-hidden /> : <Pipette size={14} aria-hidden />}
        </button>
      </Tooltip>
      {anchor && options && (
        <ColorPickerPopover
          anchor={anchor}
          value={options.customAccent}
          onPreview={(hex) => applyAccent("custom", hex)}
          onCommit={onPick}
          onClose={handleClose}
          previewSwatchProps={{ "data-accent": "custom", className: "bg-accent-fill" }}
          resetValue={DEFAULT_CUSTOM_ACCENT}
          reducedMotion={prefersReducedMotion()}
          manageTooltips={false}
          labels={text.customPicker}
        />
      )}
    </>
  )
}
