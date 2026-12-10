//! Tsundoku's logic, with no Tauri dependency: downloads, the history, the tools and settings live here, with their
//! tests. The app crate (`src-tauri`) only exposes them to the UI as commands and events.
//!
//! Types the UI reads derive `ts_rs::TS` with `#[ts(export)]`: `cargo test` writes them to the UI's `src/bindings`.

pub mod app_info;
pub mod atomic_file;
pub mod backup;
pub mod browser;
pub mod browsers;
pub mod bug_report;
pub mod cancel;
mod cbc;
mod change_notices;
pub mod changelog;
pub mod click_n_load;
#[cfg(windows)]
pub mod clipboard;
pub mod creator_pictures;
pub mod data_folder;
pub mod database;
pub mod debug_log;
pub mod downloads;
pub mod epub;
pub mod fanbox_account;
pub mod file_types;
pub mod first_run;
pub mod found_links;
pub mod gallery;
pub mod history;
pub mod hosts;
pub mod libtorrent_release;
pub mod link_tracking;
pub mod listing;
mod local_time;
pub mod metadata;
pub mod mirrors;
pub mod name_parts;
pub mod passwords;
pub mod patreon;
pub mod pause;
pub mod pending;
pub mod pixiv_account;
pub mod pixiv_novel;
pub mod pixiv_warning;
pub mod post_links;
pub mod post_names;
pub mod presets;
pub mod preview;
pub mod process;
mod protected;
pub mod relocate;
pub mod room;
pub mod rules;
pub mod settings;
pub mod short_links;
pub mod site_icons;
pub mod site_limits;
pub mod site_pictures;
pub mod sites;
pub mod supported_sites;
mod sync;
pub mod system;
pub mod thumbnails;
pub mod title_bar;
pub mod tools;
pub mod torrents;
pub mod unpack;
pub mod watched;
