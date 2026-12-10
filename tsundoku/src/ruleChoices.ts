import type { FolderRule } from "./bindings/FolderRule"
import type { MenuItem } from "./components/Menu"
import { strings } from "./strings"

/** Apply a Rule…'s list: every rule by its name or number, "(Off)" after one that's off. With manual rules, they come
 * first under their heading, since they're only ever applied this way, then the automatic ones under theirs. */
export function ruleChoices(
  rules: readonly FolderRule[],
  ruleLabel: (number: number) => string,
  onChooseRule: (ruleId: string) => void,
): MenuItem[] {
  const hasManual = rules.some((rule) => rule.manual)
  const sections = strings.rules.sections
  const numbered = rules.map((rule, index) => ({ rule, number: index + 1 }))
  return [...numbered.filter(({ rule }) => rule.manual), ...numbered.filter(({ rule }) => !rule.manual)].map(
    ({ rule, number }) => ({
      label: rule.enabled ? ruleLabel(number) : strings.preview.ruleOff(ruleLabel(number)),
      onSelect: () => onChooseRule(rule.id),
      group: hasManual ? (rule.manual ? sections.manual : sections.automatic) : undefined,
    }),
  )
}
