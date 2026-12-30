//! The preset, folder rule and queue commands: `tsundoku_core`'s presets, rules and download queue exposed to the
//! UI, with the queue's changes and progress sent as events. Also how the Pending and Queue views arrange their lists.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};
use tsundoku_core::browsers::DiscoveredCookieSource;
use tsundoku_core::database::Database;
use tsundoku_core::downloads::{
    DownloadError, DownloadLog, DownloadProgress, DownloadProgressEvent, DownloadQueue,
    QueueAddParams, QueueItem, QueueListener, QueuePick, QueueSource, RelinkOptions,
};
use tsundoku_core::history::HistoryError;
use tsundoku_core::metadata::VideoInfo;
use tsundoku_core::packages::PackageStore;
use tsundoku_core::passwords::Password;
use tsundoku_core::pending::PendingLinks;
use tsundoku_core::presets::{Preset, PresetError, PresetManager, PresetsOverview};
use tsundoku_core::rules::examples::{Past, RuleExamples, preset_of};
use tsundoku_core::rules::explain::{self, ExplainInput, ExplainTarget, RuleExplanation};
use tsundoku_core::rules::suggestions::{self, RuleSuggestions};
use tsundoku_core::rules::trial::RuleTrial;
use tsundoku_core::rules::{
    self, CookiesFromRule, Destination, DestinationQuery, FolderRule, InspectRemoteZipRule,
    RightAwayRule, RuleError, RuleField, RuleManager, RulePreset, RulePresetQuery, RuleSubject,
    SkipRules, TakeBrowserAction, TakeBrowserRule, UnpackingRule,
};
use tsundoku_core::settings::{
    DownloadSettings, FoldedHeaders, ListArrangements, PickerLayouts, SettingsStore,
};
use tsundoku_core::system::LongPathsNotice;

use crate::queue_status::QueueStatus;
use crate::shell;

/// Sent with every item when the queue changes.
const QUEUE_CHANGED_EVENT: &str = "queue-changed";
/// Sent with a `DownloadProgressEvent` while a download runs.
const DOWNLOAD_PROGRESS_EVENT: &str = "download-progress";
/// Sent when Windows Long Paths disabled causes truncation or a path-too-long failure.
const LONG_PATHS_NEEDED_EVENT: &str = "long-paths-needed";
/// Sent when an incoming link folds into an active download as an alternate mirror.
const MIRROR_FOLDED_EVENT: &str = "mirror-folded";

type Presets<'a> = State<'a, Arc<PresetManager>>;
type Queue<'a> = State<'a, Arc<DownloadQueue>>;
type Rules<'a> = State<'a, Arc<RuleManager>>;

/// Passes the queue's changes on to the UI as events, and to the taskbar and the tray (`QueueStatus`).
pub struct EventListener {
    pub app: AppHandle,
    pub status: Arc<QueueStatus>,
}

impl QueueListener for EventListener {
    fn changed(&self, items: &[QueueItem]) {
        let _ = self.app.emit(QUEUE_CHANGED_EVENT, items);
        crate::background::queue_changed(&self.app, items);
        self.status.changed(&self.app, items);
        crate::browser::notify_url_statuses_changed(&self.app);
        crate::nudge_folder_cleanup(&self.app);
    }

    fn progress(&self, id: i64, progress: &DownloadProgress) {
        let _ = self.app.emit(
            DOWNLOAD_PROGRESS_EVENT,
            DownloadProgressEvent {
                id,
                progress: progress.clone(),
            },
        );
        self.status.progress(&self.app, id, progress);
    }

    fn long_paths_needed(&self, notice: LongPathsNotice) {
        let _ = self.app.emit(LONG_PATHS_NEEDED_EVENT, notice);
    }

    fn mirror_folded(&self, folded: &tsundoku_core::mirrors::FoldedMirror) {
        let _ = self.app.emit(MIRROR_FOLDED_EVENT, folded);
    }
}

#[tauri::command]
pub fn presets_overview(presets: Presets<'_>) -> PresetsOverview {
    presets.overview()
}

#[tauri::command]
pub fn save_preset(presets: Presets<'_>, preset: Preset) -> Result<PresetsOverview, PresetError> {
    presets.save(preset)
}

#[tauri::command]
pub fn duplicate_preset(
    presets: Presets<'_>,
    id: String,
    name: String,
) -> Result<Preset, PresetError> {
    presets.duplicate(&id, name)
}

#[tauri::command]
pub fn add_preset(presets: Presets<'_>, name: String) -> Result<Preset, PresetError> {
    presets.add(name)
}

