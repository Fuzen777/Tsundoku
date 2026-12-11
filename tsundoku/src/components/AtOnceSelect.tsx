import { AT_ONCE_CHOICES, NO_LIMIT } from "../speedLimits"
import { strings } from "../strings"
import { SelectInput } from "./Field"

/** How many downloads or torrents may run at once: 1 to 10, or Unlimited. */
export function AtOnceSelect({
  id,
  className,
  value,
  disabled,
  onChange,
}: {
  id: string
  className?: string
  value: number
  disabled: boolean
  onChange: (atOnce: number) => void
}) {
  return (
    <SelectInput
      id={id}
      className={className}
      value={value}
      disabled={disabled}
      onChange={(event) => onChange(Number(event.target.value))}
    >
      {AT_ONCE_CHOICES.map((count) => (
        <option key={count} value={count}>
          {count}
        </option>
      ))}
      <option value={NO_LIMIT}>{strings.settings.unlimited}</option>
    </SelectInput>
  )
}
