import { useEffect, useState } from "react"
import { createPortal } from "react-dom"
import { Check, Copy, ExternalLink, FolderSearch, Loader2, Pencil, TriangleAlert, X } from "lucide-react"
import { explainRuleMatch } from "../api"
import type { ConditionTrace } from "../bindings/ConditionTrace"
import type { ExplainTarget } from "../bindings/ExplainTarget"
import type { RuleExplanation } from "../bindings/RuleExplanation"
import type { RuleMatchTrace } from "../bindings/RuleMatchTrace"
import {
  candidateSourceBadge,
  formatConditionSummary,
  formatDecidedAspects,
  formatDecisionSource,
  formatRuleTraceTitle,
  formatTraceValue,
  isCopyableUrlField,
} from "../explainRule"
import { formatBytes } from "../format"
import { strings } from "../strings"
import { Button } from "./Button"
import { IconButton } from "./IconButton"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

const text = strings.rules.explain

interface ExplainRuleModalProps {
  target: ExplainTarget
  onClose: () => void
  onEditRule: (ruleNumber: number) => void
  onEditSkipRule: (which: "skipClipboard" | "leaveBrowser") => void
  onOpenInTester: (link: string) => void
}

function targetKey(target: ExplainTarget): string {
  switch (target.kind) {
    case "pending":
      return `pending:${target.id}`
    case "queue":
      return `queue:${target.id}`
    case "history":
      return `history:${target.videoId}`
    case "torrent":
      return `torrent:${target.id}`
    case "browserSeen":
      return `browserSeen:${target.id}`
  }
}

/**
 * In-place modal explaining why Tsundoku's rules matched (or didn't match) a stored item without re-fetching URLs.
 * Shows every decision outcome, matching rules with per-condition candidate attribution (`via Page` / `via Extra Link`),
 * conditional folder override traces, and a compact copyable **What Rules Saw** table.
 */
