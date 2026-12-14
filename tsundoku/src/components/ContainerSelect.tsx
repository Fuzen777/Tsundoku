import type { BrowserContainer } from "../bindings/BrowserContainer"
import { containerLabel } from "../containers"
import { useBrowserContainers } from "../queries"
import { strings } from "../strings"
import { SelectInput } from "./Field"
import { classes } from "./styles"

interface ContainerSelectProps {
  id?: string
  value: string | null
  containers?: readonly BrowserContainer[]
  includeDefaultOption?: boolean
  defaultLabel?: string
  disabled?: boolean
  className?: string
  "aria-label"?: string
  onChange: (value: string | null) => void
}

/** Container selector shared across Preview Card, Listing Picker, Watched Edit, and Settings. */
export function ContainerSelect({
  id,
  value,
  containers: providedContainers,
  includeDefaultOption = true,
  defaultLabel = strings.containers.useSetting,
  disabled = false,
  className,
  "aria-label": ariaLabel = strings.containers.label,
  onChange,
}: ContainerSelectProps) {
  const { data: fetchedContainers = [] } = useBrowserContainers()
  const containers = providedContainers ?? fetchedContainers
  const missingSaved = Boolean(value) && !containers.some((candidate) => candidate.storeId === value)
  const fallbackName = value ? containerLabel(value, containers) : null

  return (
    <SelectInput
      id={id}
      aria-label={ariaLabel}
      data-tooltip={ariaLabel}
      className={className}
      value={value ?? ""}
      disabled={disabled}
      onChange={(event) => onChange(event.target.value || null)}
    >
      {includeDefaultOption && <option value="">{defaultLabel}</option>}
      {containers.map((container) => (
        <option key={container.storeId} value={container.storeId}>
          {container.name}
        </option>
      ))}
      {missingSaved && value && fallbackName && (
        <option value={value}>{fallbackName}</option>
      )}
    </SelectInput>
  )
}

interface ContainerBadgeProps {
  storeId: string | null | undefined
  className?: string
}

/** Compact container pill shown on Pending rows and Watched cards when a link uses a non-default container override. */
export function ContainerBadge({ storeId, className }: ContainerBadgeProps) {
  const { data: containers = [] } = useBrowserContainers()
  const label = containerLabel(storeId, containers)
  if (!label) return null
  return (
    <span
      className={classes(
        "shrink-0 rounded border border-line bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary",
        className,
      )}
      data-tooltip={strings.containers.badgeHint(label)}
    >
      {label}
    </span>
  )
}
