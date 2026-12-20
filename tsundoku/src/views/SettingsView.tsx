import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react"
import {
  Download,
  Globe,
  Info,
  KeyRound,
  Magnet,
  Palette,
  Search,
  SlidersHorizontal,
  X,
  type LucideIcon,
} from "lucide-react"
import { useChapters, type Chapter } from "../chapters"
import { middleClickClearProps } from "../middleClickClear"
import appIconSvg from "../../src-tauri/icons/source.svg?raw"
import { Button } from "../components/Button"
import { Card } from "../components/Card"
import { Checkbox } from "../components/Field"
import { Page } from "../components/Page"
import { Section } from "../components/Section"
import { StatusMessage } from "../components/StatusMessage"
import { INPUT_CLASSES, classes } from "../components/styles"
import {
  isSettingsSection,
  type SettingsSectionId,
  type SettingsTabId,
  type SettingsTarget,
  useAppActions,
} from "../navigation"
import { useAppInfo, useAppUpdate, useBrowserStatus, useSaveWhatsNewOptions, useWhatsNew } from "../queries"
import { scrollWithin } from "../scrollWithin"
import {
  SETTINGS_TABS,
  searchSettings,
  sectionForSettingsPlace,
  sectionsForSettingsTab,
  tabForSettingsPlace,
  type SettingsSearchEntry,
  type TorrentAdvancedGroup,
} from "../settingsCatalog"
import { strings } from "../strings"
import { AddingSection } from "./settings/AddingSection"
import { AppearanceSection } from "./settings/AppearanceSection"
import { ArchivesSection } from "./settings/ArchivesSection"
import { BackgroundSection } from "./settings/BackgroundSection"
import { BrowserSection } from "./settings/BrowserSection"
import { DataMaintenanceSection } from "./settings/DataMaintenanceSection"
import { CookiesSection, DownloadsSection, PacingSection, PostsSection } from "./settings/DownloadsSection"
import { FileTypesSection } from "./settings/FileTypesSection"
import { InterfaceSection } from "./settings/InterfaceSection"
import { LibtorrentRow } from "./settings/LibtorrentRow"
import { NotificationsSection } from "./settings/NotificationsSection"
import { PasswordsSection } from "./settings/PasswordsSection"
import { PerformanceSection } from "./settings/PerformanceSection"
import { ShortcutsSection } from "./settings/ShortcutsSection"
import { SignInsSection } from "./settings/SignInsSection"
import { SupportedSitesSection } from "./settings/SupportedSitesSection"
import { ToolsSection } from "./settings/ToolsSection"
import {
  TorrentsAdvancedSection,
  TorrentsFoldersSection,
  TorrentsSeedingSection,
  TorrentsSpeedSection,
} from "./settings/TorrentsSection"
import { WatchedSection } from "./settings/WatchedSection"

const text = strings.settings

const TAB_ICONS: Record<SettingsTabId, LucideIcon> = {
  general: Palette,
  browserCapture: Globe,
  accounts: KeyRound,
  downloads: Download,
  torrents: Magnet,
  advanced: SlidersHorizontal,
  info: Info,
}

/** Remembered across tab switches within the current session; defaults to General on fresh start. */
let lastSettingsTab: SettingsTabId = "general"

interface PendingJump {
  sectionId: SettingsSectionId
  elementId?: string
}

/**
 * Tabbed Settings view: 7 pinned horizontal category tabs, dynamic sidebar quick-jump chapters matching only the
 * active tab's sections, collapsible Torrents → Advanced sub-groups, and cross-tab Search Settings in the header.
 */
