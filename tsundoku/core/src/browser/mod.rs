//! The browser's downloads, offered by Tsundoku's own browser extension (`tsundoku/browser-extension`): in Look mode,
//! Tsundoku asks the site itself as the browser did (`look`) and notes what it would have done (`seen`); in Take mode,
//! Tsundoku takes matching downloads into Downloads, adopts files the browser finishes first, and leaves manual
//! Save As folders (`picked_folder`), POST forms, and private windows untouched.
//!
//! The browser starts Tsundoku's own exe as its helper (`helper`), registered at each start (`registration`), which
//! passes the extension's messages (`frames`) over a named pipe (`pipe`) to the running app's `bridge`. The app ships
//! the extension itself (`extension`).

mod bridge;
pub mod extension;
mod file_link;
mod frames;
#[cfg(windows)]
pub mod helper;
mod link_actions;
pub(crate) mod look;
pub(crate) mod offer;
mod picked_folder;
#[cfg(windows)]
mod pipe;
mod registration;
mod seen;
mod url_status;

pub use self::bridge::{
    ADOPTED_TORRENT_CLEANUP_DELAY, Bridge, BridgeListener, BrowserConnection, BrowserRow,
    BrowserStatus, ExtensionAppearance, ExtensionDownloadControl, ExtensionDownloadItem,
    ExtensionDownloadKind, ExtensionDownloadState, ExtensionDownloadsSnapshot,
    ExtensionProgressIndicator, ExtensionToast, KnownBrowser, ResolvedTheme, SentImagesOutcome,
    SentLinkOutcome, ShippedExtension, TakeSink, browser_rows, magnet_display_name,
};
pub use self::file_link::FileLink;
#[cfg(windows)]
pub use self::link_actions::{Controlled, FoundLink, LinkAction, LinkToShow, LinkView, find_link};
pub use self::look::{HOLD, LeftReason, Look, LookAnswer, REDIRECT_HOLD, client, look};
pub(crate) use self::offer::host_of;
pub use self::offer::{
    BrowserImage, BrowserImageBatch, BrowserStream, MAX_SEND_IMAGES, Offer, OfferVia, SentHeader,
    StreamKind,
};
pub use self::pipe::pipe_name;
pub use self::registration::{
    DEV_EXTENSION_ID, EXTENSION_ID, HelperRegistration, extension_id, host_name, inspect,
    is_dev_host, register,
};
pub use self::seen::{
    BrowserOutcome, SEEN_KEPT, SeenDownload, SeenList, SeenRuleContext, SeenVerdict,
};
pub use self::url_status::{
    LinkMark, LinkState, MAX_CHECK_URLS, PageCheck, UrlStatus, extract_site_id, magnet_hashes,
    normalize_canonical_url, normalize_exact_url, resolve_url_statuses,
};
