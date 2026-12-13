import { useId, useLayoutEffect, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react"
import { X } from "lucide-react"
import { withTags } from "../tags"
import { classes } from "./styles"

/** A value the field offers, and how it's shown: a preset by its name, a site as it's written. */
export interface TagChoice {
  value: string
  label: string
}

/** The most suggestions listed at once; typing narrows them. */
const MOST_SUGGESTIONS = 8

/** The space the list of suggestions keeps from the window's edge, in pixels. */
const WINDOW_MARGIN = 16

interface TagInputProps {
  id?: string
  /** The text field's name for screen readers, when no label names it. */
  label?: string
  values: readonly string[]
  onChange: (values: string[]) => void
  placeholder?: string
  /** The tag's × button, for screen readers and its tooltip, given the tag as it's shown. */
  removeLabel: (value: string) => string
  disabled?: boolean
  /** Offered in a list under the field while it has focus, those containing what's typed, those starting with it
   * first: the arrow keys move through them, and Enter or a click adds one. */
  suggestions?: readonly TagChoice[]
  /** Only the suggestions can be added (a kind, a preset), each shown by its label. */
  onlySuggestions?: boolean
  /** A comma adds what's typed too, and pasted text is split at commas as well as at line breaks. */
  splitOnComma?: boolean
}

/**
 * A field of values as tags, in order, each with × to remove it, and a text field after them: Enter adds what's typed,
 * as does leaving the field, and pasted lines become a tag each. Commas and spaces don't split unless `splitOnComma`,
 * so a value can hold them (a password). With `suggestions`, a list under the field offers values to pick.
 */
export function TagInput({
  id,
  label,
  values,
  onChange,
  placeholder,
  removeLabel,
  disabled = false,
  suggestions = [],
  onlySuggestions = false,
  splitOnComma = false,
}: TagInputProps) {
  const [typed, setTyped] = useState("")
  const [open, setOpen] = useState(false)
  const [highlighted, setHighlighted] = useState(-1)
  const [above, setAbove] = useState(false)
  const field = useRef<HTMLDivElement>(null)
  const list = useRef<HTMLUListElement>(null)
  const listId = useId()

  const wanted = typed.trim().toLowerCase()
  const matching = suggestions.filter(
    (choice) =>
      !values.includes(choice.value) &&
      (choice.label.toLowerCase().includes(wanted) || choice.value.toLowerCase().includes(wanted)),
  )
  // Those starting with what's typed first, each group in the order given (the most used first).
  const startsWithTyped = (choice: TagChoice) => choice.label.toLowerCase().startsWith(wanted)
  const offered = [
    ...matching.filter(startsWithTyped),
    ...matching.filter((choice) => !startsWithTyped(choice)),
  ].slice(0, MOST_SUGGESTIONS)
  const listShown = open && !disabled && offered.length > 0
  const shownAs = (value: string) => suggestions.find((choice) => choice.value === value)?.label ?? value

  // Under the field, or over it when the window has no room below and more above.
  useLayoutEffect(() => {
    if (!listShown || !field.current || !list.current) return
    const box = field.current.getBoundingClientRect()
    const height = list.current.offsetHeight
    setAbove(window.innerHeight - box.bottom < height + WINDOW_MARGIN && box.top > window.innerHeight - box.bottom)
  }, [listShown, offered.length])

  function add(added: readonly string[]) {
    const next = withTags(values, added)
    if (next !== values) onChange([...next])
    setTyped("")
    setHighlighted(-1)
  }

  /** What Enter or a comma adds: the suggestion picked with the arrow keys, else what's typed, or, when only
   * suggestions can be added, the first one offered. */
  function addTyped() {
    const picked = offered[highlighted]
    if (picked) add([picked.value])
    else if (!onlySuggestions) add([typed])
    else if (wanted && offered[0]) add([offered[0].value])
  }

  function onKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (offered.length === 0) return
      event.preventDefault()
      setOpen(true)
      const last = offered.length - 1
      const down = event.key === "ArrowDown"
      setHighlighted((index) => (down ? (index >= last ? 0 : index + 1) : index <= 0 ? last : index - 1))
      return
    }
    if (event.key === "Escape" && listShown) {
      // Closes the list only, not what the field is in.
      event.preventDefault()
      event.stopPropagation()
      setOpen(false)
      setHighlighted(-1)
      return
    }
    if (event.key === "Enter" || (splitOnComma && event.key === ",")) {
      event.preventDefault()
      addTyped()
    }
  }

  function onPaste(event: ClipboardEvent<HTMLInputElement>) {
    const text = event.clipboardData.getData("text")
    const separators = splitOnComma ? /[\r\n,]/ : /[\r\n]/
    if (onlySuggestions || !separators.test(text.trim())) return
    event.preventDefault()
    add(text.split(splitOnComma ? /\r?\n|,/ : /\r?\n/).map((value) => value.trim()))
  }

  return (
    <div ref={field} className="relative">
      <div
        className={classes(
          "flex min-h-8 flex-wrap items-center gap-1.5 rounded-md border border-line bg-input px-1.5 py-1 transition-colors",
          "focus-within:border-accent hover:bg-input-hover",
          disabled && "opacity-40",
        )}
      >
        {values.map((value) => (
          <span
            key={value}
            className={classes(
              "inline-flex h-6 max-w-full items-center gap-1 rounded border border-line bg-bg pr-0.5 pl-2 text-xs",
              !onlySuggestions && "font-mono",
            )}
          >
            <span className="truncate whitespace-pre">{shownAs(value)}</span>
            <button
              type="button"
              tabIndex={-1}
              aria-label={removeLabel(shownAs(value))}
              data-tooltip={removeLabel(shownAs(value))}
              disabled={disabled}
              className="flex size-5 shrink-0 items-center justify-center rounded text-fg-muted transition-colors hover:bg-input-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
              onClick={() => onChange(values.filter((kept) => kept !== value))}
            >
              <X size={12} />
            </button>
          </span>
        ))}
        <input
          id={id}
          aria-label={label}
          type="text"
          role={suggestions.length > 0 ? "combobox" : undefined}
          aria-expanded={suggestions.length > 0 ? listShown : undefined}
          aria-controls={listShown ? listId : undefined}
          aria-activedescendant={listShown && highlighted >= 0 ? `${listId}-${highlighted}` : undefined}
          aria-autocomplete={suggestions.length > 0 ? "list" : undefined}
          spellCheck={false}
          autoComplete="off"
          disabled={disabled}
          placeholder={placeholder}
          className={classes(
            "h-6 min-w-32 flex-1 bg-transparent px-1.5 text-sm outline-none placeholder:font-sans placeholder:text-fg-muted",
            !onlySuggestions && "font-mono",
          )}
          value={typed}
          onChange={(event) => {
            setTyped(event.target.value)
            setOpen(true)
            setHighlighted(-1)
          }}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          onFocus={() => setOpen(true)}
          onBlur={() => {
            setOpen(false)
            setHighlighted(-1)
            if (onlySuggestions) setTyped("")
            else if (typed.trim()) add([typed])
          }}
        />
      </div>
      {listShown && (
        <ul
          ref={list}
          id={listId}
          role="listbox"
          className={classes(
            "absolute left-0 z-20 flex max-h-64 w-full min-w-48 flex-col overflow-y-auto rounded-md border border-line-strong bg-bg p-1 shadow-lg",
            above ? "bottom-full mb-1" : "top-full mt-1",
          )}
        >
          {offered.map((choice, index) => (
            <li
              key={choice.value}
              id={`${listId}-${index}`}
              role="option"
              aria-selected={index === highlighted}
              className={classes(
                "cursor-default truncate rounded px-3 py-1.5 text-fg transition-colors hover:bg-input",
                index === highlighted && "bg-input",
              )}
              // Keeps the focus in the field, so it stays open for the next one.
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => add([choice.value])}
            >
              {choice.label}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}