export function ExplainRuleModal({
  target,
  onClose,
  onEditRule,
  onEditSkipRule,
  onOpenInTester,
}: ExplainRuleModalProps) {
  const key = targetKey(target)
  const [result, setResult] = useState<{ key: string; data: RuleExplanation } | null>(null)
  const [failure, setFailure] = useState<{ key: string; message: string } | null>(null)
  const [copiedValue, setCopiedValue] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    explainRuleMatch(target)
      .then((data) => {
        if (!cancelled) setResult({ key, data })
      })
      .catch((caught: unknown) => {
        if (!cancelled) {
          setFailure({
            key,
            message: caught instanceof Error ? caught.message : String(caught),
          })
        }
      })
    return () => {
      cancelled = true
    }
  }, [key, target])

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation()
        onClose()
      }
    }
    document.addEventListener("keydown", onKeyDown, true)
    return () => document.removeEventListener("keydown", onKeyDown, true)
  }, [onClose])

  const data = result?.key === key ? result.data : null
  const error = failure?.key === key ? failure.message : null
  const loading = !data && !error

  const copyValue = (value: string) => {
    void navigator.clipboard?.writeText(value).catch(() => null)
    setCopiedValue(value)
    window.setTimeout(() => {
      setCopiedValue((current) => (current === value ? null : current))
    }, 1500)
  }

  return createPortal(
    <div
      role="dialog"
      aria-modal="true"
      aria-label={text.title}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose()
      }}
    >
      <div className="flex max-h-[85vh] w-full max-w-3xl flex-col overflow-hidden rounded-xl border border-line-strong bg-bg shadow-2xl">
        <header className="flex items-start gap-3 border-b border-line px-5 py-3.5">
          <div className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-md bg-input text-accent">
            <FolderSearch size={16} aria-hidden />
          </div>
          <div className="min-w-0 flex-1">
            <h2 className="text-base font-semibold text-fg">{text.title}</h2>
            {data && (
              <p className="truncate text-xs text-fg-secondary" data-tooltip={data.title}>
                {data.title}
                {data.subtitle ? ` · ${data.subtitle}` : ""}
              </p>
            )}
          </div>
          <div className="flex shrink-0 items-center gap-1">
            {data?.link && (
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  const link = data.link
                  if (link) {
                    onClose()
                    onOpenInTester(link)
                  }
                }}
              >
                <ExternalLink size={14} aria-hidden />
                {text.openInTester}
              </Button>
            )}
            <IconButton label={strings.rules.close} icon={X} onClick={onClose} />
          </div>
        </header>

        <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-5 py-4">
          {loading && (
            <div className="flex items-center justify-center gap-2 py-12 text-sm text-fg-secondary">
              <Loader2 size={16} className="motion-safe:animate-spin" aria-hidden />
              {text.loading}
            </div>
          )}

          {error && <StatusMessage tone="danger" message={text.loadFailed} detail={error} />}

          {data && (
            <>
              {data.missingFields.length > 0 && (
                <StatusMessage
                  tone="warning"
                  message={text.missingFieldsWarning(
                    data.missingFields.map((field) => strings.rules.fields[field] ?? field).join(", "),
                  )}
                />
              )}

              {/* Outcome Summary */}
              <section className="flex flex-col gap-2">
                <h3 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">{text.outcomesTitle}</h3>
                <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                  {data.outcomes.map((outcome) => {
                    const sourceLabel = formatDecisionSource(outcome.source)
                    const clickableRule =
                      outcome.source.kind === "rule" ? outcome.source.number : null
                    const clickableSkip =
                      outcome.source.kind === "leaveBrowser"
                        ? ("leaveBrowser" as const)
                        : outcome.source.kind === "skipClipboard"
                          ? ("skipClipboard" as const)
                          : null
                    return (
                      <div
                        key={outcome.aspect}
                        className="flex flex-col gap-1 rounded-lg border border-line bg-card px-3 py-2"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
                          <span className="shrink-0 text-xs font-medium text-fg-secondary">
                            {text.aspects[outcome.aspect]}
                          </span>
                          {clickableRule !== null ? (
                            <button
                              type="button"
                              onClick={() => {
                                onClose()
                                onEditRule(clickableRule)
                              }}
                              data-tooltip={sourceLabel}
                              className="max-w-full truncate rounded bg-accent/15 px-1.5 py-0.5 text-[11px] font-medium text-accent transition-colors hover:bg-accent/25 focus-visible:outline-2 focus-visible:outline-accent"
                            >
                              {sourceLabel}
                            </button>
                          ) : clickableSkip ? (
                            <button
                              type="button"
                              onClick={() => {
                                onClose()
                                onEditSkipRule(clickableSkip)
                              }}
                              data-tooltip={sourceLabel}
                              className="max-w-full truncate rounded bg-warning/15 px-1.5 py-0.5 text-[11px] font-medium text-warning transition-colors hover:bg-warning/25 focus-visible:outline-2 focus-visible:outline-accent"
                            >
                              {sourceLabel}
                            </button>
                          ) : (
                            <span
                              data-tooltip={sourceLabel}
                              className="max-w-full truncate rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-muted"
                            >
                              {sourceLabel}
                            </span>
                          )}
                        </div>
                        <p className="truncate text-sm font-medium text-fg select-text" data-tooltip={outcome.value}>
                          {outcome.value}
                        </p>
                      </div>
                    )
                  })}
                </div>
              </section>

              {/* Matching Rules & Per-Condition Breakdown */}
              <section className="flex flex-col gap-2">
                <h3 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">
                  {text.matchingRulesTitle}
                </h3>
                {data.matchedRules.length === 0 ? (
                  <p className="rounded-lg border border-line bg-card px-3.5 py-3 text-sm text-fg-secondary">
                    {text.noMatchingRules}
                  </p>
                ) : (
                  <div className="flex flex-col gap-2.5">
                    {data.matchedRules.map((trace, index) => (
                      <RuleTraceCard
                        key={`${trace.kind}-${trace.ruleNumber ?? index}`}
                        trace={trace}
                        onEdit={() => {
                          onClose()
                          if (trace.kind === "leaveBrowser") onEditSkipRule("leaveBrowser")
                          else if (trace.kind === "skipClipboard") onEditSkipRule("skipClipboard")
                          else if (trace.ruleNumber !== null) onEditRule(trace.ruleNumber)
                        }}
                      />
                    ))}
                  </div>
                )}
              </section>

              {/* Compact What Rules Saw Table */}
              <section className="flex flex-col gap-2">
                <h3 className="text-xs font-semibold tracking-wide text-fg-muted uppercase">{text.whatRulesSaw}</h3>
                <div className="overflow-hidden rounded-lg border border-line bg-card">
                  <table className="w-full text-left text-xs">
                    <tbody className="divide-y divide-line">
                      {data.values.map((entry) => (
                        <tr key={entry.field}>
                          <th className="w-28 px-3 py-2 align-top font-medium text-fg-muted">
                            {strings.rules.fields[entry.field] ?? entry.field}
                          </th>
                          <td className="px-3 py-2">
                            <div className="flex flex-col gap-1">
                              {entry.values.map((value) => (
                                <CandidateValueRow
                                  key={value}
                                  value={value}
                                  copyable={isCopyableUrlField(entry.field)}
                                  copied={copiedValue === value}
                                  onCopy={copyValue}
                                />
                              ))}
                            </div>
                          </td>
                        </tr>
                      ))}
                      {data.extraLinks.length > 0 && (
                        <tr>
                          <th className="w-28 px-3 py-2 align-top font-medium text-fg-muted">{text.extraLinks}</th>
                          <td className="px-3 py-2">
                            <div className="flex flex-col gap-1">
                              {data.extraLinks.map((url) => (
                                <CandidateValueRow
                                  key={url}
                                  value={url}
                                  copyable
                                  copied={copiedValue === url}
                                  onCopy={copyValue}
                                />
                              ))}
                            </div>
                          </td>
                        </tr>
                      )}
                      {data.size !== null && (
                        <tr>
                          <th className="w-28 px-3 py-2 align-top font-medium text-fg-muted">{text.sizeLabel}</th>
                          <td className="px-3 py-2 font-mono text-fg tabular-nums">
                            {formatBytes(data.size)}
                          </td>
                        </tr>
                      )}
                    </tbody>
                  </table>
                </div>
              </section>
            </>
          )}
        </div>
      </div>
    </div>,
    document.body,
  )
}

