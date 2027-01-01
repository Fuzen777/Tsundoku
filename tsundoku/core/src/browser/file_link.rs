//! The link a browser file was taken from, as the history keeps it: enough to know the link again on its page, never
//! what its query holds, which may be private (a token, a signature).

use sha2::{Digest, Sha256};

use super::url_status::{normalize_canonical_url, normalize_exact_url};
use crate::file_types;
use crate::hosts::percent_decode;
use crate::torrents::links::hex;

/// A link to a file, as it's kept and looked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLink {
    /// The whole link's SHA-256, which gives nothing of it away.
    pub fingerprint: String,
    /// The link without its query, when it names the file by itself ("…/Brushes.zip"): the query may change from one
    /// visit to the next. `None` when only the query may tell the file ("…/attachment?id=5").
    pub address: Option<String>,
}

impl FileLink {
    /// `None` for what isn't a web address.
    pub fn of(link: &str) -> Option<Self> {
        let whole = normalize_exact_url(link)?;
        Some(Self {
            fingerprint: hex(&Sha256::digest(whole.as_bytes())),
            address: normalize_canonical_url(link).filter(|address| names_a_file(address)),
        })
    }
}

/// Whether an address without a query ends with a file's name, of a type Tsundoku knows.
fn names_a_file(address: &str) -> bool {
    let types = file_types::defaults();
    let name = percent_decode(address.rsplit('/').next().unwrap_or_default());
    file_types::type_of_file(types, &name) != file_types::OTHER
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(link: &str) -> Option<String> {
        FileLink::of(link).unwrap().address
    }

    #[test]
    fn keeps_nothing_of_a_links_query() {
        let link = FileLink::of("http://www.example.com/files/Brushes%20v2.zip?token=secret#top");
        let link = link.unwrap();
        assert_eq!(
            link.address.as_deref(),
            Some("https://example.com/files/Brushes%20v2.zip")
        );
        assert_eq!(link.fingerprint.len(), 64);
        assert!(!format!("{link:?}").contains("secret"));
        assert_eq!(FileLink::of("magnet:?xt=urn:btih:abc"), None);
    }

    #[test]
    fn a_query_that_tells_the_file_tells_the_link() {
        for link in [
            "https://example.com/attachment?id=5",
            "https://example.com/download.php?id=5",
            "https://example.com/get/v1.2?id=5",
        ] {
            assert_eq!(address(link), None, "{link}");
            assert_ne!(
                FileLink::of(link),
                FileLink::of(&link.replace("id=5", "id=6")),
                "{link}"
            );
        }
        assert_eq!(
            FileLink::of("https://example.com/attachment?id=5"),
            FileLink::of("http://www.example.com/attachment?id=5#comments"),
            "the same link, written otherwise"
        );
    }
}
