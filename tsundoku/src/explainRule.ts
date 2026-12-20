import { FolderSearch } from "lucide-react"
import type { CandidateSource } from "./bindings/CandidateSource"
import type { ConditionTrace } from "./bindings/ConditionTrace"
import type { DecisionSource } from "./bindings/DecisionSource"
import type { ExplainAspect } from "./bindings/ExplainAspect"
import type { ExplainTarget } from "./bindings/ExplainTarget"
import type { RuleField } from "./bindings/RuleField"
import type { RuleMatchTrace } from "./bindings/RuleMatchTrace"
import type { ContextMenuItem } from "./components/ContextMenu"
import type { MenuItem } from "./components/Menu"
import { formatBytes } from "./format"
import { strings } from "./strings"

const text = strings.rules.explain

/** Whether a field in "What Rules Saw" holds URLs that benefit from copy-on-click and full-URL tooltips. */
export function isCopyableUrlField(field: RuleField): boolean {
  return field === "link" || field === "page" || field === "tracker"
}

/** Formats the winning source badge shown next to each outcome in Explain Rule Match. */
export function formatDecisionSource(source: DecisionSource): string {
  switch (source.kind) {
    case "rule": {
      const base = source.name ? `${strings.rules.number(source.number)} (${source.name})` : strings.rules.number(source.number)
      const withOverride =
        source.folder_override !== null && source.folder_override !== undefined
          ? text.sources.ruleOverride(base, source.folder_override)
          : text.sources.rule(base)
      return source.picked ? `${withOverride} ${text.sources.pickedSuffix}` : withOverride
    }
    case "leaveBrowser":
      return text.sources.leaveBrowser
    case "skipClipboard":
      return text.sources.skipClipboard
    case "chosen":
      return text.sources.chosen
    case "package":
      return text.sources.package(source.name)
    case "preset":
      return text.sources.preset(source.name)
    case "setting":
      return text.sources.setting
    case "ownName":
      return text.sources.ownName
    case "notApplicable":
      return text.sources.notApplicable
  }
}

/** Formats a single rule condition trace into a concise human-readable line. */
export function formatConditionSummary(trace: ConditionTrace): string {
  const fieldLabel = strings.rules.fields[trace.field] ?? trace.field
  const opLabel = strings.rules.operators[trace.operator] ?? trace.operator
  const value = trace.value.replace(/\s*\n\s*/g, " | ")
  return `${fieldLabel} ${opLabel} "${value}"`
}

/** Formats a candidate source badge label (only when distinct from a plain primary match). */
export function candidateSourceBadge(via: CandidateSource | null): string | null {
  switch (via) {
    case "extraLink":
      return text.viaExtraLink
    case "page":
      return text.viaPage
    case "size":
      return text.viaSize
    default:
      return null
  }
}

/** Formats the matched/blocking value of a condition (turning byte strings on Size conditions into readable units). */
export function formatTraceValue(trace: ConditionTrace): string | null {
  if (trace.matchedValue === null) return null
  if (trace.field === "size") {
    const bytes = Number(trace.matchedValue)
    if (Number.isFinite(bytes) && bytes >= 0) return formatBytes(bytes)
  }
  return trace.matchedValue
}

/** Concise heading label for a rule match card in the Explain Rule Match modal. */
export function formatRuleTraceTitle(trace: RuleMatchTrace): string {
  if (trace.kind === "leaveBrowser") return text.sources.leaveBrowser
  if (trace.kind === "skipClipboard") return text.sources.skipClipboard
  if (trace.ruleNumber !== null) {
    const num = strings.rules.number(trace.ruleNumber)
    return trace.name ? `${num} — ${trace.name}` : num
  }
  return trace.name ?? text.title
}

/** Formats the aspects a rule decided into a short comma-separated string. */
export function formatDecidedAspects(aspects: readonly ExplainAspect[]): string {
  return aspects.map((aspect) => text.aspects[aspect]).join(", ")
}

/** Single `Explain Rule Match` item for row `…` menus. */
export function explainRuleMenuItem(
  onExplain: (target: ExplainTarget) => void,
  target: ExplainTarget,
): MenuItem {
  return {
    label: text.menuItem,
    icon: FolderSearch,
    onSelect: () => onExplain(target),
  }
}

/** `More → Explain Rule Match` submenu for single-item right-click context menus. */
export function moreExplainSubmenu(
  onExplain: (target: ExplainTarget) => void,
  target: ExplainTarget,
): ContextMenuItem {
  return {
    label: text.moreMenu,
    icon: FolderSearch,
    items: [explainRuleMenuItem(onExplain, target)],
  }
}