function RuleTraceCard({ trace, onEdit }: { trace: RuleMatchTrace; onEdit: () => void }) {
  const isWinner = trace.decidedAspects.length > 0
  return (
    <div
      className={classes(
        "flex flex-col gap-2 rounded-lg border px-3.5 py-2.5",
        isWinner ? "border-accent/40 bg-card" : "border-line bg-card/75",
      )}
    >
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-sm font-semibold text-fg">{formatRuleTraceTitle(trace)}</span>
        {trace.kind === "picked" && (
          <span className="rounded bg-accent/15 px-1.5 py-0.5 text-[11px] font-medium text-accent">
            {text.pickedRuleBadge}
          </span>
        )}
        {trace.manual && (
          <span className="rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
            {text.manualRuleBadge}
          </span>
        )}
        {trace.kind === "catchAll" && (
          <span className="rounded bg-input px-1.5 py-0.5 text-[11px] font-medium text-fg-secondary">
            {text.catchAllBadge}
          </span>
        )}
        {(trace.kind === "leaveBrowser" || trace.kind === "skipClipboard") && (
          <span className="rounded bg-warning/15 px-1.5 py-0.5 text-[11px] font-medium text-warning">
            {text.builtInBadge}
          </span>
        )}
        {isWinner ? (
          <span className="text-xs font-medium text-accent">{formatDecidedAspects(trace.decidedAspects)}</span>
        ) : trace.kind === "picked" && !trace.matched ? (
          <span className="text-xs text-warning">{text.pickedMismatchNote}</span>
        ) : (
          <span className="text-xs text-fg-muted">{text.overriddenNote}</span>
        )}
        <Button size="sm" variant="ghost" className="ml-auto" onClick={onEdit}>
          <Pencil size={13} aria-hidden />
          {text.editRule}
        </Button>
      </div>

      {trace.conditions.length > 0 && (
        <ul className="flex flex-col gap-1.5">
          {trace.conditions.map((condition, index) => (
            <ConditionTraceRow key={index} trace={condition} index={index} />
          ))}
        </ul>
      )}

      {trace.folderOverrides.length > 0 && (
        <div className="flex flex-col gap-1.5 border-t border-line pt-2">
          <p className="text-[11px] font-semibold tracking-wide text-fg-muted uppercase">
            {text.conditionalFolders}
          </p>
          {trace.folderOverrides.map((branch) => (
            <div key={branch.number} className="flex flex-col gap-1 rounded bg-surface px-2.5 py-1.5 text-xs">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-medium text-fg">
                  {strings.rules.tester.conditionalBranch(branch.number)} → {branch.folder}
                </span>
                <span
                  className={classes(
                    "rounded px-1.5 py-0.5 text-[11px] font-medium",
                    branch.won
                      ? "bg-accent/15 text-accent"
                      : branch.matched
                        ? "bg-success/15 text-success"
                        : "bg-input text-fg-muted",
                  )}
                >
                  {branch.won ? text.wonBranch : branch.matched ? text.branchMatched : text.branchNotMatched}
                </span>
              </div>
              {branch.conditions.length > 0 && (
                <ul className="flex flex-col gap-1 pl-1">
                  {branch.conditions.map((condition, index) => (
                    <ConditionTraceRow key={index} trace={condition} index={index} />
                  ))}
                </ul>
              )}
            </div>
          ))}
          {!trace.folderOverrides.some((branch) => branch.won) && (
            <p className="text-xs text-fg-muted">{text.baseFolderApplied}</p>
          )}
        </div>
      )}
    </div>
  )
}