#[tauri::command]
pub fn create_custom_preset(presets: Presets<'_>, preset: Preset) -> Result<Preset, PresetError> {
    presets.create_custom(preset)
}

#[tauri::command]
pub fn move_preset(
    presets: Presets<'_>,
    id: String,
    index: usize,
) -> Result<PresetsOverview, PresetError> {
    presets.move_to(&id, index)
}

#[tauri::command]
pub fn delete_preset(presets: Presets<'_>, id: String) -> Result<PresetsOverview, PresetError> {
    presets.delete(&id)
}

#[tauri::command]
pub fn reset_preset(presets: Presets<'_>, id: String) -> Result<PresetsOverview, PresetError> {
    presets.reset(&id)
}

#[tauri::command]
pub fn set_default_preset(
    presets: Presets<'_>,
    id: String,
) -> Result<PresetsOverview, PresetError> {
    presets.set_default(&id)
}

/// The yt-dlp arguments a preset gives, shown under the preset editor. `Ask Every Time` has no static format
/// arguments until a download starts, so validate it instead of failing the preview.
#[tauri::command]
pub fn preset_arguments(preset: Preset) -> Result<Vec<String>, PresetError> {
    if preset.is_ask() {
        preset.validate()?;
        return Ok(Vec::new());
    }
    preset.to_args()
}

/// The folder rules, in the order they're tried.
#[tauri::command]
pub fn folder_rules(manager: Rules<'_>) -> Vec<FolderRule> {
    manager.list()
}

/// Replaces every folder rule, and answers with them as saved: trimmed, new ones with their ID.
#[tauri::command]
pub fn save_folder_rules(
    browser: State<'_, crate::browser::Browser>,
    manager: Rules<'_>,
    rules: Vec<FolderRule>,
) -> Result<Vec<FolderRule>, RuleError> {
    let saved = manager.save(rules);
    if saved.is_ok() {
        browser.rules_changed();
    }
    // A rule gone may have been all that kept a creator's picture or a site's icon.
    if let Some(pictures) = tsundoku_core::creator_pictures::pictures() {
        pictures.prune_soon();
    }
    saved
}

/// The two built-in condition-only skip rules (`Skip from Clipboard` and `Leave to Browser`).
#[tauri::command]
pub fn skip_rules(manager: Rules<'_>) -> SkipRules {
    manager.skip_rules()
}

/// Saves both built-in condition-only skip rules and refreshes the browser hand-over hold flags.
#[tauri::command]
pub fn save_skip_rules(
    browser: State<'_, crate::browser::Browser>,
    manager: Rules<'_>,
    rules: SkipRules,
) -> Result<SkipRules, RuleError> {
    let saved = manager.save_skip_rules(rules);
    if saved.is_ok() {
        browser.rules_changed();
    }
    saved
}

/// Whether `Skip from Clipboard` matches `link`, for Rules' Test a Link.
#[tauri::command]
pub fn rule_skip_clipboard(manager: Rules<'_>, link: String) -> bool {
    rules::should_skip_clipboard(&manager.skip_rules().skip_clipboard, &link)
}

/// Where a download would go and what decided it, for the preview card and Pending: with a preset for a video, none
/// for a post, and the rule picked for it, if any.
#[tauri::command]
pub fn download_destination(
    queue: Queue<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
    rule_id: Option<String>,
) -> Destination {
    let preset = preset_id.and_then(|id| presets.get(&id));
    queue.destination(&video, preset.as_ref(), rule_id.as_deref())
}

/// Resolves destinations for multiple links in one IPC call, in the order asked.
#[tauri::command]
pub fn download_destinations(
    queue: Queue<'_>,
    presets: Presets<'_>,
    queries: Vec<DestinationQuery>,
) -> Vec<Destination> {
    queries
        .into_iter()
        .map(|query| {
            let preset = query.preset_id.as_deref().and_then(|id| presets.get(id));
            queue.destination(&query.video, preset.as_ref(), query.rule_id.as_deref())
        })
        .collect()
}

/// The preset a rule picks for a video, the one picked for it first, and which rule, for the preview card and
/// Pending: `None` when no rule picks one, and for a post or a file host's files.
#[tauri::command]
pub fn rule_preset(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    rule_id: Option<String>,
) -> Option<RulePreset> {
    manager.start_preset(&video, rule_id.as_deref(), |id| presets.get(id).is_some())
}

/// Resolves rule-picked presets for multiple videos in one IPC call, in the order asked.
#[tauri::command]
pub fn rule_presets(
    manager: Rules<'_>,
    presets: Presets<'_>,
    queries: Vec<RulePresetQuery>,
) -> Vec<Option<RulePreset>> {
    queries
        .into_iter()
        .map(|query| {
            manager.start_preset(&query.video, query.rule_id.as_deref(), |id| {
                presets.get(id).is_some()
            })
        })
        .collect()
}

