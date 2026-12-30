//! Tsundoku in the background: the tray icon and its menu, starting with Windows, the clipboard shortcut, pages sent
//! from a browser (`tsundoku://add?url=…`), and the notifications for links added, downloads that failed and a queue
//! that finished, while the window isn't in front.
//! Settings → Running in the Background and Adding Links turn them on; each is off until then, except notifications
//! and the browser's links.

use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, Url, Wry};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_fuzen_notifications::{
    AppIdentity, CoalesceScope, Corner, FuzenNotificationsExt,
    NotificationInput as PluginNotificationInput, NotificationTarget as PluginNotificationTarget,
    NotificationTone as PluginNotificationTone, OverlayConfig,
};
use tauri_plugin_fuzen_updater::FuzenUpdaterExt;
use tauri_plugin_global_shortcut::{
    Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent, ShortcutState,
};
use tauri_plugin_notification::NotificationExt;
use tsundoku_core::data_folder;
use tsundoku_core::data_folder::IS_DEV_BUILD;
use tsundoku_core::debug_log::{self, Area};
use tsundoku_core::downloads::{
    DownloadError, DownloadQueue, NoticeKind, QueueItem, RunEvent, WholeQueueAction, notices,
};
use tsundoku_core::found_links::{self, FoundLinks};
use tsundoku_core::listing::ListingKind;
use tsundoku_core::pause::Paused;
use tsundoku_core::pending::{self, PendingLink, PendingLinks};
use tsundoku_core::presets::PresetManager;
use tsundoku_core::settings::{
    AddingSettings, BackgroundSettings, ClipboardShortcut, DesktopNotificationMode,
    NotificationCorner, SettingsStore,
};
use tsundoku_core::toast_stack::{
    NotificationInput, NotificationKind, NotificationTarget, NotificationTone, coalesce_key,
    coalesced_copy_template, uses_title_scope,
};
use tsundoku_core::torrents::handlers::{self, Opened};
use tsundoku_core::torrents::{AddedTorrents, Torrents};

use crate::focus_main_window;
use crate::queue_status::QueueStatus;
use crate::torrents::OpenedAtStart;

/// Sent with what adding a magnet link or a .torrent file Windows opened with Tsundoku did, for the UI to show
/// Torrents and say so.
const TORRENTS_OPENED_EVENT: &str = "torrents-opened";

const OVERLAY_URL: &str = "index.html?window=fuzen-toasts";
pub const APP_NAME: &str = if IS_DEV_BUILD {
    "Tsundoku Dev"
} else {
    "Tsundoku"
};
const APP_ICON_SVG: &str = if IS_DEV_BUILD {
    include_str!("../icons/dev/icon-dev.svg")
} else {
    include_str!("../icons/source.svg")
};

/// Shared app identity shown inside the `@fuzen/ui` desktop notification overlay.
pub fn app_identity() -> AppIdentity {
    AppIdentity {
        id: if IS_DEV_BUILD {
            "tsundoku-dev"
        } else {
            "tsundoku"
        }
        .to_owned(),
        name: APP_NAME.to_owned(),
        short_name: None,
        icon_svg: Some(APP_ICON_SVG.to_owned()),
    }
}

fn to_plugin_corner(corner: NotificationCorner) -> Corner {
    match corner {
        NotificationCorner::Br => Corner::Br,
        NotificationCorner::Tr => Corner::Tr,
        NotificationCorner::Bl => Corner::Bl,
        NotificationCorner::Tl => Corner::Tl,
    }
}

pub fn overlay_config(options: &AddingSettings) -> OverlayConfig {
    OverlayConfig {
        corner: to_plugin_corner(options.notification_corner),
        show_countdown: options.notification_show_countdown,
        sound: options.notification_sound,
        overlay_url: OVERLAY_URL.to_owned(),
        app: Some(app_identity()),
    }
}

/// Keeps the shared desktop notification overlay plugin in sync with Settings → Notifications.
pub fn sync_notification_config(app: &AppHandle, options: &AddingSettings) {
    app.fuzen_set_notification_config(overlay_config(options));
    if options.desktop_notification_mode != DesktopNotificationMode::Custom {
        app.fuzen_clear_notifications();
    }
}

fn to_plugin_input(input: NotificationInput) -> PluginNotificationInput {
    let tone = match input.tone {
        NotificationTone::Info => PluginNotificationTone::Info,
        NotificationTone::Success => PluginNotificationTone::Success,
        NotificationTone::Warning => PluginNotificationTone::Warning,
        NotificationTone::Error => PluginNotificationTone::Error,
    };
    let (coalesced_title, coalesced_message) = coalesced_copy_template(input.kind);
    let coalesce_scope = if uses_title_scope(input.kind) {
        CoalesceScope::KindAndTitle
    } else {
        CoalesceScope::Kind
    };
    PluginNotificationInput {
        tone,
        title: input.title,
        message: Some(input.body),
        detail: None,
        card_style: Default::default(),
        badge: None,
        chips: Vec::new(),
        sound: None,
        coalesce_key: Some(coalesce_key(input.kind).to_owned()),
        coalesce_scope,
        coalesced_title: coalesced_title.map(str::to_owned),
        coalesced_message: coalesced_message.map(str::to_owned),
        count: input.count.max(1),
        ttl_ms: None,
        sticky: false,
        app: Some(app_identity()),
        target: Some(PluginNotificationTarget {
            id: input.target.id().to_owned(),
            label: input.target.label().to_owned(),
        }),
    }
}

/// Sends a sample desktop notification using the active delivery mode (Settings → Notifications).
#[tauri::command]
pub fn send_test_notification(app: AppHandle, pending: State<'_, Arc<PendingLinks>>) {
    let options = pending.options();
    let mode = if options.desktop_notification_mode == DesktopNotificationMode::Off {
        DesktopNotificationMode::Custom
    } else {
        options.desktop_notification_mode
    };
    let input = NotificationInput::info(
        NotificationKind::AddedToPending,
        NotificationTarget::Pending,
        "Test Notification",
        "Notifications are working.",
    )
    .with_tone(NotificationTone::Success);
    match mode {
        DesktopNotificationMode::Off => {}
        DesktopNotificationMode::Custom => {
            let _ = app.fuzen_notify(to_plugin_input(input));
        }
        DesktopNotificationMode::Native => {
            let _ = app
                .notification()
                .builder()
                .title(&input.title)
                .body(&input.body)
                .show();
        }
    }
}

