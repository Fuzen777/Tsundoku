//! Files' names as a person's own browser shows them. A file's page behind a check only a person can pass
//! (`window_sites`) never tells Tsundoku the file's name, but its tab does once the person has the page open:
//! Tsundoku's extension sends the titles of those tabs (`browser-extension/filePages.js`), and nothing else of them.
//! They are kept in memory only, for the links read later.
//!
//! Another host whose pages hide their files' names only needs its domains in that list, and a link its `window_link`
//! knows.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use super::{Host, safe_name};
use crate::file_types;
use crate::metadata::VideoInfo;
use crate::sync::lock;

/// How many names are kept: the latest pages opened.
const MOST_KEPT: usize = 200;
/// What sites put between a file's name and their own in a page's title.
const SEPARATORS: [&str; 7] = [" - ", " | ", " – ", " — ", " · ", " • ", " :: "];

/// A file of a host, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedFile {
    pub host: Host,
    /// The host's ID for it, as in `Share::id`.
    pub id: String,
    pub name: String,
}

impl NamedFile {
    /// Whether `video` is this file, still named after its link.
    pub(crate) fn names(&self, video: &VideoInfo) -> bool {
        video.site == self.host.site()
            && video.video_id == self.id
            && super::windowed::is_named_after_link(video)
    }
}

static NAMES: Mutex<VecDeque<NamedFile>> = Mutex::new(VecDeque::new());

/// Keeps the name a file's page at `address` has in its tab's `title`. `None` when the page isn't a file's, when its
/// title doesn't name the file (the check's own page) or when it's known already.
pub fn learn(address: &str, title: &str) -> Option<NamedFile> {
    let host = Host::of(address)?;
    let id = host.window_link(address)?.id;
    let name = name_in(title, host)?;
    let mut names = lock(&NAMES);
    if let Some(at) = names
        .iter()
        .position(|known| known.host == host && known.id == id)
    {
        if names[at].name == name {
            return None;
        }
        names.remove(at);
    }
    let named = NamedFile { host, id, name };
    names.push_back(named.clone());
    if names.len() > MOST_KEPT {
        names.pop_front();
    }
    Some(named)
}

/// The name of the host's file with this ID, when a browser showed it.
pub(super) fn name_of(host: Host, id: &str) -> Option<String> {
    lock(&NAMES)
        .iter()
        .find(|known| known.host == host && known.id == id)
        .map(|known| known.name.clone())
}

/// The file's name in a page's title, without the site's own before or after it: what's left ends as a file's name
/// does, which a page that says something else doesn't.
fn name_in(title: &str, host: Host) -> Option<String> {
    let mut name = title.trim();
    for separator in SEPARATORS {
        if let Some((before, after)) = name.rsplit_once(separator)
            && names_site(after, host)
        {
            name = before.trim();
        }
        if let Some((before, after)) = name.split_once(separator)
            && names_site(before, host)
        {
            name = after.trim();
        }
    }
    (!names_site(name, host) && ends_as_a_file(name)).then(|| safe_name(name))
}

fn names_site(text: &str, host: Host) -> bool {
    let text = text.trim();
    text.eq_ignore_ascii_case(host.name())
        || host
            .domains()
            .iter()
            .any(|domain| text.eq_ignore_ascii_case(domain))
}

/// Whether a name has an extension: one Tsundoku knows, or a short word with a letter in it ("v1.2" has none).
fn ends_as_a_file(name: &str) -> bool {
    if file_types::type_of_file(file_types::defaults(), name) != file_types::OTHER {
        return true;
    }
    Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.len() <= 10
                && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
                && extension.bytes().any(|byte| byte.is_ascii_alphabetic())
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::windowed;

    #[test]
    fn a_tabs_title_names_its_file_once_the_check_is_passed() {
        let page = "https://buzzheavier.com/names0tabtitle";
        for title in [
            "",
            "Just a moment...",
            "Attention Required! | Cloudflare",
            "Buzzheavier",
            "buzzheavier.com",
            "Are you a human?",
            "names0tabtitle",
            "Release v1.2",
        ] {
            assert_eq!(learn(page, title), None, "{title}");
        }
        let host = Host::of(page).unwrap();
        assert_eq!(
            windowed::share(host, page).title,
            "buzzheavier.com/names0tabtitle"
        );

        let named = learn(page, "Texture Pack v2.zip - Buzzheavier").unwrap();
        assert_eq!(named.name, "Texture Pack v2.zip");
        assert_eq!(learn(page, "Texture Pack v2.zip"), None, "known already");
        // The link may be written otherwise than the page's address.
        let share = windowed::share(host, "https://buzzheavier.com/f/names0tabtitle");
        assert_eq!(share.title, "Texture Pack v2.zip");
        assert_eq!(share.id, "names0tabtitle");
        assert_eq!(
            learn(page, "Other.zip").map(|named| named.name).as_deref(),
            Some("Other.zip"),
            "the page's latest title"
        );
    }

    /// Buzzheavier's own titles are the file's name alone (seen on its site on 2027-01-01).
    #[test]
    fn a_bare_name_is_kept_whole_with_its_dots_and_hyphens() {
        let page = "https://buzzheavier.com/names0bare0title";
        let name = "garden-sampler.meadows.demo.evergreen.iso";
        assert_eq!(learn(page, name).unwrap().name, name);
        let share = windowed::share(Host::of(page).unwrap(), page);
        assert_eq!(share.title, name);
        assert_eq!(share.files[0].path.to_str(), Some(name));
    }

    #[test]
    fn leaves_out_the_sites_own_name_only() {
        let host = Host::of("https://workupload.com/file/Xk3mP9qR2tW").unwrap();
        let name = |title: &str| name_in(title, host);
        for title in [
            "Artist - Album | Disc 1.7z",
            "workupload | Artist - Album | Disc 1.7z",
            "Artist - Album | Disc 1.7z – workupload.com",
        ] {
            assert_eq!(name(title).as_deref(), Some("Artist - Album _ Disc 1.7z"));
        }
        assert_eq!(name("Mod.pak").as_deref(), Some("Mod.pak"));
        assert_eq!(name("Backup.7z.001").as_deref(), Some("Backup.7z.001"));
    }

    #[test]
    fn the_extension_sends_the_titles_of_the_same_sites() {
        let script = include_str!("../../../browser-extension/filePages.js");
        let (_, list) = script
            .split_once("export const FILE_PAGE_SITES = [")
            .unwrap();
        let sites: Vec<&str> = list
            .split_once(']')
            .unwrap()
            .0
            .split(',')
            .map(|site| site.trim().trim_matches('\''))
            .collect();
        let domains: Vec<&str> = Host::all()
            .filter(|host| matches!(host, Host::Window(_)))
            .flat_map(Host::domains)
            .copied()
            .collect();
        assert_eq!(sites, domains);
    }

    #[test]
    fn only_a_known_sites_file_page_is_read() {
        for page in [
            "https://buzzheavier.com/",
            "https://buzzheavier.com/help",
            "https://example.com/names0elsewhere",
            "https://mega.nz/file/names0elsewhere",
        ] {
            assert_eq!(learn(page, "Pack.zip"), None, "{page}");
        }
    }
}
