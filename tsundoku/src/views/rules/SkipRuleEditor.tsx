import { Pencil, Plus, X } from "lucide-react"
import type { FileType } from "../../bindings/FileType"
import type { Preset } from "../../bindings/Preset"
import type { RuleCondition } from "../../bindings/RuleCondition"
import type { RuleField } from "../../bindings/RuleField"
import type { SkipRule } from "../../bindings/SkipRule"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Field } from "../../components/Field"
import { IconButton } from "../../components/IconButton"
import { StatusMessage } from "../../components/StatusMessage"
import { classes } from "../../components/styles"
import type { ErrorDescription } from "../../errors"
import { useFileTypes, useRuleSuggestions, useSupportedSites } from "../../queries"
import { strings } from "../../strings"
import { ConditionRow, SaveStatus } from "./RuleEditor"
import type { RuleSaveStatus } from "./ruleEditing"
import { describeConditions, fieldSuggestions, newCondition, withRemovedTypes } from "./ruleLabels"

const text = strings.rules

interface SkipRuleCardProps {
  title: string
  description: string
  inactiveNote: string
  rule: SkipRule
  presets: readonly Preset[]
  fileTypes: readonly FileType[]
  disabled: boolean
  /** Disables only opening the editor (defaults to `disabled`), so another open rule can auto-collapse. */
  editDisabled?: boolean
  onEdit: () => void
  onToggle: () => void
}

/** Compact view of one built-in skip rule (`Skip from Clipboard` or `Leave to Browser`). Built-in rules cannot be
 * deleted, duplicated or reordered, and keep their conditions when turned off. */
export function SkipRuleCard({
  title,
  description,
  inactiveNote,
  rule,
  presets,
  fileTypes,
  disabled,
  editDisabled = disabled,
  onEdit,
  onToggle,
}: SkipRuleCardProps) {
  const hasConditions = rule.conditions.length > 0
  const sentence = hasConditions ? describeConditions(rule.conditions, presets, fileTypes) : inactiveNote
  const active = rule.enabled && hasConditions

  return (
    <Card className="flex flex-wrap items-center gap-3 px-4 py-3">
      <div className={classes("flex min-w-0 flex-1 flex-col gap-0.5", !active && "opacity-65")}>
        <p className="text-xs text-fg-secondary">{description}</p>
        <p className="break-words">{sentence}</p>
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <span
          className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
          data-tooltip={text.skipRules.builtInHint}
        >
          {text.skipRules.builtIn}
        </span>
        {!rule.enabled && (
          <span className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary">{text.off}</span>
        )}
        <Button size="sm" variant="ghost" disabled={disabled} onClick={onToggle}>
          {rule.enabled ? text.turnOff : text.turnOn}
        </Button>
        <IconButton label={`${text.edit} ${title}`} icon={Pencil} disabled={editDisabled} onClick={onEdit} />
      </div>
    </Card>
  )
}

interface SkipRuleEditorProps {
  title: string
  description: string
  draft: SkipRule
  fields: readonly RuleField[]
  defaultPresetId: string
  presets: readonly Preset[]
  saving: boolean
  error: ErrorDescription | null
  status: RuleSaveStatus
  canUndo: boolean
  onChange: (draft: SkipRule) => void
  onUndo: () => void
  onClose: () => void
}

/** Conditions-only editor for one built-in skip rule (`Skip from Clipboard` or `Leave to Browser`). Additional
 * conditions default to `OR` (`join: "any"`), and saving an empty list is allowed (meaning inactive). */
export function SkipRuleEditor({
  title,
  description,
  draft,
  fields,
  defaultPresetId,
  presets,
  saving,
  error,
  status,
  canUndo,
  onChange,
  onUndo,
  onClose,
}: SkipRuleEditorProps) {
  const { data: supportedSites } = useSupportedSites()
  const { data: knownValues } = useRuleSuggestions()
  const siteNames = supportedSites?.sites.map((site) => site.name) ?? []
  const fileTypes = useFileTypes()

  const suggestionsFor = (condition: RuleCondition) =>
    withRemovedTypes(fieldSuggestions(condition.field, knownValues, siteNames, presets, fileTypes), condition)

  const setCondition = (index: number, condition: RuleCondition) =>
    onChange({
      ...draft,
      conditions: draft.conditions.map((existing, at) => (at === index ? condition : existing)),
    })

  const addCondition = () => {
    const firstField = fields[0] ?? "site"
    const join = draft.conditions.length === 0 ? "all" : "any"
    onChange({
      ...draft,
      conditions: [...draft.conditions, { ...newCondition(firstField, defaultPresetId), join }],
    })
  }

  return (
    <Card
      className="flex flex-col gap-4 p-4"
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.defaultPrevented) return
        event.preventDefault()
        onClose()
      }}
    >
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 font-semibold break-words">{title}</p>
        <span
          className="shrink-0 rounded-full border border-line px-1.5 text-xs text-fg-secondary"
          data-tooltip={text.skipRules.builtInHint}
        >
          {text.skipRules.builtIn}
        </span>
        <IconButton label={text.close} icon={X} disabled={saving} onClick={onClose} />
      </div>
      <p className="text-xs text-fg-secondary">{description}</p>
      <Field label={text.when} hint={text.skipRules.matchAnyHint}>
        <div className="flex flex-col gap-2">
          {draft.conditions.length === 0 && (
            <p className="text-xs text-fg-muted">{text.skipRules.noConditionsSaveHint}</p>
          )}
          {draft.conditions.map((condition, index) => (
            <ConditionRow
              key={index}
              condition={condition}
              first={index === 0}
              fields={fields}
              suggestions={suggestionsFor(condition)}
              defaultPresetId={defaultPresetId}
              onChange={(changed) => setCondition(index, changed)}
              onRemove={() =>
                onChange({ ...draft, conditions: draft.conditions.filter((_, at) => at !== index) })
              }
            />
          ))}
          <div>
            <Button size="sm" variant="ghost" tabIndex={-1} onClick={addCondition}>
              <Plus size={14} />
              {text.addCondition}
            </Button>
          </div>
        </div>
      </Field>
      {error && <StatusMessage tone="danger" {...error} />}
      <div className="flex items-center gap-3">
        <SaveStatus status={status} />
        <Button variant="ghost" disabled={saving || !canUndo} onClick={onUndo}>
          {text.undo}
        </Button>
      </div>
    </Card>
  )
}
