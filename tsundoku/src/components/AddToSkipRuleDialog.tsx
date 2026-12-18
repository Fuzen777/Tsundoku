import { useEffect, useId, useRef, useState, type FormEvent } from "react"
import { useQueryClient } from "@tanstack/react-query"
import { Check, CircleAlert } from "lucide-react"
import { getSkipRules, queryKeys, saveSkipRules } from "../api"
import type { PendingLink } from "../bindings/PendingLink"
import { describeRuleError, type ErrorDescription } from "../errors"
import { useSkipRules } from "../queries"
import {
  defaultSkipTargets,
  matchesSkipPattern,
  matchingPendingLinks,
  mergeSkipRules,
  pendingLinkUrls,
  skipPatternCandidates,
  validateSkipPattern,
  type SkipOperator,
} from "../skipRules"
import { strings } from "../strings"
import { Button } from "./Button"
import { Checkbox, SelectInput, TextInput } from "./Field"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

interface AddToSkipRuleDialogProps {
  link: PendingLink
  allPendingLinks: readonly PendingLink[]
  onRemoveLinks: (ids: number[]) => Promise<void>
  onClose: () => void
}

const text = strings.pending.skipRule
const OPERATORS: readonly SkipOperator[] = ["contains", "is", "matches"]

/** Modal dialog for adding a Pending link (with quick-pick URL candidates and matching-Pending cleanup) to
 * `Skip from Clipboard` and/or `Leave to Browser`. */