export function SettingsView({ place = null }: { place?: SettingsTarget | null }) {
  const [activeTab, setActiveTab] = useState<SettingsTabId>(() =>
    place ? tabForSettingsPlace(place.place) : lastSettingsTab,
  )
  const [prevPlace, setPrevPlace] = useState(place)
  const [openTorrentGroups, setOpenTorrentGroups] = useState<Set<TorrentAdvancedGroup>>(() => new Set())
  const pendingJumpRef = useRef<PendingJump | null>(null)
  const [jumpSeq, setJumpSeq] = useState(0)
  const { data: browserStatus } = useBrowserStatus()

  if (place !== prevPlace) {
    setPrevPlace(place)
    if (place) setActiveTab(tabForSettingsPlace(place.place))
  }

  useEffect(() => {
    lastSettingsTab = activeTab
  }, [activeTab])

  const activeSections = useMemo(() => sectionsForSettingsTab(activeTab), [activeTab])
  const activeChapters: readonly Chapter[] = useMemo(
    () => activeSections.map(({ id, title }) => ({ id, title })),
    [activeSections],
  )
  const { scrollRef, markShown, goTo } = useChapters({ view: "settings", chapters: activeChapters })

  const handleTabClick = (tab: SettingsTabId) => {
    pendingJumpRef.current = null
    setActiveTab(tab)
    if (scrollRef.current) scrollRef.current.scrollTop = 0
  }

  const toggleTorrentGroup = useCallback((group: TorrentAdvancedGroup) => {
    setOpenTorrentGroups((current) => {
      const next = new Set(current)
      if (next.has(group)) next.delete(group)
      else next.add(group)
      return next
    })
  }, [])

  const jumpToSearchEntry = useCallback((entry: SettingsSearchEntry) => {
    pendingJumpRef.current = { sectionId: entry.sectionId, elementId: entry.elementId }
    setActiveTab(entry.tab)
    if (entry.expandTorrentGroup) {
      const groupToOpen = entry.expandTorrentGroup
      setOpenTorrentGroups((current) => {
        if (current.has(groupToOpen)) return current
        const next = new Set(current)
        next.add(groupToOpen)
        return next
      })
    }
    setJumpSeq((seq) => seq + 1)
  }, [])

  useEffect(() => {
    if (!place) return
    pendingJumpRef.current = {
      sectionId: sectionForSettingsPlace(place.place),
      elementId: isSettingsSection(place.place) ? undefined : place.place,
    }
    const pending = pendingJumpRef.current
    const targetSection = document.getElementById(pending.sectionId)
    if (!targetSection) return
    if (pending.elementId) {
      const target = document.getElementById(pending.elementId)
      if (!target) return
      pendingJumpRef.current = null
      scrollWithin(target, "center")
      const control = target.matches("input, select, button, textarea")
        ? target
        : target.querySelector<HTMLElement>("input, select, button, textarea")
      control?.focus({ preventScroll: true })
      return
    }
    pendingJumpRef.current = null
    goTo(pending.sectionId)
  }, [place, activeTab, goTo])

  useEffect(() => {
    const pending = pendingJumpRef.current
    if (!pending) return
    const targetSection = document.getElementById(pending.sectionId)
    if (!targetSection) return
    if (pending.elementId) {
      const target = document.getElementById(pending.elementId)
      if (!target) return
      pendingJumpRef.current = null
      scrollWithin(target, "center")
      const control = target.matches("input, select, button, textarea")
        ? target
        : target.querySelector<HTMLElement>("input, select, button, textarea")
      control?.focus({ preventScroll: true })
      return
    }
    pendingJumpRef.current = null
    goTo(pending.sectionId)
  }, [jumpSeq, activeTab, openTorrentGroups, goTo])

  const renderSection = (id: SettingsSectionId): ReactNode => {
    switch (id) {
      case "settings-appearance":
        return <AppearanceSection />
      case "settings-background":
        return <BackgroundSection />
      case "settings-notifications":
        return <NotificationsSection />
      case "settings-interface":
        return <InterfaceSection />
      case "settings-browser":
        return <BrowserSection />
      case "settings-adding":
        return <AddingSection />
      case "settings-sign-ins":
        return <SignInsSection />
      case "settings-cookies":
        return <CookiesSection />
      case "settings-passwords":
        return <PasswordsSection />
      case "settings-downloads":
        return <DownloadsSection />
      case "settings-posts":
        return <PostsSection />
      case "settings-archives":
        return <ArchivesSection />
      case "settings-watched":
        return <WatchedSection />
      case "settings-torrents":
        return <TorrentsSeedingSection />
      case "settings-torrents-speed":
        return <TorrentsSpeedSection />
      case "settings-torrents-folders":
        return <TorrentsFoldersSection />
      case "settings-torrents-advanced":
        return <TorrentsAdvancedSection openGroups={openTorrentGroups} onToggleGroup={toggleTorrentGroup} />
      case "settings-pacing":
        return <PacingSection />
      case "settings-file-types":
        return <FileTypesSection />
      case "settings-performance":
        return <PerformanceSection />
      case "settings-tools":
        return <ToolsSection />
      case "settings-data":
        return <DataMaintenanceSection />
      case "settings-about":
        return <AboutSection />
      case "settings-shortcuts":
        return <ShortcutsSection />
      case "settings-sites":
        return <SupportedSitesSection />
    }
  }

  return (
    <Page
      title={strings.nav.settings}
      actions={<SettingsSearchBox onPick={jumpToSearchEntry} />}
      top={
        <SettingsTabBar
          activeTab={activeTab}
          attentionTabs={browserStatus?.extensionOutdated ? { browserCapture: strings.extensionUpdate.tabTooltip } : undefined}
          onSelect={handleTabClick}
        />
      }
      scrollRef={scrollRef}
      onScroll={markShown}
    >
      <div
        role="tabpanel"
        id={`settings-tabpanel-${activeTab}`}
        aria-labelledby={`settings-tab-${activeTab}`}
        className="mx-auto flex w-full max-w-3xl flex-col gap-6 pt-2"
      >
        {activeSections.map(({ id }) => (
          <div key={id} id={id} data-chapter={id} className="scroll-mt-4">
            {renderSection(id)}
          </div>
        ))}
      </div>
    </Page>
  )
}

