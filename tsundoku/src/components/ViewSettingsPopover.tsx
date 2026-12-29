import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react"
import { createPortal } from "react-dom"
import { ArrowUpRight, Settings } from "lucide-react"
import type { DoubleClickAction } from "../bindings/DoubleClickAction"
import type { NewItemsStart } from "../bindings/NewItemsStart"
import type { SeedUntil } from "../bindings/SeedUntil"
import type { WatchedSchedule } from "../bindings/WatchedSchedule"
import { useAppActions } from "../navigation"
import {
  useSaveAddingOptions,
  useSaveAppearanceOptions,
  useSaveDownloadOptions,
  useSaveNavigationOptions,
  useSaveTorrentOptions,
  useSaveWatchedOptions,
  useWatchedSources,
} from "../queries"
import {
  VIEW_QUICK_SETTINGS,
  type QuickSettingControlId,
  type QuickSettingsViewId,
} from "../settingsCatalog"
import { useIdentity } from "../identity"
import { strings } from "../strings"
import { hasActiveWatchedSchedule, switchWatchedScheduleMode } from "../watchedSchedule"
import { NEW_ITEMS_STARTS } from "../watchedSources"
import { Button } from "./Button"
import { Checkbox, SelectInput } from "./Field"
import { IconButton } from "./IconButton"
import { SegmentedControl } from "./SegmentedControl"
import { StatusMessage } from "./StatusMessage"
import { classes } from "./styles"

/** Room kept from the window's edges, in pixels. */
const EDGE = 8
/** Gap between the header gear button and the popover, in pixels. */
const GAP_PX = 4

type PopoverPlace = { x: number; y: number }

const DOUBLE_CLICK_OPTIONS: readonly { value: DoubleClickAction; label: string }[] = [
  { value: "inApp", label: strings.settings.doubleClick.actions.inApp },
  { value: "system", label: strings.settings.doubleClick.actions.system },
  { value: "folder", label: strings.settings.doubleClick.actions.folder },
]

const SEED_UNTIL_OPTIONS: readonly SeedUntil[] = ["ratioOrTime", "stopped", "notAtAll"]

const SCHEDULE_MODE_OPTIONS: readonly { value: WatchedSchedule["kind"]; label: string }[] = [
  { value: "off", label: strings.settings.watchedSchedule.modes.off },
  { value: "auto", label: strings.settings.watchedSchedule.modes.auto },
  { value: "manual", label: strings.settings.watchedSchedule.modes.manual },
]

const NEW_ITEMS_START_OPTIONS: readonly { value: NewItemsStart; label: string }[] = NEW_ITEMS_STARTS.map(
  (start) => ({ value: start, label: strings.watched.newItemsStarts[start] }),
)

interface ViewSettingsButtonProps {
  view: QuickSettingsViewId
}

/** Ghost Settings gear button placed at the right end of a view's `<Page>` header to open its quick-settings popover. */
export function ViewSettingsButton({ view }: ViewSettingsButtonProps) {
  const anchorRef = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  const viewLabel = strings.nav[view]
  const buttonLabel = strings.quickSettings.buttonLabel(viewLabel)

  return (
    <>
      <IconButton
        ref={anchorRef}
        label={buttonLabel}
        icon={Settings}
        variant="ghost"
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen((was) => !was)}
      />
      {open && (
        <ViewSettingsPopover
          view={view}
          anchorRef={anchorRef}
          onClose={(why) => {
            setOpen(false)
            if (why === "escape") anchorRef.current?.focus()
          }}
        />
      )}
    </>
  )
}

interface ViewSettingsPopoverProps {
  view: QuickSettingsViewId
  anchorRef: RefObject<HTMLButtonElement | null>
  onClose: (why: "escape" | "elsewhere" | "navigate") => void
}

