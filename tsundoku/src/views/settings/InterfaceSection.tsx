import type { DoubleClickAction } from "../../bindings/DoubleClickAction"
import type { DoubleClickSettings } from "../../bindings/DoubleClickSettings"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { Checkbox } from "../../components/Field"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import {
  DEFAULT_DOUBLE_CLICK_SETTINGS,
  DOUBLE_CLICK_FAMILIES,
  hasDoubleClickOverrides,
  type DoubleClickFamily,
} from "../../doubleClickAction"
import { useSaveAddingOptions, useSaveDownloadOptions } from "../../queries"
import { strings } from "../../strings"

const text = strings.settings
const dcText = text.doubleClick

type FamilyChoice = "global" | DoubleClickAction
type ExecutableChoice = "global" | "system" | "folder"

const GLOBAL_OPTIONS = [
  { value: "inApp" as const, label: dcText.actions.inApp },
  { value: "system" as const, label: dcText.actions.system },
  { value: "folder" as const, label: dcText.actions.folder },
]

const FAMILY_OPTIONS = [
  { value: "global" as const, label: dcText.actions.global },
  { value: "inApp" as const, label: dcText.actions.inApp },
  { value: "system" as const, label: dcText.actions.system },
  { value: "folder" as const, label: dcText.actions.folder },
]

const EXECUTABLE_OPTIONS = [
  { value: "global" as const, label: dcText.actions.global },
  { value: "system" as const, label: dcText.actions.system },
  { value: "folder" as const, label: dcText.actions.folder },
]

/**
 * Settings → General → Interface & Behavior: built-in previewer double-click routing, full-page picking, and
 * automatic profile pre-fetching in Pending.
 */
export function InterfaceSection() {
  const downloads = useSaveDownloadOptions()
  const adding = useSaveAddingOptions()
  const doubleClick = downloads.options?.doubleClick ?? DEFAULT_DOUBLE_CLICK_SETTINGS
  const disabled = !downloads.options

  const saveDoubleClick = (patch: Partial<DoubleClickSettings>) => {
    void downloads.save({ doubleClick: { ...doubleClick, ...patch } })
  }

  const saveFamily = (family: DoubleClickFamily, value: DoubleClickAction | null) => {
    saveDoubleClick({ [family]: value } as Partial<DoubleClickSettings>)
  }

  const resetOverrides = () => {
    saveDoubleClick({
      images: null,
      videos: null,
      audio: null,
      documents: null,
      textAndCode: null,
      archives: null,
      executables: null,
    })
  }

  return (
    <Section title={text.interfaceBehavior}>
      <Card className="flex flex-col gap-4 p-4">
        <div id="settings-double-click-preview" className="flex scroll-mt-4 flex-col gap-3">
          <div className="flex flex-col gap-1">
            <h3 className="text-sm font-semibold text-fg">{dcText.title}</h3>
            <p className="text-xs text-fg-muted">{dcText.hint}</p>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="text-sm font-medium text-fg">{dcText.global}</span>
            <SegmentedControl<DoubleClickAction>
              label={dcText.global}
              value={doubleClick.global}
              disabled={disabled}
              options={GLOBAL_OPTIONS}
              onChange={(global) => saveDoubleClick({ global })}
            />
          </div>
          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-semibold text-fg-secondary">{dcText.perFamily}</span>
              {hasDoubleClickOverrides(doubleClick) && (
                <Button size="sm" variant="ghost" disabled={disabled} onClick={resetOverrides}>
                  {dcText.resetOverrides}
                </Button>
              )}
            </div>
            <div className="divide-y divide-line rounded-md border border-line bg-surface/50">
              {DOUBLE_CLICK_FAMILIES.map((family) => {
                const override = doubleClick[family]
                const isExecutable = family === "executables"
                return (
                  <div key={family} className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-3 py-2">
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-medium text-fg">{dcText.families[family]}</p>
                      <p className="text-xs text-fg-muted">{dcText.familyHints[family]}</p>
                    </div>
                    {isExecutable ? (
                      <SegmentedControl<ExecutableChoice>
                        label={dcText.families[family]}
                        value={override === "system" || override === "folder" ? override : "global"}
                        disabled={disabled}
                        options={EXECUTABLE_OPTIONS}
                        middleClickClear={{
                          active: override !== null,
                          onClear: () => saveFamily("executables", null),
                        }}
                        onChange={(next) => saveFamily("executables", next === "global" ? null : next)}
                      />
                    ) : (
                      <SegmentedControl<FamilyChoice>
                        label={dcText.families[family]}
                        value={override ?? "global"}
                        disabled={disabled}
                        options={FAMILY_OPTIONS}
                        middleClickClear={{
                          active: override !== null,
                          onClear: () => saveFamily(family, null),
                        }}
                        onChange={(next) => saveFamily(family, next === "global" ? null : next)}
                      />
                    )}
                  </div>
                )
              })}
            </div>
            <div className="mt-1 flex flex-col gap-1">
              <Checkbox
                label={dcText.confirmLaunchExecutables}
                checked={doubleClick.confirmLaunchExecutables}
                disabled={disabled}
                onChange={(confirmLaunchExecutables) => saveDoubleClick({ confirmLaunchExecutables })}
              />
              <p className="pl-6 text-xs text-fg-muted">{dcText.confirmLaunchExecutablesHint}</p>
            </div>
          </div>
        </div>
        <div id="settings-pick-in-full-page" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.pickInFullPage}
            checked={adding.options?.pickInFullPage ?? true}
            disabled={!adding.options}
            onChange={(pickInFullPage) => void adding.save({ pickInFullPage })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.pickInFullPageHint}</p>
        </div>
        <div id="settings-prefetch-profiles" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.prefetchProfiles}
            checked={adding.options?.prefetchProfiles ?? false}
            disabled={!adding.options}
            onChange={(prefetchProfiles) => void adding.save({ prefetchProfiles })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.prefetchProfilesHint}</p>
        </div>
        {downloads.error && <StatusMessage tone="danger" {...downloads.error} />}
        {adding.error && <StatusMessage tone="danger" {...adding.error} />}
      </Card>
    </Section>
  )
}
