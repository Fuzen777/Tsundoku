import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import { QueryClient, QueryClientProvider } from "@tanstack/react-query"
import { ToastOverlay } from "@fuzen/ui/tauri/react"
import { App } from "./App"
import { ErrorBoundary } from "./components/ErrorBoundary"
import { NotificationProvider } from "./components/NotificationProvider"
import {
  getAddingOptions,
  getAppInfo,
  getAppearanceOptions,
  getDebugLogStatus,
  getFirstRunOptions,
  getFoldedHeaders,
  getNavigationOptions,
  getPendingLinks,
  getQueueItems,
  getToolsNeedSetup,
  getTorrents,
  getWatchedOptions,
  getWatchedSources,
  onAddingOptionsChanged,
  onAppearanceChanged,
  onBrowserSeen,
  onBrowserSeenCleared,
  onBrowserStatusChanged,
  onClickNLoadChanged,
  onExactBandwidthChanged,
  onFanboxSignInChanged,
  onPausedChanged,
  onPixivAccountChanged,
  onPixivWarningChanged,
  onSiteSignInSessionChanged,
  onSiteSignInsChanged,
  onToolsChanged,
  queryKeys,
  writeUiDebugLog,
} from "./api"
import type { SeenDownload } from "./bindings/SeenDownload"
import { withSeen } from "./browserSeen"
import { formatUiError } from "./debugLog"
import { presentWatched } from "./heldChecks"
import { prefersReducedMotion } from "./motion"
import { trackQueue } from "./queueEvents"
import { limitPageMenu } from "./shortcuts"
import { startView } from "./startPage"
import { applyAccent, applyAppearance, applyTheme, currentTheme, showBackdrop } from "./theme"
import { hydrateFoldedGroups } from "./foldedGroups"
import { trackToolProgress } from "./toolProgress"
import { trackTooltips } from "./tooltips"
import "./index.css"

const windowKind = new URLSearchParams(window.location.search).get("window")

if (windowKind === "fuzen-toasts") {
  document.documentElement.dataset.window = "fuzen-toasts"
  const appearance = await getAppearanceOptions()
  applyTheme(appearance.theme)
  applyAccent(appearance.accent, appearance.customAccent)
  void onAppearanceChanged((next) => {
    applyTheme(next.theme)
    applyAccent(next.accent, next.customAccent)
  })
  limitPageMenu()
  trackTooltips()
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <ToastOverlay reducedMotion={prefersReducedMotion()} manageTooltips={false} />
    </StrictMode>,
  )
} else {
  const queryClient = new QueryClient()

  // Read before the first render: the page's background and colors depend on the transparency and theme picked in
  // Settings → Appearance, the first screen on whether the tools still need setting up, grouped views' folded
  // headers so collapsed groups paint folded right away, and the view to open on (Start Page) so it paints first.
  const [appInfo, appearance, addingOptions, needsSetup, foldedHeaders, navigation] = await Promise.all([
    getAppInfo(),
    getAppearanceOptions(),
    getAddingOptions(),
    getToolsNeedSetup(),
    getFoldedHeaders(),
    getNavigationOptions(),
  ])
  queryClient.setQueryData(queryKeys.navigationOptions, navigation)
  queryClient.setQueryData(queryKeys.addingOptions, addingOptions)
  // Smart needs what waits in each view, which the views would read anyway.
  const work =
    navigation.startPage === "smart"
      ? await Promise.all([getQueueItems(), getTorrents(), getPendingLinks(), getWatchedSources(), getWatchedOptions()])
      : null
  if (work) {
    const [queue, torrents, pending, watched, watchedOptions] = work
    queryClient.setQueryData(queryKeys.queue, queue)
    queryClient.setQueryData(queryKeys.torrents, torrents)
    queryClient.setQueryData(queryKeys.pending, pending)
    queryClient.setQueryData(queryKeys.watched, presentWatched(watched))
    queryClient.setQueryData(queryKeys.watchedOptions, watchedOptions)
  }
  const initialView = startView(navigation, () => {
    const [queue, torrents, pending, watched, watchedOptions] = work ?? [[], [], [], [], null]
    return { queue, torrents, pending, watched, disabledSites: watchedOptions?.disabledSites ?? [] }
  })
  void getDebugLogStatus()
  window.addEventListener("error", (event) => {
    writeUiDebugLog(formatUiError("Uncaught UI error", event.error ?? event.message), false)
  })
  window.addEventListener("unhandledrejection", (event) => {
    writeUiDebugLog(formatUiError("Unhandled promise rejection", event.reason), false)
  })
  hydrateFoldedGroups(foldedHeaders)
  queryClient.setQueryData(queryKeys.appInfo, appInfo)
  queryClient.setQueryData(queryKeys.appearanceOptions, appearance)
  queryClient.setQueryData(queryKeys.toolsNeedSetup, needsSetup)
  applyAppearance(appearance)
  await showBackdrop(appearance.backdrops, currentTheme())
  // The setup opens on its choices when they're still to be made.
  if (needsSetup) queryClient.setQueryData(queryKeys.firstRunOptions, await getFirstRunOptions())

  limitPageMenu()
  trackToolProgress()
  trackQueue(queryClient)
  trackTooltips()
  void onExactBandwidthChanged(() => void queryClient.invalidateQueries({ queryKey: queryKeys.exactBandwidth }))
  void onToolsChanged(() => void queryClient.invalidateQueries({ queryKey: queryKeys.toolsOverview }))
  // The tray's Watch Clipboard changes the options outside the UI.
  void onAddingOptionsChanged((options) => queryClient.setQueryData(queryKeys.addingOptions, options))
  void onClickNLoadChanged((status) => queryClient.setQueryData(queryKeys.clickNLoad, status))
  void onBrowserSeen((download) =>
    queryClient.setQueryData<SeenDownload[]>(queryKeys.browserSeen, (seen) => withSeen(seen, download)),
  )
  void onBrowserSeenCleared(() => queryClient.setQueryData<SeenDownload[]>(queryKeys.browserSeen, []))
  void onBrowserStatusChanged(() => void queryClient.invalidateQueries({ queryKey: queryKeys.browserStatus }))
  // The tray's Pause Everything, and Watch Clipboard switched, change what's paused outside the title bar.
  void onPausedChanged((paused) => queryClient.setQueryData(queryKeys.paused, paused))
  void onPixivAccountChanged((account) => queryClient.setQueryData(queryKeys.pixivAccount, account))
  void onPixivWarningChanged((status) => queryClient.setQueryData(queryKeys.pixivWarning, status))
  void onFanboxSignInChanged((signIn) => queryClient.setQueryData(queryKeys.fanboxSignIn, signIn))
  void onSiteSignInsChanged((items) => {
    queryClient.setQueryData(queryKeys.siteSignIns, items)
    void queryClient.invalidateQueries({ queryKey: queryKeys.browserCookieSources })
    void queryClient.invalidateQueries({ queryKey: queryKeys.supportedSites })
  })
  void onSiteSignInSessionChanged((session) => queryClient.setQueryData(queryKeys.activeSiteSignIn, session))

  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <ErrorBoundary>
        <QueryClientProvider client={queryClient}>
          <NotificationProvider>
            <App initialView={initialView} />
          </NotificationProvider>
        </QueryClientProvider>
      </ErrorBoundary>
    </StrictMode>,
  )
}