/** Portaled quick-settings popover showing the settings most relevant to the current working view. */
export function ViewSettingsPopover({ view, anchorRef, onClose }: ViewSettingsPopoverProps) {
  const panel = useRef<HTMLDivElement>(null)
  const [place, setPlace] = useState<PopoverPlace | null>(null)
  const { navigate } = useAppActions()
  const config = VIEW_QUICK_SETTINGS[view]
  const viewLabel = strings.nav[view]
  const title = strings.quickSettings.buttonLabel(viewLabel)

  const close = useRef(onClose)
  useLayoutEffect(() => {
    close.current = onClose
  })

  useLayoutEffect(() => {
    const element = panel.current
    if (!element) return
    const placeNow = () => {
      const anchor = anchorRef.current?.getBoundingClientRect()
      if (!anchor || anchor.width === 0) {
        close.current("elsewhere")
        return
      }
      const { width, height } = element.getBoundingClientRect()
      const x = Math.max(EDGE, Math.min(anchor.right - width, window.innerWidth - width - EDGE))
      const y = Math.max(EDGE, Math.min(anchor.bottom + GAP_PX, window.innerHeight - height - EDGE))
      setPlace({ x, y })
    }
    placeNow()
    window.addEventListener("resize", placeNow)
    return () => window.removeEventListener("resize", placeNow)
  }, [anchorRef])

  useEffect(() => {
    const closeOnOutsideClick = (event: MouseEvent) => {
      const target = event.target as Node
      if (panel.current?.contains(target) || anchorRef.current?.contains(target)) return
      close.current("elsewhere")
    }
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return
      event.preventDefault()
      event.stopPropagation()
      close.current("escape")
    }
    document.addEventListener("mousedown", closeOnOutsideClick)
    document.addEventListener("keydown", closeOnEscape)
    return () => {
      document.removeEventListener("mousedown", closeOnOutsideClick)
      document.removeEventListener("keydown", closeOnEscape)
    }
  }, [anchorRef])

  const openAllSettings = () => {
    close.current("navigate")
    navigate("settings", config.settingsSection)
  }

  return createPortal(
    <div
      ref={panel}
      role="dialog"
      aria-label={title}
      style={{ left: place?.x ?? 0, top: place?.y ?? 0 }}
      className={classes(
        "fixed z-50 flex max-h-[calc(100vh-72px)] w-88 max-w-[calc(100vw-16px)] flex-col gap-3 overflow-y-auto rounded-md border border-line-strong bg-bg p-4 shadow-lg",
        !place && "opacity-0",
      )}
    >
      <h3 className="text-xs font-semibold text-fg-secondary">{title}</h3>
      <div className="flex flex-col gap-2.5">
        {config.controls.map((control) => (
          <QuickSettingControl key={control} view={view} control={control} />
        ))}
      </div>
      <div className="border-t border-line pt-2.5">
        <Button size="sm" variant="ghost" className="w-full justify-between px-1.5" onClick={openAllSettings}>
          <span>{strings.quickSettings.allSettings(viewLabel)}</span>
          <ArrowUpRight size={14} className="shrink-0 text-fg-muted" aria-hidden />
        </Button>
      </div>
    </div>,
    document.body,
  )
}

function QuickSettingControl({ view, control }: { view: QuickSettingsViewId; control: QuickSettingControlId }) {
  switch (control) {
    case "showSizeTotals":
      return <ShowSizeTotalsControl />
    case "unpackArchives":
    case "inspectRemoteZip":
    case "doubleClickGlobal":
    case "confirmLaunchExecutables":
      return <DownloadQuickControl view={view} control={control} />
    case "switchWhenItemsArrive":
    case "switchToFeedsWhenFound":
      return <NavigationQuickControl control={control} />
    case "notifyFailures":
    case "notifyFinished":
    case "downloadRightAway":
    case "pickInFullPage":
    case "prefetchProfiles":
      return <AddingQuickControl control={control} />
    case "seedingMode":
    case "unfinishedOn":
    case "fromFolderOn":
    case "openMagnets":
    case "openTorrentFiles":
      return <TorrentQuickControl view={view} control={control} />
    case "newItemsStart":
    case "watchedScheduleMode":
    case "notifyNew":
      return <WatchedQuickControl control={control} />
  }
}

function ShowSizeTotalsControl() {
  const appearance = useSaveAppearanceOptions()
  return (
    <div className="flex flex-col gap-1">
      <Checkbox
        label={strings.settings.showSizeTotals}
        checked={appearance.options?.showSizeTotals ?? true}
        disabled={!appearance.options}
        onChange={(showSizeTotals) => void appearance.save({ showSizeTotals })}
      />
      {appearance.error && <StatusMessage tone="danger" {...appearance.error} />}
    </div>
  )
}