function ConditionTraceRow({ trace, index }: { trace: ConditionTrace; index: number }) {
  const valueText = formatTraceValue(trace)
  const viaBadge = candidateSourceBadge(trace.matchedVia)
  return (
    <li className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs">
      {trace.matched ? (
        <Check size={13} className="shrink-0 text-success" aria-hidden />
      ) : (
        <TriangleAlert size={13} className="shrink-0 text-danger" aria-hidden />
      )}
      {index > 0 && (
        <span className="rounded bg-input px-1 py-0.5 text-[10px] font-semibold text-fg-muted uppercase">
          {trace.join === "any" ? strings.rules.join.any : strings.rules.join.all}
        </span>
      )}
      <span className={classes("font-medium", trace.matched ? "text-fg" : "text-fg-secondary")}>
        {formatConditionSummary(trace)}
      </span>
      {trace.missingData && (
        <span className="rounded bg-warning/15 px-1.5 py-0.5 text-[10px] font-medium text-warning">
          {text.missingDataTag}
        </span>
      )}
      {valueText && (
        <span className="inline-flex min-w-0 items-center gap-1 text-fg-muted">
          <span>{trace.matched ? text.matchedValue : text.blockedByValue}</span>
          <code className="max-w-72 truncate rounded bg-input px-1.5 py-0.5 text-[11px] text-fg select-text" data-tooltip={valueText}>
            {valueText}
          </code>
          {viaBadge && (
            <span className="shrink-0 rounded bg-accent/15 px-1.5 py-0.5 text-[10px] font-medium text-accent">
              {viaBadge}
            </span>
          )}
        </span>
      )}
    </li>
  )
}

function CandidateValueRow({
  value,
  copyable,
  copied,
  onCopy,
}: {
  value: string
  copyable: boolean
  copied: boolean
  onCopy: (value: string) => void
}) {
  if (!copyable) {
    return (
      <span className="truncate font-mono text-fg select-text" data-tooltip={value}>
        {value}
      </span>
    )
  }
  return (
    <div className="flex min-w-0 items-center gap-1.5">
      <span className="min-w-0 flex-1 truncate font-mono text-fg select-text" data-tooltip={value}>
        {value}
      </span>
      <button
        type="button"
        onClick={() => onCopy(value)}
        data-tooltip={copied ? text.copiedUrl : text.copyUrlTooltip}
        aria-label={text.copyUrlTooltip}
        className="inline-flex shrink-0 items-center gap-1 rounded bg-input px-1.5 py-0.5 text-[11px] text-fg-secondary transition-colors hover:bg-input-hover hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
      >
        {copied ? <Check size={11} className="text-success" /> : <Copy size={11} />}
      </button>
    </div>
  )
}