function SettingsTabBar({
  activeTab,
  attentionTabs = {},
  onSelect,
}: {
  activeTab: SettingsTabId
  attentionTabs?: Partial<Record<SettingsTabId, string>>
  onSelect: (tab: SettingsTabId) => void
}) {
  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = SETTINGS_TABS.findIndex((tab) => tab.id === activeTab)
    if (index < 0) return
    let nextIndex: number | null = null
    if (event.key === "ArrowRight") nextIndex = (index + 1) % SETTINGS_TABS.length
    else if (event.key === "ArrowLeft") nextIndex = (index - 1 + SETTINGS_TABS.length) % SETTINGS_TABS.length
    else if (event.key === "Home") nextIndex = 0
    else if (event.key === "End") nextIndex = SETTINGS_TABS.length - 1
    if (nextIndex === null) return
    event.preventDefault()
    const nextTab = SETTINGS_TABS[nextIndex]
    onSelect(nextTab.id)
    document.getElementById(`settings-tab-${nextTab.id}`)?.focus()
  }

  return (
    <div
      role="tablist"
      aria-label={text.tabsLabel}
      onKeyDown={handleKeyDown}
      className="flex flex-wrap items-center justify-center gap-1 border-b border-line pb-1"
    >
      {SETTINGS_TABS.map((tab) => {
        const Icon = TAB_ICONS[tab.id]
        const selected = tab.id === activeTab
        const attention = attentionTabs[tab.id]
        return (
          <button
            key={tab.id}
            id={`settings-tab-${tab.id}`}
            type="button"
            role="tab"
            aria-selected={selected}
            aria-controls={`settings-tabpanel-${tab.id}`}
            tabIndex={selected ? 0 : -1}
            data-tooltip={attention}
            onClick={() => onSelect(tab.id)}
            className={classes(
              "relative flex h-9 shrink-0 items-center gap-2 rounded-md px-3 text-sm transition-colors focus-visible:outline-2 focus-visible:outline-accent",
              selected ? "font-medium text-fg" : "text-fg-secondary hover:bg-input hover:text-fg",
            )}
          >
            <Icon size={15} aria-hidden />
            <span>{tab.label}</span>
            {attention && <span aria-hidden className="size-2 shrink-0 rounded-full bg-warning" />}
            {attention && <span className="sr-only"> — {attention}</span>}
            {selected && <span aria-hidden className="absolute right-2.5 bottom-0 left-2.5 h-0.5 rounded-full bg-accent" />}
          </button>
        )
      })}
    </div>
  )
}

