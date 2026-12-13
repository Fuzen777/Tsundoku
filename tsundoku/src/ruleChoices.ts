import type { FolderRule } from "./bindings/FolderRule"
import type { MenuItem } from "./components/Menu"
import { strings } from "./strings"
import { matchesRuleFilter } from "./views/rules/ruleFilters"

export interface RuleChoicesOptions {
  /** Place manual rules and torrent-targeting rules ahead of unrelated site-specific rules (used in Torrents). */
  prioritizeTorrents?: boolean
}

/**
 * Apply a Rule…'s list: every rule by its name or number, "(Off)" after one that's off. Manual rules come first under
 * their heading, then automatic rules (with torrent-applicable rules hoisted ahead of unrelated rules when
 * `prioritizeTorrents` is true).
 */
export function ruleChoices(
  rules: readonly FolderRule[],
  ruleLabel: (number: number) => string,
  onChooseRule: (ruleId: string) => void,
  options: RuleChoicesOptions = {},
): MenuItem[] {
  const sections = strings.rules.sections
  const numbered = rules.map((rule, index) => ({ rule, number: index + 1 }))
  const manual = numbered.filter(({ rule }) => rule.manual)
  const automatic = numbered.filter(({ rule }) => !rule.manual)
  const toMenuItem = (
    { rule, number }: { rule: FolderRule; number: number },
    group: string | undefined,
  ): MenuItem => ({
    label: rule.enabled ? ruleLabel(number) : strings.preview.ruleOff(ruleLabel(number)),
    onSelect: () => onChooseRule(rule.id),
    group,
  })

  if (!options.prioritizeTorrents) {
    const hasManual = manual.length > 0
    return [
      ...manual.map((entry) => toMenuItem(entry, hasManual ? sections.manual : undefined)),
      ...automatic.map((entry) => toMenuItem(entry, hasManual ? sections.automatic : undefined)),
    ]
  }

  const torrentAutomatic = automatic.filter(({ rule }) => matchesRuleFilter(rule, "torrents"))
  const otherAutomatic = automatic.filter(({ rule }) => !matchesRuleFilter(rule, "torrents"))
  const nonEmptyBuckets = [manual.length > 0, torrentAutomatic.length > 0, otherAutomatic.length > 0].filter(
    Boolean,
  ).length
  const showGroups = nonEmptyBuckets > 1
  const otherGroup = torrentAutomatic.length > 0 ? sections.otherAutomatic : sections.automatic

  return [
    ...manual.map((entry) => toMenuItem(entry, showGroups ? sections.manual : undefined)),
    ...torrentAutomatic.map((entry) => toMenuItem(entry, showGroups ? sections.torrent : undefined)),
    ...otherAutomatic.map((entry) => toMenuItem(entry, showGroups ? otherGroup : undefined)),
  ]
}