/// Whether a rule makes copied and sent links of a video start once read, and which rule, for Rules' Test a Link:
/// `None` when Settings' Download Right Away decides.
#[tauri::command]
pub fn rule_download_right_away(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
) -> Option<RightAwayRule> {
    let preset = preset_id.and_then(|id| presets.get(&id));
    let file_types = manager.file_types();
    let subject = RuleSubject {
        video: &video,
        preset: preset.as_ref(),
        file_types: &file_types,
        known_size: None,
    };
    rules::right_away_rule(&manager.list(), &subject)
}

/// Whether a rule overrides Settings → Browser → Take Browser Downloads, and which rule, for Rules' Test a Link.
#[tauri::command]
pub fn rule_take_browser(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
) -> Option<TakeBrowserRule> {
    let preset = preset_id.and_then(|id| presets.get(&id));
    let file_types = manager.file_types();
    let subject = RuleSubject {
        video: &video,
        preset: preset.as_ref(),
        file_types: &file_types,
        known_size: None,
    };
    if video.site != tsundoku_core::torrents::SITE
        && rules::leaves_to_browser(&manager.skip_rules().leave_browser, &subject, &[])
    {
        return Some(TakeBrowserRule {
            take_browser: TakeBrowserAction::Leave,
            rule: 0,
            name: Some("Leave to Browser".to_owned()),
        });
    }
    rules::take_browser_rule(&manager.list(), &subject)
}

/// What the rules see of a read link and what they make of it besides (the rules that match, its file name), with its
/// preset and the rule picked for it, for Rules' Test a Link.
#[tauri::command]
pub fn rule_trial(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
    rule_id: Option<String>,
) -> RuleTrial {
    let preset = preset_id.and_then(|id| presets.get(&id));
    manager.trial(&video, preset.as_ref(), rule_id.as_deref())
}

/// Whether a rule unpacks a video's archives, and where, and which rule, the one picked for it first, for Rules' Test
/// a Link: `None` when Settings → Archives decides.
#[tauri::command]
pub fn rule_unpacking(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
    rule_id: Option<String>,
) -> Option<UnpackingRule> {
    let preset = preset_id.and_then(|id| presets.get(&id));
    let file_types = manager.file_types();
    let subject = RuleSubject {
        video: &video,
        preset: preset.as_ref(),
        file_types: &file_types,
        known_size: None,
    };
    rules::unpacking_rule(&manager.list(), &subject, rule_id.as_deref())
}

/// Whether matching direct HTTP `.zip` links are auto-inspected via HTTP `Range`, with the deciding rule (`TSUN-130`).
#[tauri::command]
pub fn rule_inspect_remote_zip(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
    rule_id: Option<String>,
) -> Option<InspectRemoteZipRule> {
    let preset = preset_id.and_then(|id| presets.get(&id));
    let file_types = manager.file_types();
    let subject = RuleSubject {
        video: &video,
        preset: preset.as_ref(),
        file_types: &file_types,
        known_size: None,
    };
    rules::inspect_remote_zip_rule(&manager.list(), &subject, rule_id.as_deref())
}

/// What the Rules editor suggests for conditions' values: the history's sites and uploaders, the torrents' names and
/// their trackers' sites.
#[tauri::command]
pub fn rule_suggestions(
    database: State<'_, Arc<Database>>,
) -> Result<RuleSuggestions, HistoryError> {
    suggestions::suggestions(&database)
}

/// The history's newest downloads a rule being edited matches, with the folder and file name it would give them, for
/// the Rules editor's examples (TSUN-103). Read off the main thread, since it looks at thousands of downloads.
#[tauri::command]
pub async fn rule_examples(
    manager: Rules<'_>,
    database: State<'_, Arc<Database>>,
    rule: FolderRule,
) -> Result<RuleExamples, HistoryError> {
    let manager = Arc::clone(&manager);
    let database = Arc::clone(&database);
    tauri::async_runtime::spawn_blocking(move || manager.examples(&database, &rule))
        .await
        .map_err(|error| HistoryError::Database {
            detail: error.to_string(),
        })?
}

#[tauri::command]
pub fn queue_items(queue: Queue<'_>) -> Vec<QueueItem> {
    queue.items()
}

