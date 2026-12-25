import { useRef, useState } from "react"
import { ArrowDown, ArrowUp, Trash2 } from "lucide-react"
import type { FileType } from "../../bindings/FileType"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Checkbox, TextInput } from "../../components/Field"
import { IconButton } from "../../components/IconButton"
import { Section } from "../../components/Section"
import { StatusMessage } from "../../components/StatusMessage"
import { TagInput } from "../../components/TagInput"
import { FileTypeIcon } from "../../components/FileTypeIcon"
import { ARCHIVES, isFixedType, MIXED, withExtensions, withNewType, withTypeMoved, withTypeRemoved } from "../../fileTypes"
import { useFileTypes, useSaveFileTypes } from "../../queries"
import { strings } from "../../strings"
import { useTwoStepConfirm } from "../../twoStepConfirm"

const text = strings.fileTypes

/** What the section says under its list after a change: an extension moved from another type, or a type removed with
 * its Undo. */
type Notice = { kind: "moved"; message: string } | { kind: "removed"; message: string; before: FileType[] }

/** Settings → File Types: each type's name, extensions and whether it decides a download's kind, in the order the type
 * boxes show them, saved as they change (Saved says so), with Add Type and Reset to Defaults. Mixed and Other take only
 * a name. */
export function FileTypesSection() {
  const types = useFileTypes()
  const { save, reset, error, saved } = useSaveFileTypes()
  const [notice, setNotice] = useState<Notice | null>(null)

  const change = (next: FileType[], shown: Notice | null = null) => {
    setNotice(shown)
    void save(next)
  }

  const setExtensions = (index: number, values: string[]) => {
    const { types: next, moved } = withExtensions(types, index, values)
    const last = moved.at(-1)
    change(
      next,
      last
        ? { kind: "moved", message: text.moved(last.extension, last.from, types[index].name) }
        : null,
    )
  }

  const remove = (index: number) =>
    change(withTypeRemoved(types, index), {
      kind: "removed",
      message: text.removed(types[index].name),
      before: [...types],
    })

  const resetButtonRef = useRef<HTMLButtonElement>(null)
  const resetConfirm = useTwoStepConfirm({
    targetKey: "reset-file-types",
    enabled: true,
    containerRef: resetButtonRef,
  })

  const resetAll = () => {
    setNotice(null)
    void reset()
  }

  return (
    <Section
      title={strings.settings.fileTypes}
      actions={
        <>
          {saved && (
            <span className="px-2 text-xs text-fg-muted" role="status">
              {text.saved}
            </span>
          )}
          <Button
            ref={resetButtonRef}
            size="sm"
            variant={resetConfirm.armed ? "dangerTint" : "secondary"}
            onClick={() => resetConfirm.trigger(resetAll)}
          >
            {resetConfirm.armed ? text.confirmReset : text.resetToDefaults}
          </Button>
        </>
      }
    >
      <p className="text-xs text-fg-muted">
        {text.intro} {text.savedHint}
      </p>
      <Card className="flex flex-col">
        {types.map((type, index) => (
          <TypeRow
            // A new name from a save (or Undo) starts its field over.
            key={`${type.id}:${type.name}`}
            type={type}
            first={index === 0}
            last={index === types.length - 1}
            onRename={(name) => change(types.map((each, at) => (at === index ? { ...each, name } : each)))}
            onExtensions={(values) => setExtensions(index, values)}
            onDecides={(decidesKind) =>
              change(types.map((each, at) => (at === index ? { ...each, decidesKind } : each)))
            }
            onMove={(by) => change(withTypeMoved(types, index, by))}
            onRemove={() => remove(index)}
          />
        ))}
        <div className="border-t border-line p-3">
          <Button size="sm" onClick={() => change(withNewType(types, text.newTypeName))}>
            {text.addType}
          </Button>
        </div>
      </Card>
      {notice && (
        <StatusMessage tone="neutral" message={notice.message}>
          {notice.kind === "removed" && (
            <Button size="sm" onClick={() => change(notice.before)}>
              {text.undo}
            </Button>
          )}
        </StatusMessage>
      )}
      {error && <StatusMessage tone="danger" {...error} />}
    </Section>
  )
}

interface TypeRowProps {
  type: FileType
  first: boolean
  last: boolean
  onRename: (name: string) => void
  onExtensions: (values: string[]) => void
  onDecides: (decides: boolean) => void
  onMove: (by: -1 | 1) => void
  onRemove: () => void
}

/** One type: its icon and name (saved once the field is left or Enter is pressed), Decides the Kind, Move Up, Move Down
 * and Remove, then its extensions as tags; Mixed and Other say what they hold instead, and can't be removed. */
function TypeRow({ type, first, last, onRename, onExtensions, onDecides, onMove, onRemove }: TypeRowProps) {
  const [name, setName] = useState(type.name)
  const fixed = isFixedType(type.id)
  const commitName = () => {
    const trimmed = name.trim()
    if (trimmed === "") setName(type.name)
    else if (trimmed !== type.name) onRename(trimmed)
  }
  return (
    <div className={`flex flex-col gap-2 p-3 ${first ? "" : "border-t border-line"}`}>
      <div className="flex items-center gap-3">
        <FileTypeIcon id={type.id} size={16} className="shrink-0 text-fg-muted" aria-hidden />
        <TextInput
          aria-label={text.name}
          className="w-48"
          value={name}
          onChange={(event) => setName(event.target.value)}
          onBlur={commitName}
          onKeyDown={(event) => {
            if (event.key === "Enter") commitName()
            if (event.key === "Escape") setName(type.name)
          }}
        />
        {!fixed && (
          <Checkbox label={text.decidesKind} checked={type.decidesKind} onChange={onDecides} />
        )}
        <div className="ml-auto flex items-center gap-1">
          <IconButton label={text.moveUp(type.name)} icon={ArrowUp} disabled={first} onClick={() => onMove(-1)} />
          <IconButton label={text.moveDown(type.name)} icon={ArrowDown} disabled={last} onClick={() => onMove(1)} />
          {!fixed && <IconButton label={text.removeType(type.name)} icon={Trash2} onClick={onRemove} />}
        </div>
      </div>
      <div className="pl-7">
        {fixed ? (
          <p className="text-xs text-fg-muted">{type.id === MIXED ? text.mixedHint : text.otherHint}</p>
        ) : (
          <>
            <TagInput
              label={text.extensions}
              values={type.extensions}
              placeholder={text.extensionsPlaceholder}
              removeLabel={text.removeExtension}
              splitOnComma
              onChange={onExtensions}
            />
            {type.id === ARCHIVES && <p className="mt-1 text-xs text-fg-muted">{text.splitParts}</p>}
            {!type.decidesKind && <p className="mt-1 text-xs text-fg-muted">{text.decidesKindHint}</p>}
          </>
        )}
      </div>
    </div>
  )
}