function SettingsSearchBox({ onPick }: { onPick: (entry: SettingsSearchEntry) => void }) {
  const [query, setQuery] = useState("")
  const [open, setOpen] = useState(false)
  const [highlighted, setHighlighted] = useState(0)
  const containerRef = useRef<HTMLDivElement>(null)
  const results = useMemo(() => searchSettings(query), [query])
  const showResults = open && query.trim().length > 0

  useEffect(() => {
    if (!showResults) return
    const onPointerDown = (event: MouseEvent) => {
      if (!containerRef.current?.contains(event.target as Node)) setOpen(false)
    }
    document.addEventListener("mousedown", onPointerDown)
    return () => document.removeEventListener("mousedown", onPointerDown)
  }, [showResults])

  const pick = (entry: SettingsSearchEntry) => {
    onPick(entry)
    setQuery("")
    setOpen(false)
    setHighlighted(0)
  }

  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Escape") {
      if (open || query) {
        event.stopPropagation()
        setQuery("")
        setOpen(false)
      }
      return
    }
    if (!showResults || results.length === 0) return
    if (event.key === "ArrowDown") {
      event.preventDefault()
      setHighlighted((current) => Math.min(current + 1, results.length - 1))
    } else if (event.key === "ArrowUp") {
      event.preventDefault()
      setHighlighted((current) => Math.max(current - 1, 0))
    } else if (event.key === "Enter") {
      event.preventDefault()
      const chosen = results[highlighted] ?? results[0]
      if (chosen) pick(chosen)
    }
  }

  return (
    <div ref={containerRef} className="relative w-64 max-w-full">
      <Search
        size={14}
        className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-fg-muted"
        aria-hidden
      />
      <input
        type="text"
        role="combobox"
        aria-expanded={showResults}
        aria-controls="settings-search-results"
        aria-label={text.searchLabel}
        placeholder={text.searchPlaceholder}
        value={query}
        onFocus={() => setOpen(true)}
        onChange={(event) => {
          setQuery(event.target.value)
          setHighlighted(0)
          setOpen(true)
        }}
        onKeyDown={handleKeyDown}
        {...middleClickClearProps(
          () => {
            setQuery("")
            setOpen(false)
            setHighlighted(0)
          },
          { active: query.length > 0 },
        )}
        className={classes(INPUT_CLASSES, "w-full pr-7 pl-8")}
      />
      {query && (
        <button
          type="button"
          aria-label={text.searchClear}
          onClick={() => {
            setQuery("")
            setOpen(false)
            setHighlighted(0)
          }}
          className="absolute top-1/2 right-1.5 flex size-5 -translate-y-1/2 items-center justify-center rounded-sm text-fg-muted transition-colors hover:bg-input hover:text-fg focus-visible:outline-2 focus-visible:outline-accent"
        >
          <X size={12} aria-hidden />
        </button>
      )}
      {showResults && (
        <div
          id="settings-search-results"
          role="listbox"
          aria-label={text.searchResultsLabel}
          className="absolute top-full right-0 z-30 mt-1.5 flex max-h-80 w-80 flex-col overflow-auto rounded-lg border border-line-strong bg-bg p-1 shadow-lg"
        >
          {results.length === 0 ? (
            <p className="px-3 py-2 text-xs text-fg-muted">{text.searchNoResults}</p>
          ) : (
            results.map((entry, index) => (
              <button
                key={entry.id}
                type="button"
                role="option"
                aria-selected={index === highlighted}
                onMouseEnter={() => setHighlighted(index)}
                onClick={() => pick(entry)}
                className={classes(
                  "flex flex-col rounded-md px-3 py-2 text-left transition-colors",
                  index === highlighted ? "bg-input text-fg" : "text-fg hover:bg-input",
                )}
              >
                <span className="truncate text-sm font-medium">{entry.title}</span>
                <span className="truncate text-xs text-fg-muted">
                  {entry.tabTitle} {"›"} {entry.sectionTitle}
                </span>
              </button>
            ))
          )}
        </div>
      )}
    </div>
  )
}