/// The argument Windows starts Tsundoku with at sign-in (Start with Windows), so it starts in the tray.
pub const IN_TRAY_ARG: &str = "--in-tray";

/// The name Windows lists under its startup apps. Tsundoku Dev, which never starts with Windows, and portable copies keep their own, so turning
/// Start with Windows on or off in one leaves the installed app's alone.
pub fn startup_name() -> &'static str {
    if IS_DEV_BUILD {
        "Tsundoku (Dev)"
    } else if data_folder::portable_folder().is_some() {
        "Tsundoku (Portable)"
    } else {
        "Tsundoku"
    }
}

const TRAY_ID: &str = "main";
const OPEN_ID: &str = "open";
const WATCH_ID: &str = "watch-clipboard";
const START_ALL_ID: &str = "start-all";
const PAUSE_ALL_ID: &str = "pause-all";
const PAUSE_TRANSFERS_ID: &str = "pause-transfers";
const PAUSE_EVERYTHING_ID: &str = "pause-everything";
const QUIT_ID: &str = "quit";

/// What the tray, the question before quitting and the notifications say. The UI's own texts are in strings.ts;
/// these show outside it, so they live here, in the same voice.
mod text {
    use tsundoku_core::listing::ListingKind;

    pub const TOOLTIP: &str = super::APP_NAME;
    pub const OPEN: &str = if super::IS_DEV_BUILD {
        "Open Tsundoku Dev"
    } else {
        "Open Tsundoku"
    };
    pub const WATCH_CLIPBOARD: &str = "Watch Clipboard";
    pub const QUIT: &str = if super::IS_DEV_BUILD {
        "Quit Tsundoku Dev"
    } else {
        "Quit Tsundoku"
    };

    pub fn start_all(count: usize) -> String {
        match count {
            0 => "Start All Pending".to_owned(),
            count => format!("Start All Pending ({count})"),
        }
    }

    pub const PAUSE_ALL: &str = "Pause All Downloads";
    pub const RESUME_ALL: &str = "Resume All Downloads";

    /// As the title bar's Pause button and its right-click menu say them.
    pub const PAUSE_TRANSFERS: &str = "Pause Transfers";
    pub const RESUME_TRANSFERS: &str = "Resume Transfers";
    pub const PAUSE_EVERYTHING: &str = "Pause Everything";
    pub const RESUME_EVERYTHING: &str = "Resume Everything";

    pub const QUIT_TITLE: &str = "Downloads Are Running";
    pub const QUIT_CONFIRM: &str = "Quit";
    pub const QUIT_CANCEL: &str = "Cancel";

    pub fn quit_message(count: usize) -> String {
        if count == 1 {
            "A download is still running. Quit Tsundoku anyway? Next time, it can continue where it left off.".to_owned()
        } else {
            format!(
                "{count} downloads are still running. Quit Tsundoku anyway? Next time, they can continue where they \
                 left off."
            )
        }
    }

    pub const DOWNLOADING: &str = "Downloading";
    pub const PIXIV_WARNED: &str = "Pixiv Warned Your Account";
    pub const PIXIV_WARNED_BODY: &str = "Pixiv sent your account a warning about downloading too much. Tsundoku paused its Pixiv \
        downloads until you go on.";
    pub const CHECK_NEXT_FILE_TITLE: &str = "A Download Needs You";

    pub fn check_next_file_body(site: &str, remaining: usize) -> String {
        if remaining == 1 {
            format!("File saved. {site} has 1 more file waiting for its check in Downloads.")
        } else {
            format!(
                "File saved. {site} has {remaining} more files waiting for their checks in Downloads."
            )
        }
    }
    pub const WATCHED: &str = "Feeds";

    pub fn watched_new_items(items: usize, sources: usize) -> String {
        if sources == 1 {
            if items == 1 {
                "1 new item from 1 source.".to_owned()
            } else {
                format!("{items} new items from 1 source.")
            }
        } else {
            format!("{items} new items across {sources} sources.")
        }
    }

    pub const ADDED_TO_PENDING: &str = "Added to Pending";
    pub const ADDED_TO_TORRENTS: &str = "Added to Torrents";

    pub fn already_in_torrents(from_browser: bool) -> &'static str {
        if from_browser {
            "The torrent your browser sent is in Torrents already."
        } else {
            "The torrent on the clipboard is in Torrents already."
        }
    }

    pub fn magnets_added(count: u32) -> String {
        if count == 1 {
            "A magnet link from the clipboard.".to_owned()
        } else {
            format!("{count} magnet links from the clipboard.")
        }
    }

    /// Torrents added from web links to .torrent files, with magnet links or not.
    pub fn torrents_added(count: u32, from_browser: bool) -> String {
        let from = if from_browser {
            "your browser"
        } else {
            "the clipboard"
        };
        if count == 1 {
            format!("A torrent from {from}.")
        } else {
            format!("{count} torrents from {from}.")
        }
    }

    /// A copied link that lists several items, which waits in Pending's Needs Attention to be picked from.
    pub fn to_pick_from(listing: Option<ListingKind>, link: &str) -> String {
        let what = match listing {
            Some(ListingKind::Channel) => "A channel",
            Some(ListingKind::Playlist) => "A playlist",
            Some(ListingKind::Account) => "An account",
            None => "A page of several items",
        };
        format!("{what} to pick from: {link}")
    }
    pub const NOTHING_TO_ADD: &str = "Nothing to Add";
    pub const NO_LINKS: &str = "There's no link on the clipboard.";
    pub const STARTED: &str = "Started";

    pub const NO_LINKS_SENT: &str = "Your browser sent no link.";

    pub fn links_added(count: u32, from_browser: bool, right_away: bool) -> String {
        let links = if count == 1 {
            "A link".to_owned()
        } else {
            format!("{count} links")
        };
        let from = if from_browser {
            "your browser"
        } else {
            "the clipboard"
        };
        let then = match (right_away, count == 1) {
            (true, true) => " It starts once read.",
            (true, false) => " They start once read.",
            (false, _) => "",
        };
        format!("{links} from {from}.{then}")
    }

    pub fn already_pending(from_browser: bool) -> &'static str {
        if from_browser {
            "The page your browser sent is pending already."
        } else {
            "The links on the clipboard are pending already."
        }
    }

    /// A Click'n'Load button's links, by the site that sent them: "FileCrypt Sent 12 Links".
    pub fn page_sent(site: &str, count: u32) -> String {
        if count == 1 {
            format!("{site} Sent a Link")
        } else {
            format!("{site} Sent {count} Links")
        }
    }

    pub fn page_links_read(count: u32) -> &'static str {
        if count == 1 {
            "It's being read in Pending."
        } else {
            "They're being read in Pending."
        }
    }

    pub fn page_links_pending(site: &str) -> String {
        format!("The links {site} sent are pending already.")
    }

    pub fn links_started(count: usize) -> String {
        if count == 1 {
            "A pending link was added to Downloads.".to_owned()
        } else {
            format!("{count} pending links were added to Downloads.")
        }
    }
}