#[tauri::command]
pub fn add_to_queue(
    app: AppHandle,
    queue: Queue<'_>,
    packages: State<'_, Arc<PackageStore>>,
    video: VideoInfo,
    preset_id: String,
    overwrite: bool,
    mut options: QueueAddParams,
) -> Result<QueueItem, DownloadError> {
    let package_id = options.package_id;
    let quality = options.quality.take();
    let item = match quality {
        Some(quality) => {
            queue.add_video_with_quality(video, &preset_id, quality, overwrite, options.into())?
        }
        None => queue.add_video_with(video, &preset_id, overwrite, options.into())?,
    };
    if package_id.is_some() {
        crate::packages::emit_packages(&app, &packages);
    }
    Ok(item)
}

/// Adds a post of images, whose files all go into the site's folder in the posts folder, or a file host's link, with
/// the rule picked for it, if any, and the password that opened it.
#[tauri::command]
pub fn add_post_to_queue(
    app: AppHandle,
    queue: Queue<'_>,
    packages: State<'_, Arc<PackageStore>>,
    video: VideoInfo,
    options: QueueAddParams,
) -> Result<QueueItem, DownloadError> {
    let package_id = options.package_id;
    let item = queue.add_post_with(video, options.into())?;
    if package_id.is_some() {
        crate::packages::emit_packages(&app, &packages);
    }
    Ok(item)
}

/// Enter Password, for a download that waits for one: it starts with it.
#[tauri::command]
pub fn enter_download_password(
    queue: Queue<'_>,
    id: i64,
    password: String,
) -> Result<(), DownloadError> {
    let password = Password::new(password).ok_or(DownloadError::WrongState)?;
    queue.enter_password(id, password)
}

/// A password for an archive a failed download brought, which none of the passwords Tsundoku knows opened: it's tried
/// on its archives with them, and the download is retried, which only unpacks.
#[tauri::command]
pub fn enter_archive_password(
    queue: Queue<'_>,
    id: i64,
    password: String,
) -> Result<(), DownloadError> {
    let password = Password::new(password).ok_or(DownloadError::WrongState)?;
    queue.enter_archive_password(id, password)
}

/// How many passwords used before are kept, for Settings → Passwords: those that opened a link or an archive while
/// Save Past Passwords was on. Never the passwords themselves.
#[tauri::command]
pub fn past_password_count(queue: Queue<'_>) -> Result<u32, DownloadError> {
    queue
        .passwords()
        .past_count()
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })
}

/// Forget Past Passwords: every password used before is forgotten. Settings' list stays, and so does each download's
/// own password.
#[tauri::command]
pub fn forget_past_passwords(queue: Queue<'_>) -> Result<(), DownloadError> {
    queue
        .passwords()
        .forget_past()
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })
}

/// Saves a download that isn't running in a folder picked for it, or back in the rules' (`None`).
#[tauri::command]
pub fn set_queue_folder(
    queue: Queue<'_>,
    id: i64,
    folder: Option<String>,
) -> Result<QueueItem, DownloadError> {
    queue.set_folder(id, folder)
}

/// Adds the items picked from a channel, playlist or account (`source`), each as its own download. How many were
/// added.
#[tauri::command]
pub fn add_many_to_queue(
    app: AppHandle,
    queue: Queue<'_>,
    packages: State<'_, Arc<PackageStore>>,
    picks: Vec<QueuePick>,
    source: Option<QueueSource>,
    package_id: Option<i64>,
) -> Result<usize, DownloadError> {
    let added = queue.add_many_with(picks, source, package_id)?;
    if package_id.is_some() {
        crate::packages::emit_packages(&app, &packages);
    }
    Ok(added)
}

/// Where downloads go when no folder is chosen: a Tsundoku folder in Downloads.
#[tauri::command]
pub fn default_download_folder() -> String {
    tsundoku_core::settings::default_download_folder()
        .display()
        .to_string()
}

#[tauri::command]
pub fn stop_download(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.stop(id)
}

#[tauri::command]
pub fn resume_download(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.resume(id)
}

#[tauri::command]
pub fn retry_download(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.retry(id)
}

#[tauri::command]
pub fn switch_queue_mirror(
    queue: Queue<'_>,
    id: i64,
    mirror_url: String,
) -> Result<QueueItem, DownloadError> {
    queue.switch_mirror(id, &mirror_url)
}

#[tauri::command]
pub fn try_next_queue_mirror(queue: Queue<'_>, id: i64) -> Result<QueueItem, DownloadError> {
    queue.try_next_mirror(id)
}

#[tauri::command]
pub async fn relink_download(
    queue: Queue<'_>,
    id: i64,
    options: RelinkOptions,
) -> Result<QueueItem, DownloadError> {
    let queue = Arc::clone(&queue);
    tauri::async_runtime::spawn_blocking(move || queue.relink(id, options))
        .await
        .map_err(|error| DownloadError::Unexpected {
            detail: error.to_string(),
        })?
}