/**
 * Settings → Info → About: running version, What's New, Check for Updates, and linked libtorrent version.
 */
function AboutSection() {
  const { showWhatsNew, showUpdateOffer } = useAppActions()
  const { data: appInfo } = useAppInfo()
  const { data: whatsNew } = useWhatsNew()
  const saveWhatsNew = useSaveWhatsNewOptions()
  const update = useAppUpdate()
  const checked = update.isFetchedAfterMount
  const hasUnseen = (whatsNew?.sections.length ?? 0) > 0

  return (
    <Section title={text.about}>
      <Card className="flex flex-col gap-3 px-4 py-3">
        <div className="flex items-center gap-3">
          <span
            aria-hidden
            className="flex size-10 shrink-0 overflow-hidden rounded-lg [&_svg]:size-full"
            dangerouslySetInnerHTML={{ __html: appIconSvg }}
          />
          <div className="min-w-0 flex-1">
            <p className="font-medium">{strings.appName}</p>
            {appInfo && (
              <p className="text-fg-secondary tabular-nums">
                {appInfo.portable ? strings.versionPortable(appInfo.version) : strings.version(appInfo.version)}
              </p>
            )}
          </div>
          <Button
            size="sm"
            onClick={showWhatsNew}
            data-tooltip={hasUnseen ? strings.whatsNew.unseenTooltip : undefined}
            className="relative"
          >
            {strings.whatsNew.open}
            {hasUnseen && (
              <span
                aria-hidden
                className="pointer-events-none absolute -top-1 -right-1 size-2 rounded-full bg-accent"
              />
            )}
          </Button>
          {update.data && (
            <Button size="sm" variant="primary" onClick={showUpdateOffer}>
              {strings.appUpdate.viewUpdate}
            </Button>
          )}
          {appInfo && !appInfo.portable && (
            <Button size="sm" loading={update.isFetching} onClick={() => void update.refetch()}>
              {strings.appUpdate.check}
            </Button>
          )}
        </div>
        <div id="settings-whats-new-auto-open" className="flex scroll-mt-4 flex-col gap-1 border-t border-line pt-3">
          <Checkbox
            label={strings.whatsNew.autoOpen}
            checked={whatsNew?.autoOpen ?? true}
            onChange={(autoOpen) => void saveWhatsNew.save({ autoOpen })}
          />
          <p className="pl-6 text-xs text-fg-muted">{strings.whatsNew.autoOpenHint}</p>
          {saveWhatsNew.error && <StatusMessage tone="danger" {...saveWhatsNew.error} />}
        </div>
        {appInfo?.portable && <StatusMessage tone="neutral" message={strings.appUpdate.portable} />}
        {checked && !update.isFetching && update.isError && (
          <StatusMessage tone="danger" message={strings.appUpdate.checkFailed} detail={String(update.error)} />
        )}
        {checked && !update.isFetching && update.isSuccess && update.data === null && (
          <StatusMessage tone="success" message={strings.appUpdate.upToDate} />
        )}
        {checked && !update.isFetching && update.data && (
          <StatusMessage tone="neutral" message={strings.appUpdate.available(update.data.version)} />
        )}
        <LibtorrentRow />
      </Card>
    </Section>
  )
}