function DownloadQuickControl({
  view,
  control,
}: {
  view: QuickSettingsViewId
  control: "unpackArchives" | "inspectRemoteZip" | "doubleClickGlobal" | "confirmLaunchExecutables"
}) {
  const downloads = useSaveDownloadOptions()
  const options = downloads.options
  return (
    <div className="flex flex-col gap-1">
      {control === "unpackArchives" && (
        <Checkbox
          label={strings.settings.unpackArchives}
          checked={options?.unpack.enabled ?? true}
          disabled={!options}
          onChange={(enabled) => options && void downloads.save({ unpack: { ...options.unpack, enabled } })}
        />
      )}
      {control === "inspectRemoteZip" && (
        <Checkbox
          label={strings.settings.inspectRemoteZip}
          checked={options?.unpack.inspectRemoteZip ?? false}
          disabled={!options}
          onChange={(inspectRemoteZip) =>
            options && void downloads.save({ unpack: { ...options.unpack, inspectRemoteZip } })
          }
        />
      )}
      {control === "doubleClickGlobal" && (
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-fg">{strings.settings.doubleClick.title}</span>
          <SegmentedControl<DoubleClickAction>
            label={`${strings.nav[view]} ${strings.settings.doubleClick.title}`}
            value={options?.doubleClick.global ?? "inApp"}
            disabled={!options}
            options={DOUBLE_CLICK_OPTIONS}
            onChange={(global) => options && void downloads.save({ doubleClick: { ...options.doubleClick, global } })}
          />
        </div>
      )}
      {control === "confirmLaunchExecutables" && (
        <Checkbox
          label={strings.settings.doubleClick.confirmLaunchExecutables}
          checked={options?.doubleClick.confirmLaunchExecutables ?? false}
          disabled={!options}
          onChange={(confirmLaunchExecutables) =>
            options && void downloads.save({ doubleClick: { ...options.doubleClick, confirmLaunchExecutables } })
          }
        />
      )}
      {downloads.error && <StatusMessage tone="danger" {...downloads.error} />}
    </div>
  )
}

function NavigationQuickControl({ control }: { control: "switchWhenItemsArrive" | "switchToFeedsWhenFound" }) {
  const navigation = useSaveNavigationOptions()
  const switchWhenItemsArrive = navigation.options?.switchWhenItemsArrive ?? true
  return (
    <div className="flex flex-col gap-1">
      {control === "switchWhenItemsArrive" ? (
        <Checkbox
          label={strings.settings.startPage.switchWhenItemsArrive}
          checked={switchWhenItemsArrive}
          disabled={!navigation.options}
          onChange={(next) => void navigation.save({ switchWhenItemsArrive: next })}
        />
      ) : (
        <>
          <Checkbox
            label={strings.settings.startPage.switchToFeedsWhenFound}
            checked={navigation.options?.switchToFeedsWhenFound ?? true}
            disabled={!navigation.options || !switchWhenItemsArrive}
            onChange={(switchToFeedsWhenFound) => void navigation.save({ switchToFeedsWhenFound })}
          />
          {!switchWhenItemsArrive && (
            <p className="pl-6 text-xs text-fg-muted">{strings.quickSettings.switchToFeedsNeedsAutoSwitch}</p>
          )}
        </>
      )}
      {navigation.error && <StatusMessage tone="danger" {...navigation.error} />}
    </div>
  )
}

function AddingQuickControl({
  control,
}: {
  control: "notifyFailures" | "notifyFinished" | "downloadRightAway" | "pickInFullPage" | "prefetchProfiles"
}) {
  const adding = useSaveAddingOptions()
  const options = adding.options
  const meta = {
    notifyFailures: {
      label: strings.settings.notifyFailures,
      checked: options?.notifyFailures ?? true,
      onChange: (notifyFailures: boolean) => void adding.save({ notifyFailures }),
    },
    notifyFinished: {
      label: strings.settings.notifyFinished,
      checked: options?.notifyFinished ?? true,
      onChange: (notifyFinished: boolean) => void adding.save({ notifyFinished }),
    },
    downloadRightAway: {
      label: strings.settings.downloadRightAway,
      checked: options?.downloadRightAway ?? false,
      onChange: (downloadRightAway: boolean) => void adding.save({ downloadRightAway }),
    },
    pickInFullPage: {
      label: strings.settings.pickInFullPage,
      checked: options?.pickInFullPage ?? true,
      onChange: (pickInFullPage: boolean) => void adding.save({ pickInFullPage }),
    },
    prefetchProfiles: {
      label: strings.settings.prefetchProfiles,
      checked: options?.prefetchProfiles ?? false,
      onChange: (prefetchProfiles: boolean) => void adding.save({ prefetchProfiles }),
    },
  }[control]

  return (
    <div className="flex flex-col gap-1">
      <Checkbox label={meta.label} checked={meta.checked} disabled={!options} onChange={meta.onChange} />
      {adding.error && <StatusMessage tone="danger" {...adding.error} />}
    </div>
  )
}