export function AddToSkipRuleDialog({
  link,
  allPendingLinks,
  onRemoveLinks,
  onClose,
}: AddToSkipRuleDialogProps) {
  const queryClient = useQueryClient()
  const { data: cachedSkipRules } = useSkipRules()

  const targetUrl = link.preview?.video.url ?? link.link
  const candidates = skipPatternCandidates(targetUrl)

  const [targets, setTargets] = useState(() => defaultSkipTargets(link))
  const [operator, setOperator] = useState<SkipOperator>(() => candidates[0]?.operator ?? "contains")
  const [value, setValue] = useState(() => candidates[0]?.value ?? targetUrl)
  const [removeAfterSave, setRemoveAfterSave] = useState(true)
  const [serverError, setServerError] = useState<ErrorDescription | null>(null)
  const [submitting, setSubmitting] = useState(false)

  const inputRef = useRef<HTMLInputElement>(null)
  const titleId = useId()
  const valueId = useId()
  const operatorId = useId()

  useEffect(() => {
    const input = inputRef.current
    if (!input) return
    input.focus()
    input.select()
  }, [])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !submitting) {
        event.preventDefault()
        onClose()
      }
    }
    document.addEventListener("keydown", onKeyDown)
    return () => document.removeEventListener("keydown", onKeyDown)
  }, [onClose, submitting])

  const hasTarget = targets.skipClipboard || targets.leaveBrowser
  const patternProblem = validateSkipPattern(operator, value)
  const validationMessage =
    patternProblem === "empty"
      ? text.emptyValue
      : patternProblem === "invalidRegex"
        ? text.invalidRegex
        : null

  const matchesCurrent =
    patternProblem === null && pendingLinkUrls(link).some((url) => matchesSkipPattern(url, operator, value))
  const matchedLinks = patternProblem === null ? matchingPendingLinks(allPendingLinks, operator, value) : []
  const otherMatchesCount = matchedLinks.filter((candidate) => candidate.id !== link.id).length
  const idsToRemove = matchedLinks.length > 0 ? matchedLinks.map((candidate) => candidate.id) : [link.id]

  const submit = async (event: FormEvent) => {
    event.preventDefault()
    if (submitting || !hasTarget || patternProblem !== null) return
    setServerError(null)
    setSubmitting(true)
    try {
      const current = cachedSkipRules ?? (await getSkipRules())
      const next = mergeSkipRules(current, targets, operator, value)
      const saved = await saveSkipRules(next)
      queryClient.setQueryData(queryKeys.skipRules, saved)
      await queryClient.invalidateQueries({ queryKey: queryKeys.skipRules })
      if (removeAfterSave) {
        await onRemoveLinks(idsToRemove)
      }
      onClose()
    } catch (caught: unknown) {
      setServerError(describeRuleError(caught))
    } finally {
      setSubmitting(false)
    }
  }

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-bg-subtle/75 p-4 backdrop-blur-xs"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !submitting) onClose()
      }}
    >
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onSubmit={(event) => void submit(event)}
        className="flex w-lg max-w-[calc(100vw-2rem)] flex-col gap-3.5 rounded-md border border-line-strong bg-bg p-5 shadow-lg"
      >
        <div className="flex flex-col gap-1">
          <h2 id={titleId} className="text-base font-semibold text-fg">
            {text.title}
          </h2>
          <p className="truncate font-mono text-xs text-fg-secondary" data-tooltip={targetUrl}>
            {targetUrl}
          </p>
        </div>

        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-fg-secondary">{text.targetsLabel}</span>
          <div className="flex flex-wrap items-center gap-x-5 gap-y-2">
            <span data-tooltip={strings.rules.skipRules.skipClipboard.description}>
              <Checkbox
                label={text.skipClipboard}
                checked={targets.skipClipboard}
                disabled={submitting}
                onChange={(checked) => setTargets((current) => ({ ...current, skipClipboard: checked }))}
              />
            </span>
            <span data-tooltip={strings.rules.skipRules.leaveBrowser.description}>
              <Checkbox
                label={text.leaveBrowser}
                checked={targets.leaveBrowser}
                disabled={submitting}
                onChange={(checked) => setTargets((current) => ({ ...current, leaveBrowser: checked }))}
              />
            </span>
          </div>
          {!hasTarget && (
            <p role="alert" className="text-xs text-danger">
              {text.noTargetSelected}
            </p>
          )}
        </div>

        <div className="flex flex-col gap-2">
          <span className="text-xs font-medium text-fg-secondary">{text.patternLabel}</span>
          <div className="flex flex-wrap gap-1.5">
            {candidates.map((candidate) => {
              const active =
                candidate.operator === operator &&
                value.trim().toLowerCase() === candidate.value.trim().toLowerCase()
              return (
                <button
                  key={`${candidate.kind}:${candidate.value}`}
                  type="button"
                  disabled={submitting}
                  data-tooltip={candidate.value}
                  onClick={() => {
                    setOperator(candidate.operator)
                    setValue(candidate.value)
                    if (serverError) setServerError(null)
                  }}
                  className={classes(
                    "inline-flex items-center rounded-full border px-2.5 py-1 text-xs font-medium transition-colors",
                    active
                      ? "border-accent bg-accent/12 text-accent"
                      : "border-line bg-input text-fg-secondary hover:bg-input-hover hover:text-fg",
                  )}
                >
                  {text.chips[candidate.kind]}
                </button>
              )
            })}
          </div>

          <div className="flex items-center gap-2">
            <SelectInput
              id={operatorId}
              aria-label={text.operatorLabel}
              value={operator}
              disabled={submitting}
              onChange={(event) => {
                setOperator(event.target.value as SkipOperator)
                if (serverError) setServerError(null)
              }}
              className="w-32 shrink-0"
            >
              {OPERATORS.map((op) => (
                <option key={op} value={op}>
                  {strings.rules.operators[op]}
                </option>
              ))}
            </SelectInput>
            <TextInput
              id={valueId}
              ref={inputRef}
              aria-label={text.valueLabel}
              value={value}
              placeholder={text.valuePlaceholder}
              disabled={submitting}
              onChange={(event) => {
                setValue(event.target.value)
                if (serverError) setServerError(null)
              }}
              className="min-w-0 flex-1"
            />
          </div>

          {validationMessage ? (
            <p role="alert" className="text-xs text-danger">
              {validationMessage}
            </p>
          ) : (
            <p className="flex items-center gap-1.5 text-xs text-fg-secondary">
              {matchesCurrent ? (
                <Check size={14} className="shrink-0 text-success" aria-hidden />
              ) : (
                <CircleAlert size={14} className="shrink-0 text-warning" aria-hidden />
              )}
              <span>
                {matchesCurrent
                  ? text.previewMatchesThis(otherMatchesCount)
                  : text.previewDoesNotMatchThis(otherMatchesCount)}
              </span>
            </p>
          )}
        </div>

        <Checkbox
          label={matchedLinks.length > 1 ? text.removeMatching(matchedLinks.length) : text.removeThis}
          checked={removeAfterSave}
          disabled={submitting}
          onChange={setRemoveAfterSave}
        />

        {serverError && <StatusMessage tone="danger" {...serverError} />}

        <div className="flex justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" disabled={submitting} onClick={onClose}>
            {strings.dialogs.cancel}
          </Button>
          <Button
            type="submit"
            variant="primary"
            loading={submitting}
            disabled={submitting || !hasTarget || patternProblem !== null}
          >
            {text.save}
          </Button>
        </div>
      </form>
    </div>
  )
}