/// The tray menu's items that change while it shows: Pause Everything, which is Resume Everything while anything is
/// paused, Watch Clipboard's tick, Start All Pending's count, and Pause All Downloads, which is Resume All Downloads while
/// everything is stopped. `None` while there's no tray icon.
#[derive(Default)]
pub struct TrayMenu {
    items: Mutex<Option<TrayItems>>,
}

struct TrayItems {
    pause_transfers: MenuItem<Wry>,
    pause_everything: MenuItem<Wry>,
    watch: CheckMenuItem<Wry>,
    start_all: MenuItem<Wry>,
    pause_all: MenuItem<Wry>,
}

impl TrayMenu {
    /// Changes the items on the main thread, right away when called there, else queued without waiting. A menu item's
    /// setter called from another thread waits for the main thread, so holding this lock while waiting froze the app
    /// whenever the main thread came here meanwhile (a setting saved while downloads ran): the lock is only ever taken
    /// on the main thread now.
    fn with_items(app: &AppHandle, change: impl FnOnce(&TrayItems) + Send + 'static) {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(tray_menu) = handle.try_state::<TrayMenu>()
                && let Some(items) = tray_menu
                    .items
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
            {
                change(items);
            }
        });
    }

    fn set_items(&self, items: Option<TrayItems>) {
        *self.items.lock().unwrap_or_else(PoisonError::into_inner) = items;
    }
}

/// Whether the window stays hidden at launch: the tray is on and Windows started Tsundoku, at sign-in or for a page
/// a browser sent.
pub struct StartedInTray(pub bool);

/// Sets up what runs in the background once the data is open: the tray icon if it's on, the clipboard shortcut if
/// one is picked, and opening the window when a notification is clicked.
pub fn start(app: &AppHandle, settings: &SettingsStore) {
    let saved = settings.get();
    let in_tray = saved.background.keep_in_tray;
    let sent = app.deep_link().get_current().ok().flatten();
    let args: Vec<String> = std::env::args().collect();
    let opened_arg = handlers::opened_in(&args);
    let started_in_tray = in_tray
        && (sent.is_some() || opened_arg.is_some() || args.iter().any(|arg| arg == IN_TRAY_ARG));
    app.manage(StartedInTray(started_in_tray));
    if started_in_tray {
        // The updater takes the window as focused until it loses the focus, which one never opened doesn't, so a copy
        // started with Windows never counted as idle.
        app.fuzen_updater_on_focus(false);
    }
    app.manage(TrayMenu::default());
    app.manage(GatheredEvents::default());
    if in_tray {
        // Without a tray icon the window still opens and closes as before, so a failure here isn't worth stopping
        // the app for.
        let _ = show_tray(app, true);
    }
    if let Some(shortcut) = saved.adding.clipboard_shortcut {
        // Another app may have taken the keys since they were picked; Settings says so when they're picked again.
        let _ = app.global_shortcut().register(shortcut_keys(shortcut));
    }
    let handle = app.clone();
    let _ = app
        .notification()
        .on_action(move |_| focus_main_window(&handle));

    // Pages a browser sends: the one Tsundoku was started for, then those handed to it while it runs (the single
    // instance plugin passes a second launch's link on). Registering again each start keeps the browser bookmark
    // working if Tsundoku moved; the installer registers it too.
    let _ = app.deep_link().register_all();
    if let Some(urls) = sent {
        add_sent_from_browser(app, &urls);
    }

    // Started by Windows for a magnet link clicked or a .torrent file opened: added before the UI asks for it,
    // staying in the tray when Keep in Tray is on and announcing genuine duplicates.
    let opened = opened_arg.and_then(|opened| {
        debug_log::write(
            Area::Adding,
            format_args!("Started for {}", described(&opened)),
        );
        let added = app.state::<Arc<Torrents>>().add_opened(&opened)?;
        if added.added == 0 && added.already_here > 0 {
            opened_torrent_already_here(app, &opened);
        }
        Some(added)
    });
    app.manage(OpenedAtStart(std::sync::Mutex::new(opened)));
    let handle = app.clone();
    app.deep_link()
        .on_open_url(move |event| add_sent_from_browser(&handle, &event.urls()));
}

/// A magnet link clicked or a .torrent file opened while Tsundoku runs, which Windows opened with it: Tsundoku stays
/// in the background, switches silently to Torrents, and announces via notification when not in front. Silently
/// deduplicates `.torrent` files that were just adopted from the browser.
pub fn open_with_tsundoku(app: &AppHandle, opened: Opened) {
    let app = app.clone();
    // Off the main thread: a file is read, and saving may wait for the torrents' lock.
    thread::spawn(move || {
        debug_log::write(Area::Adding, format_args!("Handed {}", described(&opened)));
        if let Some(added) = app.state::<Arc<Torrents>>().add_opened(&opened) {
            if added.added == 0 && added.already_here > 0 {
                opened_torrent_already_here(&app, &opened);
            }
            let _ = app.emit(TORRENTS_OPENED_EVENT, added);
        }
    });
}

