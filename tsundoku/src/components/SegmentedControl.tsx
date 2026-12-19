import type { LucideIcon } from "lucide-react"
import { middleClickClearProps, type MiddleClickClearOption } from "../middleClickClear"
import { Tooltip } from "./Tooltip"

interface SegmentedOption<Value extends string> {
  value: Value
  label: string
  /** Shown instead of the label, which becomes the option's tooltip and its name for screen readers. */
  icon?: LucideIcon
  /** What a worded option means, as its hover text. */
  hint?: string
  /** Draws a small red dot after a worded option's label, such as a tab holding a field that needs fixing. */
  marked?: boolean
  /** Disables this option individually when unsupported on the current system. */
  disabled?: boolean
}

interface SegmentedControlProps<Value extends string> {
  /** What is being chosen, for screen readers. */
  label: string
  options: readonly SegmentedOption<Value>[]
  value: Value
  onChange: (value: Value) => void
  disabled?: boolean
  middleClickClear?: MiddleClickClearOption
}

/** A choice between a few options shown side by side, such as an update channel, as words or icons. */
export function SegmentedControl<Value extends string>({
  label,
  options,
  value,
  onChange,
  disabled = false,
  middleClickClear,
}: SegmentedControlProps<Value>) {
  const middleClickProps =
    middleClickClear && !disabled
      ? middleClickClearProps(middleClickClear.onClear, { active: middleClickClear.active })
      : undefined
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="inline-flex w-fit rounded-md border border-line bg-input p-0.5"
      {...middleClickProps}
    >
      {options.map((option) => {
        const selected = option.value === value
        const optionDisabled = disabled || Boolean(option.disabled)
        const Icon = option.icon
        const button = (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={selected}
            aria-label={Icon ? option.label : undefined}
            data-tooltip={Icon ? undefined : option.hint}
            disabled={optionDisabled}
            onClick={() => {
              if (!selected && !optionDisabled) onChange(option.value)
            }}
            className={`h-6 rounded text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-40 ${
              Icon ? "inline-flex items-center px-2" : "px-3 whitespace-nowrap"
            } ${selected ? "bg-accent-fill text-on-accent" : "text-fg-secondary hover:text-fg"}`}
          >
            {Icon ? <Icon size={14} /> : option.label}
            {!Icon && option.marked && (
              <span aria-hidden className="ml-1.5 inline-block size-1.5 rounded-full bg-danger align-middle" />
            )}
          </button>
        )
        return Icon ? (
          <Tooltip key={option.value} label={option.label}>
            {button}
          </Tooltip>
        ) : (
          button
        )
      })}
    </div>
  )
}

interface ToggleButtonProps {
  label: string
  /** What it does, as its hover text. */
  hint?: string
  pressed: boolean
  onChange: (pressed: boolean) => void
  disabled?: boolean
  middleClickClear?: MiddleClickClearOption
}

/** One choice that is on or off, such as grouping by status, drawn like a segmented control's option in its frame. */
export function ToggleButton({
  label,
  hint,
  pressed,
  onChange,
  disabled = false,
  middleClickClear,
}: ToggleButtonProps) {
  const middleClickProps =
    middleClickClear && !disabled
      ? middleClickClearProps(middleClickClear.onClear, { active: middleClickClear.active })
      : undefined
  return (
    <div className="inline-flex w-fit rounded-md border border-line bg-input p-0.5">
      <button
        type="button"
        aria-pressed={pressed}
        data-tooltip={hint}
        disabled={disabled}
        onClick={() => onChange(!pressed)}
        {...middleClickProps}
        className={`h-6 rounded px-3 text-xs font-medium whitespace-nowrap transition-colors focus-visible:outline-2 focus-visible:outline-accent disabled:opacity-40 ${
          pressed ? "bg-accent-fill text-on-accent" : "text-fg-secondary hover:text-fg"
        }`}
      >
        {label}
      </button>
    </div>
  )
}
