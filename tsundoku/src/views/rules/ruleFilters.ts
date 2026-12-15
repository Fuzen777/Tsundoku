import type { DownloadSource } from "../../bindings/DownloadSource"
import type { FileType } from "../../bindings/FileType"
import type { FolderRule } from "../../bindings/FolderRule"
import type { Preset } from "../../bindings/Preset"
import type { SkipRule } from "../../bindings/SkipRule"
import { DEFAULT_FILE_TYPES } from "../../fileTypes"
import { strings } from "../../strings"
import { DOWNLOAD_SOURCES, kindLabel, tagList } from "./ruleLabels"

/** The quick filter chips over Rules: every rule, torrent-targeting rules, browser-targeting rules, or manual rules. */
export type RuleFilter = "all" | "torrents" | "browser" | "manual"

export const RULE_FILTERS: readonly RuleFilter[] = ["all", "torrents", "browser", "manual"]

/** Extra context used to match user-visible labels (rule numbers, preset names, file types, sources) while searching. */
export interface RuleSearchContext {
  presets?: readonly Preset[]
  fileTypes?: readonly FileType[]
  number?: number
}

/** Whether a rule belongs in the selected quick filter chip. */
export function matchesRuleFilter(rule: FolderRule, filter: RuleFilter): boolean {
  switch (filter) {
    case "all":
      return true
    case "manual":
      return rule.manual
    case "torrents": {
      const allConditions = [
        ...rule.conditions,
        ...(rule.folderOverrides ?? []).flatMap((branch) => branch.conditions),
      ]
      return (
        rule.seed !== undefined ||
        Boolean(rule.torrentFolder?.trim()) ||
        allConditions.some((condition) => {
          if (condition.field === "tracker") return true
          if (
            condition.field === "source" &&
            (condition.operator === "is" || condition.operator === "contains" || condition.operator === "matches")
          ) {
            return condition.value.toLowerCase().includes("torrent")
          }
          if (condition.field === "site" && (condition.operator === "is" || condition.operator === "contains")) {
            return tagList(condition.value).some((value) => value.toLowerCase() === "torrent")
          }
          return false
        })
      )
    }
    case "browser": {
      const allConditions = [
        ...rule.conditions,
        ...(rule.folderOverrides ?? []).flatMap((branch) => branch.conditions),
      ]
      return (
        rule.takeBrowser !== undefined ||
        allConditions.some((condition) => {
          if (condition.field === "page") return true
          if (
            condition.field === "source" &&
            (condition.operator === "is" || condition.operator === "contains" || condition.operator === "matches")
          ) {
            return condition.value.toLowerCase().includes("browser")
          }
          return false
        })
      )
    }
  }
}

/** Whether a rule matches the search text across its name, number, destination, file name, preset, and conditions. */
export function matchesRuleSearch(rule: FolderRule, query: string, context: RuleSearchContext = {}): boolean {
  const needle = query.trim().toLowerCase()
  if (!needle) return true
  const presets = context.presets ?? []
  const fileTypes = context.fileTypes ?? DEFAULT_FILE_TYPES
  const candidates: string[] = [
    rule.name,
    rule.folder,
    rule.fileName,
    ...(rule.folderOverrides ?? []).map((branch) => branch.folder),
  ]
  if (context.number !== undefined) candidates.push(strings.rules.number(context.number))
  if (rule.presetId !== null) {
    const presetName = presets.find((preset) => preset.id === rule.presetId)?.name
    if (presetName) candidates.push(presetName)
  }
  const allConditions = [...rule.conditions, ...(rule.folderOverrides ?? []).flatMap((branch) => branch.conditions)]
  for (const condition of allConditions) {
    candidates.push(condition.value)
    if (condition.field === "preset") {
      for (const id of tagList(condition.value)) {
        const presetName = presets.find((preset) => preset.id === id)?.name
        if (presetName) candidates.push(presetName)
      }
    } else if (condition.field === "kind") {
      for (const id of tagList(condition.value)) {
        candidates.push(kindLabel(id, fileTypes))
      }
    } else if (condition.field === "source") {
      for (const value of tagList(condition.value)) {
        if (isDownloadSource(value)) candidates.push(strings.rules.sources[value])
      }
    }
  }
  return candidates.some((candidate) => candidate.toLowerCase().includes(needle))
}

/** Counts how many rules match the active search query under each quick filter chip. */
export function countRulesByFilter(
  rules: readonly FolderRule[],
  query: string,
  context: Omit<RuleSearchContext, "number"> = {},
): Record<RuleFilter, number> {
  const counts: Record<RuleFilter, number> = { all: 0, torrents: 0, browser: 0, manual: 0 }
  rules.forEach((rule, index) => {
    if (!matchesRuleSearch(rule, query, { ...context, number: index + 1 })) return
    for (const filter of RULE_FILTERS) {
      if (matchesRuleFilter(rule, filter)) counts[filter] += 1
    }
  })
  return counts
}

/** Built-in skip rule target section. */
export type SkipRuleTarget = "clipboard" | "browser"

/** Whether a built-in skip rule belongs under the selected quick filter chip. */
export function matchesSkipRuleFilter(filter: RuleFilter, target: SkipRuleTarget): boolean {
  switch (filter) {
    case "all":
      return true
    case "browser":
      return target === "browser"
    case "torrents":
    case "manual":
      return false
  }
}

/** Whether a built-in skip rule matches the active search text across its title, description and condition values. */
export function matchesSkipRuleSearch(
  rule: SkipRule,
  title: string,
  description: string,
  query: string,
  fileTypes: readonly FileType[] = DEFAULT_FILE_TYPES,
): boolean {
  const needle = query.trim().toLowerCase()
  if (!needle) return true
  const candidates: string[] = [title, description]
  for (const condition of rule.conditions) {
    candidates.push(condition.value)
    if (condition.field === "kind") {
      for (const id of tagList(condition.value)) {
        candidates.push(kindLabel(id, fileTypes))
      }
    } else if (condition.field === "source") {
      for (const value of tagList(condition.value)) {
        if (isDownloadSource(value)) candidates.push(strings.rules.sources[value])
      }
    }
  }
  return candidates.some((candidate) => candidate.toLowerCase().includes(needle))
}

function isDownloadSource(value: string): value is DownloadSource {
  return (DOWNLOAD_SOURCES as readonly string[]).includes(value)
}
