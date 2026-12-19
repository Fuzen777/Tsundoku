import type { ReactNode } from "react"
import { Undo2 } from "lucide-react"
import type { PickerLayout } from "../bindings/PickerLayout"
import type { TickChange, TypeCount, TypeFilter } from "../listingPicker"
import { strings } from "../strings"
import { Button } from "./Button"
import { ItemTypeFilter } from "./ItemTypeFilter"
import { PickerViewControls } from "./PickerViewControls"
import { ToggleButton } from "./SegmentedControl"

interface UndoButtonProps {
  /** The latest change of ticks, none before the first. */
  change: TickChange | undefined
  titleOf: ReadonlyMap<string, string>
  disabled: boolean
  onUndo: () => void
}

/** Undo, after the count of what's ticked: puts back the latest change of ticks, its hint naming it. */
export function UndoButton({ change, titleOf, disabled, onUndo }: UndoButtonProps): ReactNode {
  const named = (keys: readonly string[]) => (keys.length === 1 ? (titleOf.get(keys[0]) ?? keys.length) : keys.length)
  const hint = change
    ? strings.picker.undoHint(named(change.ticked), named(change.unticked))
    : strings.picker.nothingToUndo
  return (
    <Button
      size="sm"
      variant="ghost"
      data-tooltip={hint}
      aria-label={hint}
      disabled={disabled || !change}
      onClick={onUndo}
    >
      <Undo2 size={14} aria-hidden />
      {strings.picker.undo}
    </Button>
  )
}

interface PickerToolbarProps {
  selectAll: {
    label: string
    tooltip?: string
    checked: boolean
    indeterminate: boolean
    disabled: boolean
    onChange: (checked: boolean) => void
  }
  count: ReactNode
  undo?: UndoButtonProps
  typeFilter: {
    counts: readonly TypeCount[]
    value: TypeFilter
    onChange: (type: TypeFilter) => void
    disabled?: boolean
  }
  tabs?: ReactNode
  hideDownloaded?: {
    pressed: boolean
    disabled?: boolean
    onChange: (hideDownloaded: boolean) => void
  }
  layout?: PickerLayout
  onLayoutChange?: (update: (layout: PickerLayout) => PickerLayout) => void
  trailing?: ReactNode
}

/** Shared toolbar for listing pickers (Pending and Watched): Select All, count, Undo, type filter,
 * Hide Downloaded, tabs, view controls, and optional trailing button. */
export function PickerToolbar({
  selectAll,
  count,
  undo,
  typeFilter,
  tabs,
  hideDownloaded,
  layout,
  onLayoutChange,
  trailing,
}: PickerToolbarProps) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
      <div className="flex items-center gap-2">
        <label className="flex items-center gap-2 text-fg-secondary">
          <input
            type="checkbox"
            className="size-4 accent-accent"
            aria-label={selectAll.label}
            data-tooltip={selectAll.tooltip ?? selectAll.label}
            checked={selectAll.checked}
            ref={(box) => {
              if (box) box.indeterminate = selectAll.indeterminate
            }}
            disabled={selectAll.disabled}
            onChange={(event) => selectAll.onChange(event.target.checked)}
          />
          <span className="whitespace-nowrap tabular-nums">{count}</span>
        </label>
        {undo && (
          <UndoButton
            change={undo.change}
            titleOf={undo.titleOf}
            disabled={undo.disabled}
            onUndo={undo.onUndo}
          />
        )}
      </div>
      <div className="flex flex-wrap items-center justify-end gap-2">
        <ItemTypeFilter
          counts={typeFilter.counts}
          value={typeFilter.value}
          onChange={typeFilter.onChange}
          disabled={typeFilter.disabled}
        />
        {hideDownloaded && (
          <ToggleButton
            label={strings.picker.hideDownloaded}
            hint={strings.picker.hideDownloadedHint}
            pressed={hideDownloaded.pressed}
            disabled={hideDownloaded.disabled}
            onChange={hideDownloaded.onChange}
            middleClickClear={{ active: hideDownloaded.pressed, onClear: () => hideDownloaded.onChange(false) }}
          />
        )}
        {tabs}
        {layout && onLayoutChange && <PickerViewControls layout={layout} onChange={onLayoutChange} />}
        {trailing}
      </div>
    </div>
  )
}