fn opened_torrent_already_here(app: &AppHandle, opened: &Opened) {
    let label = match opened {
        Opened::Magnet(link) => tsundoku_core::browser::magnet_display_name(link),
        Opened::File(path) => path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        ),
    };
    browser_torrent_already_here(app, &label);
}

/// What Windows handed Tsundoku, for the debug log.
fn described(opened: &Opened) -> String {
    match opened {
        Opened::Magnet(link) => format!("a magnet link: {link}"),
        Opened::File(path) => format!("a file: {}", path.display()),
    }
}

/// Whether a launch's arguments are a page a browser sent, which adds it without bringing the window forward.
pub fn is_sent_link(args: &[String]) -> bool {
    args.iter().any(|arg| {
        arg.get(..pending::SEND_SCHEME.len() + 1)
            .is_some_and(|start| start.eq_ignore_ascii_case(&format!("{}:", pending::SEND_SCHEME)))
    })
}

/// Adds a link or page sent from the browser extension menu/popup, routing magnets and `.torrent` links to Torrents
/// and all other web links to Pending.
pub(crate) fn send_from_extension(
    app: &AppHandle,
    url: &str,
    cookie_source: Option<&tsundoku_core::browsers::CookieSource>,
) -> tsundoku_core::browser::SentLinkOutcome {
    use tsundoku_core::browser::SentLinkOutcome;

    let found = found_links::found_in_copy(url);
    if !found.magnets.is_empty() {
        let Some(torrents) = app.try_state::<Arc<Torrents>>() else {
            return SentLinkOutcome::Nothing;
        };
        return match torrents.add_browser_magnets(&found.magnets) {
            Ok(added) if added.added > 0 => SentLinkOutcome::Torrents,
            Ok(added) if added.already_here > 0 => SentLinkOutcome::AlreadyHere,
            _ => SentLinkOutcome::Nothing,
        };
    }
    let mut web_links = found.links;
    if !found.torrent_files.is_empty()
        && let Some(torrents) = app.try_state::<Arc<Torrents>>()
        && let Ok(fetched) = torrents.add_browser_web_links(&found.torrent_files)
    {
        if fetched.torrents.added > 0 {
            return SentLinkOutcome::Torrents;
        }
        if fetched.torrents.already_here > 0 {
            return SentLinkOutcome::AlreadyHere;
        }
        web_links.extend(fetched.links);
    }
    if web_links.is_empty() {
        return SentLinkOutcome::Nothing;
    }
    let Some(pending) = app.try_state::<Arc<PendingLinks>>() else {
        return SentLinkOutcome::Nothing;
    };
    let source = cookie_source
        .cloned()
        .and_then(tsundoku_core::browsers::CookieSource::normalized);
    match pending.add_sent_with_source(&web_links, source) {
        Ok(added) if added.added > 0 => SentLinkOutcome::Pending,
        Ok(added) if added.already_pending > 0 => SentLinkOutcome::AlreadyHere,
        _ => SentLinkOutcome::Nothing,
    }
}

/// Adds a video stream detected by the browser extension directly to Pending with captured headers and page metadata.
pub(crate) fn send_stream_from_extension(
    app: &AppHandle,
    stream: tsundoku_core::browser::BrowserStream,
    browser: Option<String>,
) -> tsundoku_core::browser::SentLinkOutcome {
    use tsundoku_core::browser::SentLinkOutcome;

    let Some(pending) = app.try_state::<Arc<PendingLinks>>() else {
        return SentLinkOutcome::Nothing;
    };
    pending
        .add_browser_stream(stream, browser)
        .unwrap_or(SentLinkOutcome::Nothing)
}

/// Adds a batch of scanned images sent from the browser extension popup directly to Pending.
pub(crate) fn send_images_from_extension(
    app: &AppHandle,
    batch: tsundoku_core::browser::BrowserImageBatch,
    browser: Option<String>,
) -> tsundoku_core::browser::SentImagesOutcome {
    use tsundoku_core::browser::SentImagesOutcome;

    let Some(pending) = app.try_state::<Arc<PendingLinks>>() else {
        return SentImagesOutcome::default();
    };
    let outcome = pending
        .add_browser_images(batch, browser)
        .unwrap_or_default();
    if outcome.package_id.is_some()
        && let Some(packages) = app.try_state::<Arc<tsundoku_core::packages::PackageStore>>()
    {
        crate::packages::emit_packages(app, &packages);
    }
    outcome
}

/// Announces that a browser download matched Downloaded Before and was sent to Pending, when not in front.
pub(crate) fn browser_duplicate(app: &AppHandle, name: &str, _downloaded_at: i64) {
    tell(
        app,
        NotificationInput::info(
            NotificationKind::AlreadyDownloaded,
            NotificationTarget::Pending,
            "Already Downloaded",
            format!("{name} was downloaded before — sent to Pending."),
        )
        .with_tone(NotificationTone::Warning),
    );
}

/// Announces that a torrent handed over by the browser was already present in Torrents.
pub(crate) fn browser_torrent_already_here(app: &AppHandle, name: &str) {
    announce(
        app,
        NotificationInput::info(
            NotificationKind::NothingToAdd,
            NotificationTarget::Torrents,
            "Already in Torrents",
            format!("{name} is in Torrents already."),
        ),
    );
}

/// Displays a confirmation toast forwarded from the browser extension inside Tsundoku's unified stacking overlay when
/// Custom Notifications is enabled. Returns `false` so the extension can fall back to its in-page toast/badge.
pub(crate) fn show_extension_toast(
    app: &AppHandle,
    toast: tsundoku_core::browser::ExtensionToast,
) -> bool {
    let Some(pending) = app.try_state::<Arc<PendingLinks>>() else {
        return false;
    };
    let options = pending.options();
    if options.desktop_notification_mode != DesktopNotificationMode::Custom
        || !options.custom_notifications
    {
        return false;
    }
    let kind = toast.kind.unwrap_or(NotificationKind::ExtensionNotice);
    let input =
        NotificationInput::info(kind, toast.target, toast.title, toast.body).with_tone(toast.tone);
    app.fuzen_notify(to_plugin_input(input))
}