/// Try Now: starts a download that waits to try again, or for its site, without waiting any longer.
#[tauri::command]
pub fn try_download_now(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.try_now(id)
}

#[tauri::command]
pub fn cancel_download(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.cancel(id)
}

/// Pause All: stops every running download and holds every waiting one.
#[tauri::command]
pub fn stop_all_downloads(queue: Queue<'_>) -> Result<(), DownloadError> {
    queue.stop_all()
}

#[tauri::command]
pub fn resume_all_downloads(queue: Queue<'_>) -> Result<(), DownloadError> {
    queue.resume_all()
}

#[tauri::command]
pub fn retry_failed_downloads(queue: Queue<'_>) -> Result<(), DownloadError> {
    queue.retry_failed()
}

/// Pause All for the downloads under one source's heading in the Queue.
#[tauri::command]
pub fn stop_these_downloads(queue: Queue<'_>, ids: Vec<i64>) -> Result<(), DownloadError> {
    queue.stop_these(&ids)
}

/// Resume All for the downloads under one source's heading.
#[tauri::command]
pub fn resume_these_downloads(queue: Queue<'_>, ids: Vec<i64>) -> Result<(), DownloadError> {
    queue.resume_these(&ids)
}

/// Retry Failed for the downloads under one source's heading.
#[tauri::command]
pub fn retry_these_downloads(queue: Queue<'_>, ids: Vec<i64>) -> Result<(), DownloadError> {
    queue.retry_these(&ids)
}

/// Cancel for each of the downloads under one source's heading that isn't done.
#[tauri::command]
pub fn cancel_these_downloads(queue: Queue<'_>, ids: Vec<i64>) -> Result<(), DownloadError> {
    queue.cancel_these(&ids)
}

/// Clear Finished for the downloads under one source's heading, and answers how many: Undo puts them back
/// (`restore_cleared_downloads`).
#[tauri::command]
pub fn clear_these_downloads(queue: Queue<'_>, ids: Vec<i64>) -> Result<usize, DownloadError> {
    queue.clear_these(&ids)
}

/// Moves a waiting download to the front of the line.
#[tauri::command]
pub fn download_next(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.download_next(id)
}

/// Removes the finished downloads, and answers how many: Undo puts them back (`restore_cleared_downloads`).
#[tauri::command]
pub fn clear_finished_downloads(queue: Queue<'_>) -> Result<usize, DownloadError> {
    queue.clear_finished()
}

/// Removes one finished download; Undo puts it back (`restore_cleared_downloads`).
#[tauri::command]
pub fn remove_finished_download(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    queue.remove_finished(id)
}

/// Undo for the last Clear Finished, or the last finished download removed.
#[tauri::command]
pub fn restore_cleared_downloads(queue: Queue<'_>) -> Result<(), DownloadError> {
    queue.restore_cleared().map(|_| ())
}

/// Renames a download in Downloads (immediate for Done, queued on finish while Running, saved for Waiting/Stopped/Failed).
#[tauri::command]
pub async fn rename_queue_item(
    app: AppHandle,
    queue: Queue<'_>,
    id: i64,
    name: String,
    follow_rules: Option<bool>,
) -> Result<QueueItem, DownloadError> {
    let queue = Arc::clone(&queue);
    let item = tauri::async_runtime::spawn_blocking(move || {
        queue.rename_following(id, &name, follow_rules.unwrap_or(false))
    })
    .await
    .map_err(|error| DownloadError::Unexpected {
        detail: error.to_string(),
    })??;
    crate::nudge_folder_cleanup(&app);
    Ok(item)
}

/// Where renaming a download to `name` would move it, for the rename dialog's offer.
#[tauri::command]
pub fn queue_rename_move(
    queue: Queue<'_>,
    id: i64,
    name: String,
) -> Result<Option<tsundoku_core::rename::RenameMove>, DownloadError> {
    queue.rename_move(id, &name)
}

/// How downloads run: how many at once, the speed limit, the cookies browser, and where posts go and how fast.
#[tauri::command]
pub fn download_options(queue: Queue<'_>) -> DownloadSettings {
    queue.options()
}

