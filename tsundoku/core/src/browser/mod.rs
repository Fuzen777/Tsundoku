//! The browser's downloads, offered by Tsundoku's own browser extension (`tsundoku/browser-extension`): for each one,
//! Tsundoku asks the site itself as the browser did (`look`) and notes what it would have done (`seen`). In this first
//! step it never takes a download: the browser always keeps it.
//!
//! The browser starts Tsundoku's own exe as its helper (`helper`), registered at each start (`registration`), which
//! passes the extension's messages (`frames`) over a named pipe (`pipe`) to the running app's `bridge`. The app ships
//! the extension itself (`extension`).

mod bridge;
pub mod extension;
mod frames;
#[cfg(windows)]
pub mod helper;
mod look;
mod offer;
#[cfg(windows)]
mod pipe;
mod registration;
mod seen;

pub use self::bridge::{
    Bridge, BridgeListener, BrowserConnection, BrowserStatus, ShippedExtension,
};
pub use self::look::{HOLD, LeftReason, Look, LookAnswer, client, look};
pub use self::offer::{Offer, OfferVia, SentHeader};
#[cfg(windows)]
pub use self::pipe::pipe_name;
pub use self::registration::{EXTENSION_ID, HelperRegistration, host_name, register};
pub use self::seen::{BrowserOutcome, SEEN_KEPT, SeenDownload, SeenList, SeenVerdict};
