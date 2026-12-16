import { Loader2 } from "lucide-react"
import type { FolderRule } from "../../bindings/FolderRule"
import type { RuleExample } from "../../bindings/RuleExample"
import { useRuleExamples } from "../../queries"
import { strings } from "../../strings"
import { useDebouncedValue } from "../../useDebouncedValue"

const text = strings.rules.examples

/** How long the rule stays unchanged before its examples are read again, so typing a folder doesn't ask at each key. */
const SETTLE_MS = 300

/** Under Save In and File Name (TSUN-103): the history's newest downloads the rule as edited matches, each with the
 * folder and file name the rule would give it, so its placeholders show with real values. Says so when nothing
 * matches, and how many downloads couldn't be checked when a condition looks at a value History didn't keep for them
 * (TSUN-104: the size, the page, the browser, the trackers or the tags of downloads from before 0.2.173). */
export function RuleExamples({ draft }: { draft: FolderRule }) {
  const settled = useDebouncedValue(draft, SETTLE_MS)
  const { data, isPending, isError, isPlaceholderData } = useRuleExamples(settled)
  const reading = isPending || isPlaceholderData || settled !== draft
  const summary =
    data && data.matched > 0
      ? data.unchecked > 0
        ? text.matchedChecked(data.matched, data.lookedAt - data.unchecked)
        : text.matched(data.matched, data.lookedAt)
      : null

  return (
    <section aria-label={text.title} className="flex flex-col gap-2">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <span className="flex items-center gap-1.5 text-sm font-medium">
          {text.title}
          {reading && (
            <Loader2 size={12} aria-label={text.loading} className="shrink-0 animate-spin text-fg-muted" />
          )}
        </span>
        {summary && <span className="text-xs text-fg-muted tabular-nums">{summary}</span>}
      </div>
      <ExamplesBody data={data} isError={isError} />
    </section>
  )
}

function ExamplesBody({ data, isError }: { data: ReturnType<typeof useRuleExamples>["data"]; isError: boolean }) {
  if (isError) return <p className="text-xs text-danger">{text.failed}</p>
  if (!data) return null
  if (data.lookedAt === 0) return <p className="text-xs text-fg-muted">{text.emptyHistory}</p>
  const fields = data.uncheckedFields.map((field) => strings.rules.fields[field])
  const checked = data.lookedAt - data.unchecked
  if (checked === 0) return <p className="text-xs text-fg-muted">{text.noneChecked(fields, data.lookedAt)}</p>
  const uncheckedLine = data.unchecked > 0 && (
    <p className="text-xs text-fg-muted">{text.unchecked(data.unchecked, fields)}</p>
  )
  if (data.examples.length === 0)
    return (
      <>
        <p className="text-xs text-fg-muted">
          {data.unchecked > 0 ? text.noneMatchChecked(checked) : text.noneMatch(data.lookedAt)}
        </p>
        {uncheckedLine}
      </>
    )
  return (
    <>
      <ul className="flex flex-col rounded-lg border border-line bg-surface/60">
        {data.examples.map((example, index) => (
          <ExampleRow key={index} example={example} />
        ))}
      </ul>
      {data.unknownPlaceholders.length > 0 && (
        <p className="text-xs text-fg-muted">{text.unknownPlaceholders(data.unknownPlaceholders)}</p>
      )}
      {uncheckedLine}
    </>
  )
}

/** One download: its title and site, then where it would go, the file's name brighter than its folder. */
function ExampleRow({ example }: { example: RuleExample }) {
  const label = `${example.title} · ${example.site}`
  return (
    <li className="flex min-w-0 flex-col gap-0.5 border-line px-3 py-2 not-first:border-t">
      <p data-tooltip={label} className="truncate text-xs text-fg-secondary">
        {label}
      </p>
      <p className="font-mono text-xs break-all select-text">
        <span className="text-fg-secondary">
          {example.folder}
          {example.fileName !== null && !/[\\/]$/.test(example.folder) && "\\"}
        </span>
        {example.fileName !== null && <span className="text-fg">{example.fileName}</span>}
      </p>
    </li>
  )
}
