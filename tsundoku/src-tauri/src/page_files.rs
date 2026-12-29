//! Look for Files on This Page, exposed to the UI (`tsundoku_core::page_files`).

use std::sync::Arc;

use tauri::{AppHandle, State};
use tsundoku_core::cancel::CancelToken;
use tsundoku_core::downloads::DownloadError;
use tsundoku_core::file_types::FileTypeManager;
use tsundoku_core::found_links::FoundLinks;
use tsundoku_core::metadata::PreviewError;
use tsundoku_core::packages::PackageStore;
use tsundoku_core::page_files::{AddedFromPage, LINKS, PageFiles, PageFinder, PageItem, PagePicks};
use tsundoku_core::pending::PendingLinks;
use tsundoku_core::supported_sites;
use tsundoku_core::tools::{ToolId, ToolManager};
use tsundoku_core::torrents::Torrents;
use tsundoku_core::torrents::links::is_magnet;

type Finder<'a> = State<'a, Arc<PageFinder>>;

/// The files and supported links on `link`'s page, read when the button on it is pressed.
#[tauri::command]
pub async fn look_for_page_files(
    finder: Finder<'_>,
    types: State<'_, Arc<FileTypeManager>>,
    tools: State<'_, Arc<ToolManager>>,
    link: String,
) -> Result<PageFiles, PreviewError> {
    let finder = Arc::clone(&finder);
    let types = types.list();
    let tools = Arc::clone(&tools);
    tauri::async_runtime::spawn_blocking(move || {
        finder.look(
            &link,
            &types,
            || {
                supported_sites::tool_site_names(
                    tools.executable(ToolId::YtDlp).as_deref(),
                    tools.executable(ToolId::GalleryDl).as_deref(),
                )
            },
            &CancelToken::new(),
        )
    })
    .await
    .unwrap_or_else(|error| {
        Err(PreviewError::Failed {
            detail: error.to_string(),
        })
    })
}

/// Adds what was picked from the page last looked at for its link: files and links to Pending in one package,
/// torrents to Torrents. The page's own link then leaves Pending.
#[tauri::command]
pub async fn add_page_files(
    app: AppHandle,
    finder: Finder<'_>,
    pending: State<'_, Arc<PendingLinks>>,
    torrents: State<'_, Arc<Torrents>>,
    packages: State<'_, Arc<PackageStore>>,
    picks: PagePicks,
) -> Result<AddedFromPage, DownloadError> {
    let finder = Arc::clone(&finder);
    let pending = Arc::clone(&pending);
    let torrents = Arc::clone(&torrents);
    let packages = Arc::clone(&packages);
    tauri::async_runtime::spawn_blocking(move || {
        let looked = finder.looked(&picks.link).ok_or(DownloadError::NotFound)?;
        let picked: Vec<&PageItem> = looked
            .files
            .items
            .iter()
            .filter(|item| picks.urls.contains(&item.url))
            .collect();
        let (links, files): (Vec<&PageItem>, Vec<&PageItem>) =
            picked.into_iter().partition(|item| item.group == LINKS);
        let (magnets, links): (Vec<String>, Vec<String>) = links
            .into_iter()
            .map(|item| item.url.clone())
            .partition(|url| is_magnet(url));
        let mut found = FoundLinks::sorted(links, magnets);
        let mut outcome = AddedFromPage::default();
        if !found.magnets.is_empty() {
            let added = torrents.add_magnets(&found.magnets)?;
            outcome.torrents += added.added;
            outcome.already_here += added.already_here;
        }
        if !found.torrent_files.is_empty() {
            let fetched = torrents.add_web_links(&found.torrent_files)?;
            outcome.torrents += fetched.torrents.added;
            outcome.already_here += fetched.torrents.already_here;
            found.links.extend(fetched.links);
        }
        if !files.is_empty() || !found.links.is_empty() {
            let added =
                pending.add_page_files(&looked, &files, &found.links, &picks.package_name)?;
            outcome.added = added.added;
            outcome.already_here += added.already_here;
            crate::packages::emit_packages(&app, &packages);
        }
        if let Some(id) = picks.pending_id {
            pending.page_looked_at(id)?;
        }
        finder.forget(&picks.link);
        Ok(outcome)
    })
    .await
    .unwrap_or_else(|error| {
        Err(DownloadError::Unexpected {
            detail: error.to_string(),
        })
    })
}
