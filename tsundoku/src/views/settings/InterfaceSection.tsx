import type { DoubleClickAction } from "../../bindings/DoubleClickAction"
import type { DoubleClickSettings } from "../../bindings/DoubleClickSettings"
import type { StartPage } from "../../bindings/StartPage"
import type { StartView } from "../../bindings/StartView"
import { Button } from "../../components/Button"
import { Card } from "../../components/Card"
import { ExactBandwidthSetting } from "../../components/ExactBandwidth"
import { Checkbox, SelectInput } from "../../components/Field"
import { Section } from "../../components/Section"
import { SegmentedControl } from "../../components/SegmentedControl"
import { StatusMessage } from "../../components/StatusMessage"
import {
  DEFAULT_DOUBLE_CLICK_SETTINGS,
  DOUBLE_CLICK_FAMILIES,
  executablesAction,
  hasDoubleClickOverrides,
  type DoubleClickFamily,
} from "../../doubleClickAction"
import {
  useSaveAddingOptions,
  useSaveAppearanceOptions,
  useSaveDownloadOptions,
  useSaveNavigationOptions,
} from "../../queries"
import { START_VIEWS } from "../../startPage"
import { strings } from "../../strings"

const text = strings.settings
const dcText = text.doubleClick

type FamilyChoice = "global" | DoubleClickAction
type ExecutableChoice = "system" | "folder"

const START_PAGE_OPTIONS = (["lastVisited", "fixed", "smart"] as const).map((value) => ({
  value,
  label: text.startPage.choices[value],
}))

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
  const navigation = useSaveNavigationOptions()
  const appearance = useSaveAppearanceOptions()
  const startPage = navigation.options?.startPage ?? "lastVisited"
  const switchWhenItemsArrive = navigation.options?.switchWhenItemsArrive ?? true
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
      executables: "system",
    })
  }

  return (
    <Section title={text.interfaceBehavior}>
      <Card className="flex flex-col gap-4 p-4">
        <div id="settings-start-page" className="flex scroll-mt-4 flex-col gap-1.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-sm font-semibold text-fg">{text.startPage.title}</h3>
            <div className="flex flex-wrap items-center gap-2">
              {startPage === "fixed" && (
                <SelectInput
                  aria-label={text.startPage.fixedView}
                  className="w-40"
                  value={navigation.options?.fixedView ?? "queue"}
                  disabled={!navigation.options}
                  onChange={(event) => void navigation.save({ fixedView: event.target.value as StartView })}
                >
                  {START_VIEWS.map((view) => (
                    <option key={view} value={view}>
                      {strings.nav[view]}
                    </option>
                  ))}
                </SelectInput>
              )}
              <SegmentedControl<StartPage>
                label={text.startPage.title}
                value={startPage}
                disabled={!navigation.options}
                options={START_PAGE_OPTIONS}
                onChange={(next) => void navigation.save({ startPage: next })}
              />
            </div>
          </div>
          <p className="text-xs text-fg-muted">{text.startPage.hints[startPage]}</p>
          {navigation.error && <StatusMessage tone="danger" {...navigation.error} />}
        </div>
        <div id="settings-switch-tabs" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.startPage.switchWhenItemsArrive}
            checked={switchWhenItemsArrive}
            disabled={!navigation.options}
            onChange={(checked) => void navigation.save({ switchWhenItemsArrive: checked })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.startPage.switchWhenItemsArriveHint}</p>
          <div className="pl-6">
            <Checkbox
              label={text.startPage.switchToFeedsWhenFound}
              checked={navigation.options?.switchToFeedsWhenFound ?? true}
              disabled={!navigation.options || !switchWhenItemsArrive}
              onChange={(checked) => void navigation.save({ switchToFeedsWhenFound: checked })}
            />
          </div>
        </div>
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
                        value={executablesAction(doubleClick)}
                        disabled={disabled}
                        options={EXECUTABLE_OPTIONS}
                        middleClickClear={{
                          active: executablesAction(doubleClick) === "folder",
                          onClear: () => saveFamily("executables", "system"),
                        }}
                        onChange={(next) => saveFamily("executables", next)}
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
        <div id="settings-size-totals" className="flex scroll-mt-4 flex-col gap-1">
          <Checkbox
            label={text.showSizeTotals}
            checked={appearance.options?.showSizeTotals ?? true}
            disabled={!appearance.options}
            onChange={(showSizeTotals) => void appearance.save({ showSizeTotals })}
          />
          <p className="pl-6 text-xs text-fg-muted">{text.showSizeTotalsHint}</p>
          {appearance.error && <StatusMessage tone="danger" {...appearance.error} />}
        </div>
        <ExactBandwidthSetting />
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