fn add_sent_from_browser(app: &AppHandle, urls: &[Url]) {
    let links: Vec<String> = urls
        .iter()
        .flat_map(|url| pending::links_in_sent_link(url.as_str()))
        .collect();
    let app = app.clone();
    // Off the main thread, as the shortcut's links are: saving them may wait for the pending links' lock, and a link
    // to a .torrent file is fetched.
    thread::spawn(move || add_found(&app, FoundLinks::sorted(links, Vec::new()), true));
}

/// Settings → Running in the Background.
#[tauri::command]
pub fn background_options(settings: State<'_, Arc<SettingsStore>>) -> BackgroundSettings {
    settings.get().background
}

/// Saves Settings → Running in the Background, adding or removing the tray icon and Tsundoku's entry among Windows'
/// startup apps.
#[tauri::command]
pub fn save_background_options(
    app: AppHandle,
    settings: State<'_, Arc<SettingsStore>>,
    options: BackgroundSettings,
) -> Result<BackgroundSettings, DownloadError> {
    let previous = settings.get().background;
    if IS_DEV_BUILD && options.start_with_windows {
        return Err(DownloadError::Unexpected {
            detail: "Tsundoku Dev never starts with Windows".to_owned(),
        });
    }
    if options.start_with_windows != previous.start_with_windows {
        let startup = app.autolaunch();
        let changed = if options.start_with_windows {
            startup.enable()
        } else {
            startup.disable()
        };
        changed.map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })?;
    }
    settings
        .update(|settings| settings.background = options)
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })?;
    if options.keep_in_tray != previous.keep_in_tray {
        show_tray(&app, options.keep_in_tray).map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })?;
    }
    Ok(options)
}

/// Adds or removes the tray icon.
fn show_tray(app: &AppHandle, show: bool) -> tauri::Result<()> {
    let tray_menu = app.state::<TrayMenu>();
    if !show {
        tray_menu.set_items(None);
        app.remove_tray_by_id(TRAY_ID);
        return Ok(());
    }
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }
    let pending = app.state::<Arc<PendingLinks>>();
    let startable = startable_count(&pending.list());
    let open = MenuItem::with_id(app, OPEN_ID, text::OPEN, true, None::<&str>)?;
    let paused = app
        .try_state::<Arc<SettingsStore>>()
        .map(|settings| settings.get().paused)
        .unwrap_or_default();
    let pause_transfers = MenuItem::with_id(
        app,
        PAUSE_TRANSFERS_ID,
        pause_transfers_text(paused),
        true,
        None::<&str>,
    )?;
    let pause_everything = MenuItem::with_id(
        app,
        PAUSE_EVERYTHING_ID,
        pause_everything_text(paused),
        true,
        None::<&str>,
    )?;
    let watch = CheckMenuItem::with_id(
        app,
        WATCH_ID,
        text::WATCH_CLIPBOARD,
        true,
        pending.options().watch_clipboard,
        None::<&str>,
    )?;
    let start_all = MenuItem::with_id(
        app,
        START_ALL_ID,
        text::start_all(startable),
        startable > 0,
        None::<&str>,
    )?;
    let whole_queue = app.state::<Arc<DownloadQueue>>().whole_queue_action();
    let pause_all = MenuItem::with_id(
        app,
        PAUSE_ALL_ID,
        pause_all_text(whole_queue),
        whole_queue.is_some(),
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, QUIT_ID, text::QUIT, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &PredefinedMenuItem::separator(app)?,
            &pause_transfers,
            &pause_everything,
            &PredefinedMenuItem::separator(app)?,
            &watch,
            &start_all,
            &pause_all,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let tooltip = app
        .try_state::<Arc<QueueStatus>>()
        .and_then(|status| status.tooltip());
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip.as_deref().unwrap_or(text::TOOLTIP))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu_item(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                focus_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    tray_menu.set_items(Some(TrayItems {
        pause_transfers,
        pause_everything,
        watch,
        start_all,
        pause_all,
    }));
    Ok(())
}

fn on_menu_item(app: &AppHandle, id: &str) {
    match id {
        OPEN_ID => focus_main_window(app),
        WATCH_ID => {
            let pending = app.state::<Arc<PendingLinks>>();
            let options = pending.options();
            // The tick follows what's saved (`watching_changed`), whether or not saving worked.
            let _ = pending.set_options(tsundoku_core::settings::AddingSettings {
                watch_clipboard: !options.watch_clipboard,
                ..options
            });
            watching_changed(app, pending.options().watch_clipboard);
        }
        START_ALL_ID => start_all_pending(app),
        PAUSE_ALL_ID => pause_or_resume_all(app),
        PAUSE_TRANSFERS_ID => {
            // Off the menu's thread: pausing torrents waits for the engine. What it couldn't save shows in the views.
            let app = app.clone();
            thread::spawn(move || {
                let _ = crate::pause::toggle_transfers(&app);
            });
        }
        PAUSE_EVERYTHING_ID => {
            // Off the menu's thread: pausing torrents waits for the engine. What it couldn't save shows in the views.
            let app = app.clone();
            thread::spawn(move || {
                let _ = crate::pause::toggle(&app);
            });
        }
        QUIT_ID => quit(app),
        _ => {}
    }
}

/// Pause All Downloads, or Resume All Downloads while everything is stopped: what the item says once the queue has
/// told the menu, worked out again in case it changed since. A failure to save shows in the Queue view's rows.
fn pause_or_resume_all(app: &AppHandle) {
    let queue = app.state::<Arc<DownloadQueue>>();
    let _ = match queue.whole_queue_action() {
        Some(WholeQueueAction::PauseAll) => queue.stop_all(),
        Some(WholeQueueAction::ResumeAll) => queue.resume_all(),
        None => Ok(()),
    };
}

