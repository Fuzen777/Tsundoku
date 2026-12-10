//! Where the links in text added to Tsundoku go: web links to the preview card or Pending (`pending`), magnet links to
//! Torrents (`torrents`), and web links to .torrent files to be fetched first (`torrents::web_links`): those that are
//! torrents go to Torrents, the others on as web links. Every way of adding text (Paste Link, a typed or dropped link,
//! Ctrl+V, the clipboard watcher and its shortcut, a page a browser sent, a dropped file of links) sorts it here, so
//! none of them tells them apart itself.

use serde::Serialize;
use ts_rs::TS;

use crate::pending;
use crate::torrents::links::magnets_in;
use crate::torrents::web_links::is_torrent_link;

/// The links found in text, sorted by where they go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FoundLinks {
    /// Web links, for the preview card (one) or Pending (several).
    pub links: Vec<String>,
    /// Magnet links, for Torrents.
    pub magnets: Vec<String>,
    /// Web links to .torrent files, which Tsundoku fetches: those that are torrents go to Torrents, the others on with
    /// `links`.
    pub torrent_files: Vec<String>,
}

impl FoundLinks {
    /// Web links and magnet links, with the web links to .torrent files set apart.
    pub fn sorted(links: Vec<String>, magnets: Vec<String>) -> Self {
        let (torrent_files, links) = links.into_iter().partition(|link| is_torrent_link(link));
        Self {
            links,
            magnets,
            torrent_files,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty() && self.magnets.is_empty() && self.torrent_files.is_empty()
    }
}

/// The links in typed or dropped text, which the person sees: web links as `pending::links_in` takes them (with or
/// without "https://"), and magnet links.
pub fn found_in_text(text: &str) -> FoundLinks {
    FoundLinks::sorted(pending::links_in(text), magnets_in(text))
}

/// The links in text taken off the clipboard without anyone reading it first: web links as
/// `pending::links_in_copy` takes them, and magnet links, which are always written out.
pub fn found_in_copy(text: &str) -> FoundLinks {
    FoundLinks::sorted(pending::links_in_copy(text), magnets_in(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAGNET: &str = "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d&dn=Ubuntu";

    #[test]
    fn sorts_web_links_from_magnet_links() {
        let text =
            format!("Video: https://youtu.be/jNQXAC9IVRw and the image {MAGNET} youtu.be/abc");
        assert_eq!(
            found_in_text(&text),
            FoundLinks {
                links: vec![
                    "https://youtu.be/jNQXAC9IVRw".to_owned(),
                    "https://youtu.be/abc".to_owned()
                ],
                magnets: vec![MAGNET.to_owned()],
                torrent_files: Vec::new(),
            }
        );
        assert_eq!(
            found_in_copy(&text).links,
            ["https://youtu.be/jNQXAC9IVRw"],
            "a copy's words without https:// aren't guessed at"
        );
        let lone = found_in_copy(MAGNET);
        assert!(lone.links.is_empty(), "a magnet link is no web link");
        assert_eq!(lone.magnets, [MAGNET]);
        assert!(found_in_copy("nothing here").is_empty());
    }

    #[test]
    fn sets_web_links_to_torrent_files_apart() {
        const FILE: &str =
            "https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-live-server-amd64.iso.torrent";
        let text =
            format!("{FILE} https://youtu.be/jNQXAC9IVRw https://example.com/get.php?f=a.torrent");
        let found = found_in_text(&text);
        assert_eq!(found.torrent_files, [FILE]);
        assert_eq!(
            found.links,
            [
                "https://youtu.be/jNQXAC9IVRw",
                "https://example.com/get.php?f=a.torrent"
            ],
            "a link that doesn't say so in its path stays a web link"
        );
        assert_eq!(found_in_copy(FILE).torrent_files, [FILE]);
        assert!(found_in_copy(FILE).links.is_empty());
        assert!(!found_in_copy(FILE).is_empty());
        assert_eq!(
            found_in_text("releases.ubuntu.com/a.torrent").torrent_files,
            ["https://releases.ubuntu.com/a.torrent"],
            "typed without https://, as any web link"
        );
    }
}
