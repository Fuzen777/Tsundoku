interface ChoiceOptionProps {
  /** Shared by the options of one choice. */
  name: string
  checked: boolean
  onSelect: () => void
  label: string
  detail: string
}

/** A radio option with a label and its detail under it, the whole row clickable (DESIGN's radio rows: the first-run
 * setup's choices, Settings → Torrents' seeding). Clicking it again once checked selects it again, so a row that opens
 * a folder picker stays unchecked until a folder is picked, and picks another when clicked again. */
export function ChoiceOption({ name, checked, onSelect, label, detail }: ChoiceOptionProps) {
  return (
    <label className="flex gap-3 rounded-md px-2 py-1.5 transition-colors hover:bg-input has-disabled:opacity-60 has-disabled:hover:bg-transparent">
      <input
        type="radio"
        name={name}
        checked={checked}
        onChange={onSelect}
        onClick={checked ? onSelect : undefined}
        className="mt-1 accent-accent"
      />
      <span className="min-w-0">
        <span className="block font-medium">{label}</span>
        {/* Wrapped, a long path anywhere, so the whole of it shows. */}
        <span className="block text-xs wrap-anywhere text-fg-secondary">{detail}</span>
      </span>
    </label>
  )
}