fn pause_transfers_text(paused: Paused) -> &'static str {
    if paused.any_transfers() {
        text::RESUME_TRANSFERS
    } else {
        text::PAUSE_TRANSFERS
    }
}

fn pause_everything_text(paused: Paused) -> &'static str {
    if paused.any() {
        text::RESUME_EVERYTHING
    } else {
        text::PAUSE_EVERYTHING
    }
}

/// Keeps Pause Transfers and Pause Everything current.
pub fn paused_changed(app: &AppHandle, paused: Paused) {
    TrayMenu::with_items(app, move |items| {
        let _ = items.pause_transfers.set_text(pause_transfers_text(paused));
        let _ = items
            .pause_everything
            .set_text(pause_everything_text(paused));
    });
}

fn pause_all_text(action: Option<WholeQueueAction>) -> &'static str {
    match action {
        Some(WholeQueueAction::ResumeAll) => text::RESUME_ALL,
        Some(WholeQueueAction::PauseAll) | None => text::PAUSE_ALL,
    }
}

/// The tray icon's tooltip: where the queue's run stands, or `None` for the app's name. On the main thread, since the
/// tray waits for it otherwise (`queue_status`).
pub fn set_tray_tooltip(app: &AppHandle, tooltip: Option<&str>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(tooltip.unwrap_or(text::TOOLTIP)));
    }
}

/// Keeps Pause All Downloads current: Resume All Downloads while everything is stopped, off with nothing to do.
pub fn queue_changed(app: &AppHandle, items: &[QueueItem]) {
    let action = WholeQueueAction::for_items(items);
    TrayMenu::with_items(app, move |tray_items| {
        let _ = tray_items.pause_all.set_text(pause_all_text(action));
        let _ = tray_items.pause_all.set_enabled(action.is_some());
    });
}

/// Start All Pending: the same links the Pending view's Start All takes, with the default preset.
fn start_all_pending(app: &AppHandle) {
    let default_id = app.state::<Arc<PresetManager>>().overview().default_id;
    if let Ok(count) = app.state::<Arc<PendingLinks>>().start_all(&default_id)
        && count > 0
    {
        announce(
            app,
            NotificationInput::info(
                NotificationKind::StartedPending,
                NotificationTarget::Queue,
                text::STARTED,
                text::links_started(count),
            )
            .with_count(u32::try_from(count).unwrap_or(u32::MAX)),
        );
    }
}

/// Quits, first asking while downloads run (torrents downloading count as downloads), as closing the window does
/// without the tray.
pub(crate) fn quit(app: &AppHandle) {
    let running = app.state::<Arc<DownloadQueue>>().running_count()
        + app
            .try_state::<Arc<Torrents>>()
            .map_or(0, |torrents| torrents.running_count());
    if running == 0 {
        app.exit(0);
        return;
    }
    focus_main_window(app);
    let handle = app.clone();
    app.dialog()
        .message(text::quit_message(running))
        .title(text::QUIT_TITLE)
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            text::QUIT_CONFIRM.to_owned(),
            text::QUIT_CANCEL.to_owned(),
        ))
        .show(move |confirmed| {
            if confirmed {
                handle.exit(0);
            }
        });
}

/// How many pending links Start All Pending would start.
fn startable_count(links: &[PendingLink]) -> usize {
    links
        .iter()
        .filter(|link| pending::starts_with_all(link))
        .count()
}

/// Keeps Start All Pending's count current.
pub fn pending_changed(app: &AppHandle, links: &[PendingLink]) {
    let count = startable_count(links);
    TrayMenu::with_items(app, move |items| {
        let _ = items.start_all.set_text(text::start_all(count));
        let _ = items.start_all.set_enabled(count > 0);
    });
}

/// Keeps Watch Clipboard's tick current, whether Settings or the tray turned the watcher on or off.
pub fn watching_changed(app: &AppHandle, watching: bool) {
    TrayMenu::with_items(app, move |items| {
        let _ = items.watch.set_checked(watching);
    });
}

/// The keys Windows is asked for.
fn shortcut_keys(shortcut: ClipboardShortcut) -> Shortcut {
    let (modifiers, key) = match shortcut {
        ClipboardShortcut::CtrlAltD => (Modifiers::CONTROL | Modifiers::ALT, Code::KeyD),
        ClipboardShortcut::CtrlShiftD => (Modifiers::CONTROL | Modifiers::SHIFT, Code::KeyD),
        ClipboardShortcut::CtrlAltV => (Modifiers::CONTROL | Modifiers::ALT, Code::KeyV),
        ClipboardShortcut::AltShiftD => (Modifiers::ALT | Modifiers::SHIFT, Code::KeyD),
    };
    Shortcut::new(Some(modifiers), key)
}

/// Swaps the clipboard shortcut for another, or for none. When Windows won't give the new keys (another app has
/// them), the old shortcut stays and the error says so.
pub fn change_clipboard_shortcut(
    app: &AppHandle,
    from: Option<ClipboardShortcut>,
    to: Option<ClipboardShortcut>,
) -> Result<(), DownloadError> {
    if from == to {
        return Ok(());
    }
    let shortcuts = app.global_shortcut();
    if let Some(from) = from {
        let _ = shortcuts.unregister(shortcut_keys(from));
    }
    let Some(to) = to else {
        return Ok(());
    };
    if shortcuts.register(shortcut_keys(to)).is_err() {
        if let Some(from) = from {
            let _ = shortcuts.register(shortcut_keys(from));
        }
        return Err(DownloadError::ShortcutTaken {
            keys: to.keys().to_owned(),
        });
    }
    Ok(())
}

/// The global shortcut plugin's handler: pressing the clipboard shortcut adds the links on the clipboard to the
/// pending links, as if pasted there.
pub fn on_shortcut(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state != ShortcutState::Pressed {
        return;
    }
    // Off the main thread: opening the clipboard may wait for another app to close it.
    let app = app.clone();
    thread::spawn(move || add_copied_links(&app));
}

fn add_copied_links(app: &AppHandle) {
    #[cfg(windows)]
    let text = tsundoku_core::clipboard::copied_text().unwrap_or_default();
    #[cfg(not(windows))]
    let text = String::new();
    add_found(app, found_links::found_in_copy(&text), false);
}