/// Off the main thread, since saving can start downloads (one more at once, a site's limit raised).
#[tauri::command]
pub async fn save_download_options(
    queue: Queue<'_>,
    pending: State<'_, Arc<PendingLinks>>,
    watched: State<'_, Arc<tsundoku_core::watched::WatchedSources>>,
    cleaner: State<'_, Arc<tsundoku_core::folder_cleanup::FolderCleaner>>,
    options: DownloadSettings,
) -> Result<DownloadSettings, DownloadError> {
    let queue = Arc::clone(&queue);
    let watched = Arc::clone(&watched);
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let previous_banned = queue.options().pixiv_banned_tags;
        let saved = queue.set_options(options)?;
        if saved.pixiv_banned_tags != previous_banned && !saved.pixiv_banned_tags.is_empty() {
            let _ = watched.apply_pixiv_banned_tags();
        }
        Ok::<_, DownloadError>(saved)
    })
    .await
    .map_err(|error| DownloadError::Unexpected {
        detail: error.to_string(),
    })??;
    tsundoku_core::mirrors::prefer_hosts(&saved.preferred_mirror_hosts);
    pending.wake_reader();
    cleaner.settings_changed();
    Ok(saved)
}

/// The hosts Settings → Downloads → Preferred Hosts offers.
#[tauri::command]
pub fn mirror_hosts() -> Vec<tsundoku_core::mirrors::MirrorHost> {
    tsundoku_core::mirrors::mirror_hosts()
}

/// Browser profiles and Firefox/Zen containers discovered across all supported browsers on this machine.
#[tauri::command]
pub fn browser_cookie_sources() -> Vec<DiscoveredCookieSource> {
    tsundoku_core::browsers::available_cookie_sources()
}

/// Which rule overrides cookie source selection for a video link, if any, for Rules' Test a Link.
#[tauri::command]
pub fn rule_cookies_from(
    manager: Rules<'_>,
    presets: Presets<'_>,
    video: VideoInfo,
    preset_id: Option<String>,
    rule_id: Option<String>,
) -> Option<CookiesFromRule> {
    let preset = preset_id.and_then(|id| presets.get(&id));
    manager.cookies_from(&video, preset.as_ref(), rule_id.as_deref())
}

/// How the Pending and Queue views group and sort their lists.
#[tauri::command]
pub fn list_arrangements(settings: State<'_, Arc<SettingsStore>>) -> ListArrangements {
    settings.get().lists
}

#[tauri::command]
pub fn save_list_arrangements(
    settings: State<'_, Arc<SettingsStore>>,
    arrangements: ListArrangements,
) -> Result<ListArrangements, DownloadError> {
    settings
        .update(|settings| settings.lists = arrangements)
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })?;
    Ok(arrangements)
}

/// How the pickers show what they offer: a listing's items and a post's files.
#[tauri::command]
pub fn picker_layouts(settings: State<'_, Arc<SettingsStore>>) -> PickerLayouts {
    settings.get().pickers
}

#[tauri::command]
pub fn save_picker_layouts(
    settings: State<'_, Arc<SettingsStore>>,
    layouts: PickerLayouts,
) -> Result<PickerLayouts, DownloadError> {
    settings
        .update(|settings| settings.pickers = layouts)
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })?;
    Ok(layouts)
}

/// Heading keys folded away across grouped list views, persisted across launches.
#[tauri::command]
pub fn folded_headers(settings: State<'_, Arc<SettingsStore>>) -> FoldedHeaders {
    settings.get().folded_headers
}

#[tauri::command]
pub fn save_folded_headers(
    settings: State<'_, Arc<SettingsStore>>,
    headers: FoldedHeaders,
) -> Result<FoldedHeaders, DownloadError> {
    let normalized = headers.normalized();
    settings
        .update(|settings| settings.folded_headers = normalized.clone())
        .map_err(|error| DownloadError::Storage {
            detail: error.to_string(),
        })?;
    Ok(normalized)
}

/// The end of a download's log, for the Queue's log viewer.
#[tauri::command]
pub fn download_log(queue: Queue<'_>, id: i64) -> Result<DownloadLog, DownloadError> {
    queue.log(id)
}

/// Opens the download's log in the default text editor, off the window's thread (`shell`).
#[tauri::command]
pub async fn open_download_log(queue: Queue<'_>, id: i64) -> Result<(), DownloadError> {
    let path = queue.log_path(id);
    let unexpected = |detail: String| DownloadError::Unexpected { detail };
    shell::in_background(
        move || {
            if !path.is_file() {
                return Err(DownloadError::NotFound);
            }
            shell::open_file(&path).map_err(|error| unexpected(error.to_string()))
        },
        unexpected,
    )
    .await
}

