import { Folder, FolderPen, FolderTree, Package as PackageIcon, Undo2 } from "lucide-react"
import { pickFolder } from "../api"
import type { Destination } from "../bindings/Destination"
import type { Package } from "../bindings/Package"
import type { PackagesOverview } from "../bindings/PackagesOverview"
import { useAppActions } from "../navigation"
import { packageChoiceItems } from "../packages"
import { useFolderRules, useRuleLabel } from "../queries"
import { ruleChoices } from "../ruleChoices"
import { strings } from "../strings"
import { IconButton } from "./IconButton"
import { Menu } from "./Menu"
import { MenuButton } from "./MenuButton"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

interface DestinationLineProps {
  /** Where the rules, the preset or the download folder send it. */
  destination: Destination | undefined
  /** A folder picked for this one download, which wins over `destination`. */
  chosenFolder?: string | null
  /** Picks a folder for this one download, or `null` to go back to the usual one. Without it, the line only shows. */
  onChoose?: (folder: string | null) => void
  /** A rule picked for this one download, by its ID: what it sets (its folder too) wins over every other rule. */
  chosenRuleId?: string | null
  /** Picks a rule for this one download, or `null` to go back to the matching rules. Without it, none can be picked. */
  onChooseRule?: (ruleId: string | null) => void
  /** Off when a heading above already shows the folder (Pending grouped by folder): only what picked it is left. */
  folderShown?: boolean
  /** Named package assigned to this download, overriding rule/preset folders unless a one-off `chosenFolder` wins. */
  packageInfo?: Package | null
  packages?: PackagesOverview
  onChoosePackage?: (packageId: number | null) => void
  onNewPackage?: () => void
  /** Prioritize manual and torrent-targeting rules ahead of unrelated automatic rules in Apply a Rule…. */
  prioritizeTorrents?: boolean
  disabled?: boolean
  className?: string
}

/**
 * Where a download will go, and what picked that folder: a rule, the preset or the download folder, each opening
 * where it's set, or a folder picked for this one. With `onChoose`, Change Folder… picks another for it, and Use the
 * Usual Folder drops it. With `onChooseRule`, Apply a Rule… picks a rule whose folder, preset and file name win over
 * the others' for it, whatever its conditions, the manual rules listed first, and Use the Matching Rules drops it; the
 * line names the rule picked. The preview card, each pending link and Test a Link show it. Until it's known, an empty
 * box with `className` holds its place.
 */