/// Adds links sent from outside the window, the clipboard shortcut's or a browser's: magnet links to the torrents, web
/// links to .torrent files fetched for them too, and the other web links (with those that weren't torrents) to the
/// pending links. Each says what came of it.
fn add_found(app: &AppHandle, found: FoundLinks, from_browser: bool) {
    let had_torrents = !found.magnets.is_empty() || !found.torrent_files.is_empty();
    let mut links = found.links;
    let torrents = app.state::<Arc<Torrents>>();
    let mut added = AddedTorrents::default();
    if !found.magnets.is_empty() {
        debug_log::write(
            Area::Adding,
            format_args!(
                "The clipboard shortcut sent {} magnet links",
                found.magnets.len()
            ),
        );
        // Saving failed: the Torrents view shows nothing new, and pasting there tells why.
        if let Ok(outcome) = torrents.add_sent(&found.magnets) {
            added = outcome;
        }
    }
    let magnets_added = added.added;
    if !found.torrent_files.is_empty() {
        debug_log::write(
            Area::Adding,
            format_args!(
                "{} sent {} links to .torrent files",
                if from_browser {
                    "A browser"
                } else {
                    "The clipboard shortcut"
                },
                found.torrent_files.len()
            ),
        );
        if let Ok(fetched) = torrents.add_sent_web_links(&found.torrent_files) {
            added.added += fetched.torrents.added;
            added.already_here += fetched.torrents.already_here;
            links.extend(fetched.links);
        }
    }
    if added.added > 0 {
        let body = if added.added == magnets_added {
            text::magnets_added(added.added)
        } else {
            text::torrents_added(added.added, from_browser)
        };
        announce(
            app,
            NotificationInput::info(
                NotificationKind::AddedToTorrents,
                NotificationTarget::Torrents,
                text::ADDED_TO_TORRENTS,
                body,
            )
            .with_count(added.added),
        );
    } else if added.already_here > 0 {
        announce(
            app,
            NotificationInput::info(
                NotificationKind::NothingToAdd,
                NotificationTarget::Torrents,
                text::NOTHING_TO_ADD,
                text::already_in_torrents(from_browser),
            ),
        );
    }
    if links.is_empty() && had_torrents {
        return;
    }
    add_sent(app, &links, from_browser);
}

/// Adds links sent from outside the window, the clipboard shortcut's or a browser's, and says what came of it.
fn add_sent(app: &AppHandle, links: &[String], from_browser: bool) {
    debug_log::write(
        Area::Adding,
        format_args!(
            "{} sent {} links",
            if from_browser {
                "A browser"
            } else {
                "The clipboard shortcut"
            },
            links.len()
        ),
    );
    if links.is_empty() {
        let why = if from_browser {
            text::NO_LINKS_SENT
        } else {
            text::NO_LINKS
        };
        announce(
            app,
            NotificationInput::info(
                NotificationKind::NothingToAdd,
                NotificationTarget::Pending,
                text::NOTHING_TO_ADD,
                why,
            ),
        );
        return;
    }
    let pending = app.state::<Arc<PendingLinks>>();
    let right_away = pending.options().download_right_away;
    match pending.add_sent(links) {
        Ok(added) if added.added > 0 => announce(
            app,
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                text::ADDED_TO_PENDING,
                text::links_added(added.added, from_browser, right_away),
            )
            .with_count(added.added),
        ),
        Ok(_) => announce(
            app,
            NotificationInput::info(
                NotificationKind::NothingToAdd,
                NotificationTarget::Pending,
                text::NOTHING_TO_ADD,
                text::already_pending(from_browser),
            ),
        ),
        // Saving failed; the Pending view shows nothing new, and pasting there tells why.
        Err(_) => {}
    }
}

/// A page's Click'n'Load button sent links, `added` of them new to Pending: the user hears of it unless the window is
/// in front.
pub fn page_sent(app: &AppHandle, site: &str, added: u32) {
    if added > 0 {
        announce(
            app,
            NotificationInput::info(
                NotificationKind::AddedToPending,
                NotificationTarget::Pending,
                text::page_sent(site, added),
                text::page_links_read(added),
            )
            .with_count(added),
        );
    } else {
        announce(
            app,
            NotificationInput::info(
                NotificationKind::NothingToAdd,
                NotificationTarget::Pending,
                text::NOTHING_TO_ADD,
                text::page_links_pending(site),
            ),
        );
    }
}

/// A link copied in another app was read and stays: the user hears of it unless the window is in front, where the
/// Pending view shows it.
pub fn copied_link_read(app: &AppHandle, title: &str, started: bool) {
    let input = if started {
        NotificationInput::info(
            NotificationKind::Downloading,
            NotificationTarget::Queue,
            text::DOWNLOADING,
            title,
        )
    } else {
        NotificationInput::info(
            NotificationKind::AddedToPending,
            NotificationTarget::Pending,
            text::ADDED_TO_PENDING,
            title,
        )
    };
    announce(app, input);
}

/// A magnet link copied in another app had its file list read: the user hears of it unless the window is in front,
/// where the Torrents view shows it.
pub fn copied_magnet_read(app: &AppHandle, name: &str) {
    announce(
        app,
        NotificationInput::info(
            NotificationKind::AddedToTorrents,
            NotificationTarget::Torrents,
            text::ADDED_TO_TORRENTS,
            name,
        ),
    );
}

/// A link copied in another app lists several items and waits in Pending to be picked from: the user hears of it
/// unless the window is in front, where the Pending view shows it.
pub fn copied_link_to_pick(app: &AppHandle, link: &str, listing: Option<ListingKind>) {
    announce(
        app,
        NotificationInput::info(
            NotificationKind::AddedToPending,
            NotificationTarget::Pending,
            text::ADDED_TO_PENDING,
            text::to_pick_from(listing, link),
        ),
    );
}