/// Read-only **Explain Rule Match** inspection across all 5 views (`Pending`, `Downloads`, `History`, `Torrents`,
/// and `Settings → Browser → Seen in the Browser`), evaluating strictly against stored metadata without re-fetching.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn explain_rule_match(
    target: ExplainTarget,
    settings: State<'_, Arc<SettingsStore>>,
    pending: State<'_, Arc<PendingLinks>>,
    queue: Queue<'_>,
    history: State<'_, Arc<tsundoku_core::history::History>>,
    torrents: State<'_, Arc<tsundoku_core::torrents::Torrents>>,
    packages: State<'_, Arc<PackageStore>>,
    browser: State<'_, crate::browser::Browser>,
) -> Result<RuleExplanation, String> {
    let current = settings.get();
    let presets = &current.presets.list;
    let package_name = |id: Option<i64>| {
        id.and_then(|pkg_id| packages.get(pkg_id).ok().flatten().map(|pkg| pkg.name))
    };

    match target {
        ExplainTarget::Pending { id } => {
            let link = pending
                .list()
                .into_iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| "This pending link is no longer available.".to_owned())?;
            let pkg = package_name(link.package_id);
            let video = link
                .preview
                .as_ref()
                .map(|preview| preview.video.clone())
                .unwrap_or_else(|| rules::video_for_link(&link.link));
            let preset = link
                .preset_id
                .as_deref()
                .and_then(|preset_id| presets.iter().find(|p| p.id == preset_id))
                .or_else(|| presets.iter().find(|p| p.id == current.presets.default_id));
            let extra_links_owned: Vec<String> = {
                let mut extras = Vec::new();
                if !link.link.is_empty() && !link.link.eq_ignore_ascii_case(&video.url) {
                    extras.push(link.link.clone());
                }
                for mirror in &link.mirrors {
                    if !mirror.url.is_empty() && !extras.contains(&mirror.url) {
                        extras.push(mirror.url.clone());
                    }
                }
                extras
            };
            let extra_refs: Vec<&str> = extra_links_owned.iter().map(String::as_str).collect();
            let is_browser = video.direct.as_ref().is_some_and(|d| d.from_browser);
            let is_torrent = video.site == tsundoku_core::torrents::SITE;
            let title = if !video.title.trim().is_empty() {
                video.title.clone()
            } else {
                link.link.clone()
            };
            let subtitle = video.site_name.clone();
            Ok(explain::explain(
                &current,
                &ExplainInput {
                    title,
                    subtitle,
                    link: Some(link.link),
                    video: &video,
                    preset,
                    known_size: None,
                    picked_rule_id: link.rule_id.as_deref(),
                    chosen_folder: link.folder.as_deref(),
                    package_name: pkg.as_deref(),
                    extra_links: &extra_refs,
                    missing_fields: Vec::new(),
                    is_browser_item: is_browser,
                    is_torrent,
                },
            ))
        }
        ExplainTarget::Queue { id } => {
            let item = queue
                .items()
                .into_iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| "This download is no longer in Downloads.".to_owned())?;
            let pkg = package_name(item.package_id);
            let is_browser = item.video.direct.as_ref().is_some_and(|d| d.from_browser);
            let is_torrent = item.video.site == tsundoku_core::torrents::SITE;
            let extra_links_owned: Vec<String> = item
                .direct
                .as_ref()
                .map(|direct| {
                    let mut extras = Vec::new();
                    if !direct.download_url.is_empty()
                        && !direct.download_url.eq_ignore_ascii_case(&item.video.url)
                    {
                        extras.push(direct.download_url.clone());
                    }
                    extras
                })
                .unwrap_or_default();
            let extra_refs: Vec<&str> = extra_links_owned.iter().map(String::as_str).collect();
            let known_size = item.direct.as_ref().and_then(|d| d.expected_size).map(Some);
            Ok(explain::explain(
                &current,
                &ExplainInput {
                    title: item.video.title.clone(),
                    subtitle: item.video.site_name.clone(),
                    link: Some(item.video.url.clone()),
                    video: &item.video,
                    preset: item.preset.as_ref(),
                    known_size,
                    picked_rule_id: item.rule_id.as_deref(),
                    chosen_folder: item.folder_chosen.then_some(item.folder.as_str()),
                    package_name: pkg.as_deref(),
                    extra_links: &extra_refs,
                    missing_fields: Vec::new(),
                    is_browser_item: is_browser,
                    is_torrent,
                },
            ))
        }
        ExplainTarget::History { video_id } => {
            let download = history
                .example_download(video_id)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "This item is no longer in History.".to_owned())?;
            let past = Past::of(&download);
            let preset = preset_of(&download, presets);
            let mut missing_fields = Vec::new();
            if !past.size_known {
                missing_fields.push(RuleField::Size);
            }
            if !past.page_known {
                missing_fields.push(RuleField::Page);
            }
            if !past.tags_known {
                missing_fields.push(RuleField::Tags);
            }
            if !past.trackers_known {
                missing_fields.push(RuleField::Tracker);
            }
            if past.as_if_from_browser.is_some() {
                missing_fields.push(RuleField::Source);
            }
            let is_browser = past.video.direct.as_ref().is_some_and(|d| d.from_browser);
            let is_torrent = past.video.site == tsundoku_core::torrents::SITE;
            Ok(explain::explain(
                &current,
                &ExplainInput {
                    title: past.video.title.clone(),
                    subtitle: past.video.site_name.clone(),
                    link: Some(past.video.url.clone()),
                    video: &past.video,
                    preset,
                    known_size: download.rule_details.size,
                    picked_rule_id: None,
                    chosen_folder: None,
                    package_name: None,
                    extra_links: &[],
                    missing_fields,
                    is_browser_item: is_browser,
                    is_torrent,
                },
            ))
        }
        ExplainTarget::Torrent { id } => {
            let torrent = torrents
                .list()
                .into_iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| "This torrent is no longer available.".to_owned())?;
            let title = torrent
                .custom_name
                .clone()
                .or_else(|| torrent.name.clone())
                .or_else(|| torrent.info_hash.clone())
                .unwrap_or_else(|| "Torrent".to_owned());
            let link = torrent.link.clone().or_else(|| torrent.magnet_link.clone());
            let video = torrent.video.clone().unwrap_or_else(|| {
                let mut stand_in = crate::browser::torrent_stand_in_for_explain(
                    link.clone().unwrap_or_default(),
                    title.clone(),
                    None,
                );
                stand_in.trackers = torrent
                    .trackers
                    .iter()
                    .map(|tracker| tracker.url.clone())
                    .collect();
                stand_in
            });
            Ok(explain::explain(
                &current,
                &ExplainInput {
                    title,
                    subtitle: tsundoku_core::torrents::SITE_NAME.to_owned(),
                    link,
                    video: &video,
                    preset: None,
                    known_size: None,
                    picked_rule_id: torrent.rule_id.as_deref(),
                    chosen_folder: torrent.folder.as_deref(),
                    package_name: None,
                    extra_links: &[],
                    missing_fields: Vec::new(),
                    is_browser_item: false,
                    is_torrent: true,
                },
            ))
        }
        ExplainTarget::BrowserSeen { id } => {
            let (seen, ctx) = browser
                .seen_rule_context(&id)
                .ok_or_else(|| "This browser download is no longer kept in memory.".to_owned())?;
            let offer = tsundoku_core::browser::Offer {
                id: seen.id.clone(),
                via: seen
                    .via
                    .unwrap_or(tsundoku_core::browser::OfferVia::Headers),
                url: ctx.url.clone(),
                first_url: ctx.first_url.clone(),
                page: ctx.page.clone(),
                name: ctx.name.clone(),
                size: ctx.size,
                kind: ctx.kind.clone(),
                why: String::new(),
                frame: None,
                store_id: None,
                path: None,
                download_id: None,
                skip_duplicate: false,
                headers: Vec::new(),
            };
            let direct_video = tsundoku_core::downloads::video_for_direct(&offer, ctx.size);
            let video = if ctx.is_torrent {
                crate::browser::torrent_stand_in_for_explain(
                    ctx.url.clone(),
                    direct_video.title.clone(),
                    ctx.page.clone(),
                )
            } else {
                direct_video
            };
            let mut extra_owned = Vec::new();
            if !ctx.url.is_empty() && !ctx.url.eq_ignore_ascii_case(&video.url) {
                extra_owned.push(ctx.url.clone());
            }
            if let Some(first) = ctx.first_url.as_deref()
                && !first.is_empty()
                && !first.eq_ignore_ascii_case(&video.url)
                && !extra_owned
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(first))
            {
                extra_owned.push(first.to_owned());
            }
            let extra_refs: Vec<&str> = extra_owned.iter().map(String::as_str).collect();
            let title = if !ctx.name.trim().is_empty() {
                ctx.name.clone()
            } else {
                seen.site.clone()
            };
            let link = ctx
                .first_url
                .clone()
                .or_else(|| ctx.page.clone())
                .or_else(|| (!ctx.url.is_empty()).then_some(ctx.url.clone()));
            Ok(explain::explain(
                &current,
                &ExplainInput {
                    title,
                    subtitle: seen.site,
                    link,
                    video: &video,
                    preset: None,
                    known_size: Some(ctx.size),
                    picked_rule_id: None,
                    chosen_folder: None,
                    package_name: None,
                    extra_links: &extra_refs,
                    missing_fields: Vec::new(),
                    is_browser_item: true,
                    is_torrent: ctx.is_torrent,
                },
            ))
        }
    }
}