export function DestinationLine({
  destination,
  chosenFolder = null,
  onChoose,
  chosenRuleId = null,
  onChooseRule,
  folderShown = true,
  packageInfo = null,
  packages,
  onChoosePackage,
  onNewPackage,
  prioritizeTorrents = false,
  disabled = false,
  className,
}: DestinationLineProps) {
  const { navigate } = useAppActions()
  const ruleLabel = useRuleLabel()
  const { data: rules } = useFolderRules()
  const shown: Destination | undefined = chosenFolder
    ? { folder: chosenFolder, source: { kind: "chosen" } }
    : packageInfo
      ? { folder: packageInfo.folder, source: { kind: "package", id: packageInfo.id, name: packageInfo.name } }
      : destination
  if (!shown) return <div className={className} />
  const { source } = shown
  const sources = strings.preview.destinationSources
  // The rule picked for it, by its number, unless it's gone. When it gives the folder, the folder's source says so.
  const pickedNumber = (rules?.findIndex((rule) => rule.id === chosenRuleId) ?? -1) + 1
  const pickedRule = chosenRuleId && pickedNumber > 0 ? ruleLabel(pickedNumber) : null
  const folderFromPicked = pickedRule !== null && source.kind === "rule" && source.number === pickedNumber
  const from =
    source.kind === "rule"
      ? ([
          folderFromPicked ? sources.pickedRule(ruleLabel(source.number)) : sources.rule(ruleLabel(source.number)),
          "rules",
        ] as const)
      : source.kind === "preset"
        ? ([sources.preset, "presets"] as const)
        : source.kind === "downloadFolder"
          ? ([sources.downloadFolder, "settings"] as const)
          : null

  async function choose() {
    const folder = await pickFolder(strings.preview.chooseFolderTitle)
    if (folder) onChoose?.(folder)
  }

  return (
    <div className={classes("flex min-w-0 items-center gap-1.5 text-xs text-fg-secondary", className)}>
      {folderShown && (
        <>
          <Folder size={14} className="shrink-0" />
          <span className="truncate" data-tooltip={strings.preview.savesIn(shown.folder)}>
            {shown.folder}
          </span>
        </>
      )}
      {from ? (
        <button
          type="button"
          className="shrink-0 rounded-sm text-fg-muted transition-colors hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
          data-tooltip={
            folderFromPicked && pickedRule
              ? strings.preview.pickedRuleHint(pickedRule)
              : folderShown
                ? undefined
                : strings.preview.savesIn(shown.folder)
          }
          onClick={() => navigate(from[1], from[1] === "settings" ? "settings-downloads" : undefined)}
        >
          {folderShown ? strings.preview.destinationFrom(from[0]) : from[0]}
        </button>
      ) : source.kind === "package" ? (
        <span
          className="shrink-0 text-fg-muted"
          data-tooltip={folderShown ? undefined : strings.preview.savesIn(shown.folder)}
        >
          {folderShown ? strings.preview.destinationFrom(sources.package(source.name)) : sources.package(source.name)}
        </span>
      ) : (
        <span className="shrink-0 text-fg-muted">
          {folderShown ? strings.preview.destinationFrom(sources.chosen) : sources.chosen}
        </span>
      )}
      {pickedRule && !folderFromPicked && (
        <span className="shrink-0 text-fg-muted" data-tooltip={strings.preview.pickedRuleHint(pickedRule)}>
          {strings.preview.destinationFrom(sources.pickedRule(pickedRule))}
        </span>
      )}
      {(onChoose || onChooseRule || onChoosePackage) && (
        <span className="-my-1.5 flex shrink-0 items-center">
          {onChoose && (
            <>
              <IconButton
                label={strings.preview.chooseFolder}
                icon={FolderPen}
                disabled={disabled}
                onClick={() => void choose()}
              />
              {chosenFolder && (
                <IconButton
                  label={strings.preview.usualFolder}
                  icon={Undo2}
                  disabled={disabled}
                  onClick={() => onChoose(null)}
                />
              )}
            </>
          )}
          {onChoosePackage && packages && (
            <>
              <MenuButton
                label={strings.packages.addToPackage}
                icon={PackageIcon}
                items={packageChoiceItems({
                  packages,
                  currentPackageId: chosenFolder ? null : (packageInfo?.id ?? null),
                  onSelectPackage: (id) => onChoosePackage(id),
                  onNewPackage: () => onNewPackage?.(),
                })}
                disabled={disabled}
              />
              {packageInfo && !chosenFolder && (
                <IconButton
                  label={strings.packages.removeFromPackage}
                  icon={Undo2}
                  disabled={disabled}
                  onClick={() => onChoosePackage(null)}
                />
              )}
            </>
          )}
          {onChooseRule && rules && (
            <>
              <Menu
                label={strings.preview.applyRule}
                icon={FolderTree}
                items={ruleChoices(rules, ruleLabel, onChooseRule, { prioritizeTorrents })}
                disabled={disabled}
              />
              {pickedRule && (
                <IconButton
                  label={strings.preview.matchingRules}
                  icon={Undo2}
                  disabled={disabled}
                  onClick={() => onChooseRule(null)}
                />
              )}
            </>
          )}
        </span>
      )}
    </div>
  )
}

/** Under where a download goes, a warning when the manual rule picked for it doesn't match it, which still applies
 * (`Destination.pickedMismatch`): whether its pattern found nothing, leaving `{1}`… without a value, or only its other
 * conditions miss. Nothing otherwise. */
export function PickedRuleWarning({
  destination,
  className,
}: {
  destination: Destination | undefined
  className?: string
}) {
  const ruleLabel = useRuleLabel()
  const mismatch = destination?.pickedMismatch
  if (!mismatch) return null
  const text = strings.preview.pickedMismatch
  const rule = ruleLabel(mismatch.rule)
  return (
    <div className={className}>
      <StatusMessage
        tone="warning"
        message={mismatch.nothingCaptured ? text.nothingCaptured(rule) : text.conditions(rule)}
      />
    </div>
  )
}