/// Pixiv warned the account and its downloads stopped: told as a failure is (Settings → Adding Links' failures), while
/// the window isn't in front, where its notice shows it.
pub fn pixiv_warned(app: &AppHandle) {
    if app.state::<Arc<PendingLinks>>().options().notify_failures {
        tell(
            app,
            NotificationInput::info(
                NotificationKind::PixivWarning,
                NotificationTarget::Queue,
                text::PIXIV_WARNED,
                text::PIXIV_WARNED_BODY,
            )
            .with_tone(NotificationTone::Warning),
        );
    }
}

/// A hidden multi-file check window finished saving a file while Tsundoku wasn't in front: tells the user instead of
/// reopening the check window over their active app.
pub fn check_next_file(app: &AppHandle, site: &str, remaining: usize) {
    if remaining == 0 {
        return;
    }
    if app
        .try_state::<Arc<PendingLinks>>()
        .is_some_and(|pending| pending.options().notify_failures)
    {
        tell(
            app,
            NotificationInput::info(
                NotificationKind::DownloadCheck,
                NotificationTarget::Queue,
                text::CHECK_NEXT_FILE_TITLE,
                text::check_next_file_body(site, remaining),
            )
            .with_tone(NotificationTone::Warning),
        );
    }
}

/// One summary notification for a scheduled Watched run when Settings → Watched's notice is on and the window isn't
/// in front.
pub fn watched_found(app: &AppHandle, new_items: usize, sources: usize) {
    if new_items == 0 || sources == 0 {
        return;
    }
    if app.state::<Arc<SettingsStore>>().get().watched.notify_new {
        tell(
            app,
            NotificationInput::info(
                NotificationKind::WatchedFound,
                NotificationTarget::Watched,
                text::WATCHED,
                text::watched_new_items(new_items, sources),
            )
            .with_count(u32::try_from(new_items).unwrap_or(u32::MAX)),
        );
    }
}

/// A notification about links added, when Settings → Adding Links has them on and the window isn't in front.
fn announce(app: &AppHandle, input: NotificationInput) {
    if app.state::<Arc<PendingLinks>>().options().notify {
        tell(app, input);
    }
}

/// A notification (custom stacking overlay, Windows native toast, or off), unless the main window is in front.
fn tell(app: &AppHandle, input: NotificationInput) {
    if window_in_front(app) {
        return;
    }
    let mode = app
        .state::<Arc<PendingLinks>>()
        .options()
        .desktop_notification_mode;
    match mode {
        DesktopNotificationMode::Off => {}
        DesktopNotificationMode::Custom => {
            let _ = app.fuzen_notify(to_plugin_input(input));
        }
        DesktopNotificationMode::Native => {
            let _ = app
                .notification()
                .builder()
                .title(&input.title)
                .body(&input.body)
                .show();
        }
    }
}

/// How long the queue's run events are gathered before they're told, so failures that come together make one
/// notification, followed by the run's end if it came with them.
const GATHERING_TIME: Duration = Duration::from_millis(1500);

/// The queue's run events waiting to be told (`queue_events`).
#[derive(Default)]
pub struct GatheredEvents {
    events: Mutex<Vec<RunEvent>>,
}

/// A download failed or the queue's run ended: told after a moment, with whatever else happens meanwhile, as
/// Settings → Adding Links asks, while the window isn't in front.
pub fn queue_events(app: &AppHandle, events: Vec<RunEvent>) {
    let Some(gathered) = app.try_state::<GatheredEvents>() else {
        return;
    };
    let mut waiting = gathered
        .events
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let first = waiting.is_empty();
    waiting.extend(events);
    if !first || waiting.is_empty() {
        return;
    }
    drop(waiting);
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(GATHERING_TIME);
        let events = std::mem::take(
            &mut *app
                .state::<GatheredEvents>()
                .events
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        let options = app.state::<Arc<PendingLinks>>().options();
        for notice in notices(&events, options.notify_failures, options.notify_finished) {
            let (kind, tone) = match notice.kind {
                NoticeKind::Failed => (NotificationKind::DownloadFailed, NotificationTone::Error),
                NoticeKind::NeedsCheck => {
                    (NotificationKind::DownloadCheck, NotificationTone::Warning)
                }
                NoticeKind::Finished { failed: 0 } => {
                    (NotificationKind::RunFinished, NotificationTone::Success)
                }
                NoticeKind::Finished { .. } => {
                    (NotificationKind::RunFinished, NotificationTone::Warning)
                }
            };
            tell(
                &app,
                NotificationInput::info(kind, NotificationTarget::Queue, notice.title, notice.body)
                    .with_tone(tone),
            );
        }
    });
}

pub fn window_in_front(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|window| {
        window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(true)
            && window.is_focused().unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_pause_labels_distinguish_transfers_from_monitors() {
        let nothing = Paused::default();
        assert_eq!(pause_transfers_text(nothing), text::PAUSE_TRANSFERS);
        assert_eq!(pause_everything_text(nothing), text::PAUSE_EVERYTHING);

        let transfer_only = Paused {
            downloads: true,
            ..Paused::default()
        };
        assert_eq!(pause_transfers_text(transfer_only), text::RESUME_TRANSFERS);
        assert_eq!(
            pause_everything_text(transfer_only),
            text::RESUME_EVERYTHING
        );

        let monitor_only = Paused {
            clipboard: true,
            ..Paused::default()
        };
        assert_eq!(pause_transfers_text(monitor_only), text::PAUSE_TRANSFERS);
        assert_eq!(pause_everything_text(monitor_only), text::RESUME_EVERYTHING);

        let both = Paused {
            seeding: true,
            watched: true,
            ..Paused::default()
        };
        assert_eq!(pause_transfers_text(both), text::RESUME_TRANSFERS);
        assert_eq!(pause_everything_text(both), text::RESUME_EVERYTHING);
    }

    #[test]
    fn check_next_file_body_handles_singular_and_plural() {
        assert_eq!(
            text::check_next_file_body("MediaFire", 1),
            "File saved. MediaFire has 1 more file waiting for its check in Downloads."
        );
        assert_eq!(
            text::check_next_file_body("MediaFire", 3),
            "File saved. MediaFire has 3 more files waiting for their checks in Downloads."
        );
    }
}
