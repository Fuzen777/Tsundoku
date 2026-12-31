//! Sign-ins asked of Tsundoku's own extension in a browser (`browser::Bridge`), for Chromium-based ones: their cookies
//! are encrypted with a key only the browser can use, so neither yt-dlp nor Tsundoku can read them from its files. Only
//! an open browser answers, and only a browser picked for a link is asked (`browsers::effective_override` and Settings'
//! own choice, never Automatic). A sign-in is asked for each time it's needed and kept nowhere, but in the file a tool
//! reads it from while it runs (`site_accounts::temp_jar`).

use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::browsers::{self, CookieAuth, CookieUse};
use crate::settings::CookiesBrowser;
use crate::site_accounts::{self, SiteCookie};
use crate::sites;

/// What asks the browsers (the bridge).
pub trait ExtensionSignIns: Send + Sync {
    /// Whether the extension has ever connected from this browser.
    fn has_extension(&self, browser: CookiesBrowser) -> bool;
    /// Whether it's connected from it now.
    fn is_open(&self, browser: CookiesBrowser) -> bool;
    /// The cookies of `domains` and their subdomains in each of the browser's profiles the extension is in.
    fn cookies(&self, browser: CookiesBrowser, domains: &[String]) -> Vec<Vec<SiteCookie>>;
}

static ASKED: Mutex<Option<Weak<dyn ExtensionSignIns>>> = Mutex::new(None);

/// Sets what asks the browsers, once at startup.
pub fn ask_through(asked: Weak<dyn ExtensionSignIns>) {
    *ASKED.lock().unwrap_or_else(PoisonError::into_inner) = Some(asked);
}

fn asked() -> Option<Arc<dyn ExtensionSignIns>> {
    ASKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()?
        .upgrade()
}

/// Whether a browser's sign-ins are asked of the extension: Dia's always, as nothing else reads them, and another
/// Chromium-based browser's once the extension is in it.
pub fn answers_for(browser: CookiesBrowser) -> bool {
    browser == CookiesBrowser::Dia
        || browser.is_chromium_family() && asked().is_some_and(|asked| asked.has_extension(browser))
}

/// Whether the browser can be asked now. A download or a check that needs it waits otherwise.
pub fn is_open(browser: CookiesBrowser) -> bool {
    asked().is_some_and(|asked| asked.is_open(browser))
}

/// The sign-in for `link`'s site in `browser`: in the profile signed in to it, or the first with cookies of it.
fn sign_in(browser: CookiesBrowser, link: &str) -> Option<Vec<SiteCookie>> {
    let domains = sites::sign_in_domains(link);
    let mut profiles: Vec<Vec<SiteCookie>> = asked()?
        .cookies(browser, &domains)
        .into_iter()
        .filter(|cookies| !cookies.is_empty())
        .collect();
    let signed_in = profiles
        .iter()
        .position(|cookies| is_signed_in(link, cookies.iter().map(|c| (&*c.domain, &*c.name))));
    (!profiles.is_empty()).then(|| profiles.swap_remove(signed_in.unwrap_or(0)))
}

/// Whether cookies, by domain and name, mean signed in to `link`'s site: as its known sign-in ones say, or that there
/// are any for a site Tsundoku doesn't know those of.
pub fn is_signed_in<'a>(link: &str, cookies: impl Iterator<Item = (&'a str, &'a str)>) -> bool {
    let uses: Vec<CookieUse> = cookies
        .map(|(host, name)| CookieUse {
            host: host.to_owned(),
            name: name.to_owned(),
            last_used: 0,
            context_id: None,
        })
        .collect();
    match sites::sign_in_site(link) {
        Some(site) => browsers::signed_in_since(&uses, site).is_some(),
        None => !uses.is_empty(),
    }
}

/// Whether `browser` is signed in to `link`'s site.
pub(crate) fn has_sign_in(browser: CookiesBrowser, link: &str) -> bool {
    sign_in(browser, link)
        .is_some_and(|cookies| is_signed_in(link, cookies.iter().map(|c| (&*c.domain, &*c.name))))
}

/// The sign-in for `link`'s site as the tools read it, or `None` when the browser has none or isn't open.
pub(crate) fn auth_for(browser: CookiesBrowser, link: &str) -> Option<CookieAuth> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    site_accounts::temp_jar(&sign_in(browser, link)?, now).map(CookieAuth::NetscapeFile)
}