function TorrentQuickControl({
  view,
  control,
}: {
  view: QuickSettingsViewId
  control: "seedingMode" | "unfinishedOn" | "fromFolderOn" | "openMagnets" | "openTorrentFiles"
}) {
  const { isDev } = useIdentity()
  const torrents = useSaveTorrentOptions()
  const options = torrents.options
  const selectId = `quick-settings-${view}-seeding-mode`
  return (
    <div className="flex flex-col gap-1">
      {control === "seedingMode" && (
        <div className="flex flex-col gap-1">
          <label htmlFor={selectId} className="text-xs font-medium text-fg">
            {strings.settings.seeding}
          </label>
          <SelectInput
            id={selectId}
            className="w-full"
            value={options?.seeding.until ?? "ratioOrTime"}
            disabled={!options}
            onChange={(event) =>
              options &&
              void torrents.save({ seeding: { ...options.seeding, until: event.target.value as SeedUntil } })
            }
          >
            {SEED_UNTIL_OPTIONS.map((until) => (
              <option key={until} value={until}>
                {strings.settings.seedUntilChoices[until].label}
              </option>
            ))}
          </SelectInput>
        </div>
      )}
      {control === "unfinishedOn" && (
        <Checkbox
          label={strings.settings.unfinishedOn}
          checked={options?.unfinished.on ?? true}
          disabled={!options}
          onChange={(on) => options && void torrents.save({ unfinished: { ...options.unfinished, on } })}
        />
      )}
      {control === "fromFolderOn" && (
        <Checkbox
          label={strings.settings.fromFolderOn}
          checked={options?.folder.on ?? false}
          disabled={!options}
          onChange={(on) => options && void torrents.save({ folder: { ...options.folder, on } })}
        />
      )}
      {control === "openMagnets" && (
        <Checkbox
          label={strings.settings.openMagnets}
          checked={options?.handlers.magnet ?? false}
          disabled={!options || isDev}
          onChange={(magnet) => options && void torrents.save({ handlers: { ...options.handlers, magnet } })}
        />
      )}
      {control === "openTorrentFiles" && (
        <Checkbox
          label={strings.settings.openTorrentFiles}
          checked={options?.handlers.torrentFiles ?? false}
          disabled={!options || isDev}
          onChange={(torrentFiles) =>
            options && void torrents.save({ handlers: { ...options.handlers, torrentFiles } })
          }
        />
      )}
      {torrents.error && <StatusMessage tone="danger" {...torrents.error} />}
    </div>
  )
}

function WatchedQuickControl({ control }: { control: "newItemsStart" | "watchedScheduleMode" | "notifyNew" }) {
  const watched = useSaveWatchedOptions()
  const { data: sources = [] } = useWatchedSources()
  const options = watched.options
  const schedule: WatchedSchedule = options?.schedule ?? { kind: "off" }
  const scheduleOff = !hasActiveWatchedSchedule(options?.schedule, sources, options?.disabledSites)

  return (
    <div className="flex flex-col gap-1">
      {control === "newItemsStart" && (
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-fg">{strings.watched.newItemsStart}</span>
          <SegmentedControl<NewItemsStart>
            label={strings.watched.newItemsStart}
            options={NEW_ITEMS_START_OPTIONS}
            value={options?.newItemsStart ?? "unticked"}
            disabled={!options}
            onChange={(newItemsStart) => void watched.save({ newItemsStart })}
          />
        </div>
      )}
      {control === "watchedScheduleMode" && (
        <div className="flex flex-col gap-1.5">
          <span className="text-xs font-medium text-fg">{strings.settings.watchedSchedule.label}</span>
          <SegmentedControl<WatchedSchedule["kind"]>
            label={strings.settings.watchedSchedule.label}
            options={SCHEDULE_MODE_OPTIONS}
            value={schedule.kind}
            disabled={!options}
            onChange={(nextMode) => void watched.save({ schedule: switchWatchedScheduleMode(schedule, nextMode) })}
          />
        </div>
      )}
      {control === "notifyNew" && (
        <>
          <Checkbox
            label={strings.settings.watchedSchedule.notifyNew}
            checked={options?.notifyNew ?? true}
            disabled={!options || scheduleOff}
            onChange={(notifyNew) => void watched.save({ notifyNew })}
          />
          {scheduleOff && (
            <p className="pl-6 text-xs text-fg-muted">{strings.settings.watchedSchedule.notifyNewNeedsSchedule}</p>
          )}
        </>
      )}
      {watched.error && <StatusMessage tone="danger" {...watched.error} />}
    </div>
  )
}
