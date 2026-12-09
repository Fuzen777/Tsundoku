//! Where the links in text added to Tsundoku go: web links to the preview card or Pending (`pending`), magnet links to
//! Torrents (`torrents`). Every way of adding text (Paste Link, a typed or dropped link, Ctrl+V, the clipboard watcher
//! and its shortcut, a dropped file of links) sorts it here, so none of them tells the two apart itself.

use serde::Serialize;
use ts_rs::TS;

use crate::pending;
use crate::torrents::links::magnets_in;

/// The links found in text, sorted by where they go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FoundLinks {
    /// Web links, for the preview card (one) or Pending (several).
    pub links: Vec<String>,
    /// Magnet links, for Torrents.
    pub magnets: Vec<String>,
}

impl FoundLinks {
    pub fn is_empty(&self) -> bool {
        self.links.is_empty() && self.magnets.is_empty()
    }
}

/// The links in typed or dropped text, which the person sees: web links as `pending::links_in` takes them (with or
/// without "https://"), and magnet links.
pub fn found_in_text(text: &str) -> FoundLinks {
    FoundLinks {
        links: pending::links_in(text),
        magnets: magnets_in(text),
    }
}

/// The links in text taken off the clipboard without anyone reading it first: web links as
/// `pending::links_in_copy` takes them, and magnet links, which are always written out.
pub fn found_in_copy(text: &str) -> FoundLinks {
    FoundLinks {
        links: pending::links_in_copy(text),
        magnets: magnets_in(text),
    }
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
}
