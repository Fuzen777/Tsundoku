//! Magnet links, read without the engine: whether text is one, the torrent it names (its info hash), the name it gives
//! it and its trackers, and the magnet links in a pasted text.

/// What a magnet link says of its torrent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagnetLink {
    /// The v1 info hash (`urn:btih:`, 40 hex or 32 base32 characters), in lowercase hex.
    pub v1: Option<String>,
    /// The v2 info hash (`urn:btmh:1220…`, a SHA-256 multihash), as the SHA-256 alone, in lowercase hex.
    pub v2: Option<String>,
    /// The name it gives the torrent (`dn`), to show until the torrent's own is known.
    pub name: Option<String>,
    /// The trackers it names (`tr`), each once.
    pub trackers: Vec<String>,
}

impl MagnetLink {
    /// Reads a magnet link: `magnet:?` (in any case) naming a torrent by a v1 or a v2 info hash, or both (a hybrid
    /// torrent). Anything else is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if !text
            .get(..8)
            .is_some_and(|start| start.eq_ignore_ascii_case("magnet:?"))
        {
            return None;
        }
        // Read past the scheme in lowercase, so "MAGNET:?" reads as "magnet:?".
        let parsed = reqwest::Url::parse(&format!("magnet:?{}", &text[8..])).ok()?;
        let mut magnet = Self {
            v1: None,
            v2: None,
            name: None,
            trackers: Vec::new(),
        };
        for (key, value) in parsed.query_pairs() {
            let key = key.to_ascii_lowercase();
            // `xt.1`, `xt.2`… name the same torrent's other hashes.
            if key == "xt" || key.starts_with("xt.") {
                let value = value.trim().to_ascii_lowercase();
                if let Some(hash) = value.strip_prefix("urn:btih:") {
                    magnet.v1 = magnet.v1.or_else(|| v1_hash(hash));
                } else if let Some(hash) = value.strip_prefix("urn:btmh:") {
                    magnet.v2 = magnet.v2.or_else(|| v2_hash(hash));
                }
            } else if key == "dn" {
                let name = value.trim();
                if magnet.name.is_none() && !name.is_empty() {
                    magnet.name = Some(name.to_owned());
                }
            } else if key == "tr" || key.starts_with("tr.") {
                let tracker = value.trim().to_owned();
                if !tracker.is_empty() && !magnet.trackers.contains(&tracker) {
                    magnet.trackers.push(tracker);
                }
            }
        }
        (magnet.v1.is_some() || magnet.v2.is_some()).then_some(magnet)
    }

    /// The hash that tells this torrent apart, and its ID: the v1 one, else the v2 one.
    pub fn key(&self) -> &str {
        self.v1
            .as_deref()
            .or(self.v2.as_deref())
            .unwrap_or_default()
    }

    /// Written as a link, as libtorrent's `make_magnet_uri` writes one: its hashes (`urn:btih:` in hex, `urn:btmh:`
    /// as a SHA-256 multihash), its name and its trackers, those two escaped. `None` without a hash.
    pub fn written(&self) -> Option<String> {
        if self.v1.is_none() && self.v2.is_none() {
            return None;
        }
        let mut parts = Vec::new();
        if let Some(v1) = &self.v1 {
            parts.push(format!("xt=urn:btih:{v1}"));
        }
        if let Some(v2) = &self.v2 {
            parts.push(format!("xt=urn:btmh:1220{v2}"));
        }
        if let Some(name) = &self.name {
            parts.push(format!("dn={}", escaped(name)));
        }
        for tracker in &self.trackers {
            parts.push(format!("tr={}", escaped(tracker)));
        }
        Some(format!("magnet:?{}", parts.join("&")))
    }
}

/// Text as a link's query value: every byte but letters, digits and `-._~` percent-encoded, UTF-8's included.
fn escaped(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// Whether text is a magnet link naming a torrent.
pub fn is_magnet(text: &str) -> bool {
    MagnetLink::parse(text).is_some()
}

/// The magnet links in a text, in order, each torrent once, without the brackets, quotes and sentence's punctuation
/// around them, as `pending::links_in` finds web links: a pasted paragraph gives only its magnet links.
pub fn magnets_in(text: &str) -> Vec<String> {
    let mut found: Vec<(String, String)> = Vec::new();
    for word in text.split_whitespace() {
        let word = word
            .trim_start_matches(['<', '(', '[', '{', '"', '\''])
            .trim_end_matches(['>', ')', ']', '}', '"', '\'', ',', ';', '!', '.']);
        if let Some(magnet) = MagnetLink::parse(word)
            && !found.iter().any(|(key, _)| key == magnet.key())
        {
            found.push((magnet.key().to_owned(), word.to_owned()));
        }
    }
    found.into_iter().map(|(_, link)| link).collect()
}

/// A v1 hash as lowercase hex: 40 hex characters as they are, 32 base32 ones decoded.
fn v1_hash(hash: &str) -> Option<String> {
    match hash.len() {
        40 if hash.bytes().all(|byte| byte.is_ascii_hexdigit()) => Some(hash.to_owned()),
        32 => base32(hash).map(|bytes| hex(&bytes)),
        _ => None,
    }
}

/// A v2 hash: a SHA-256 multihash (`1220`, SHA-256's code and length, then 64 hex characters), kept as the SHA-256
/// alone, as engines and .torrent files give it.
fn v2_hash(hash: &str) -> Option<String> {
    hash.strip_prefix("1220")
        .filter(|sha256| sha256.len() == 64 && sha256.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_owned)
}

/// RFC 4648's base32 (A to Z, then 2 to 7), in any case, without padding: 32 characters give 20 bytes.
fn base32(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 5 / 8);
    let mut buffer: u64 = 0;
    let mut bits = 0;
    for character in text.bytes() {
        let value = match character.to_ascii_uppercase() {
            letter @ b'A'..=b'Z' => letter - b'A',
            digit @ b'2'..=b'7' => digit - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u64::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ubuntu 26.04.1's server image, the torrent tried for real.
    const UBUNTU: &str = "e4f19cf636409b72571766c2ae89c98fc21a109d";
    const V2: &str = "1220caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";
    /// The SHA-256 the multihash above carries.
    const V2_SHA256: &str = "caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e";

    #[test]
    fn a_torrent_is_written_as_a_link_that_reads_back_the_same() {
        let hybrid = MagnetLink {
            v1: Some(UBUNTU.to_owned()),
            v2: Some(V2_SHA256.to_owned()),
            name: Some("Holiday & Co: 日本 100%".to_owned()),
            trackers: vec![
                "udp://tracker.example.org:1337/announce".to_owned(),
                "https://tracker.example.com/announce?passkey=a&b=c".to_owned(),
            ],
        };
        let link = hybrid.written().unwrap();
        assert_eq!(
            link,
            format!(
                "magnet:?xt=urn:btih:{UBUNTU}&xt=urn:btmh:{V2}\
                 &dn=Holiday%20%26%20Co%3A%20%E6%97%A5%E6%9C%AC%20100%25\
                 &tr=udp%3A%2F%2Ftracker.example.org%3A1337%2Fannounce\
                 &tr=https%3A%2F%2Ftracker.example.com%2Fannounce%3Fpasskey%3Da%26b%3Dc"
            )
        );
        assert_eq!(MagnetLink::parse(&link), Some(hybrid));

        let v2_only = MagnetLink {
            v1: None,
            v2: Some(V2_SHA256.to_owned()),
            name: None,
            trackers: Vec::new(),
        };
        assert_eq!(
            v2_only.written().as_deref(),
            Some(format!("magnet:?xt=urn:btmh:{V2}").as_str())
        );
        assert_eq!(
            MagnetLink {
                v2: None,
                ..v2_only
            }
            .written(),
            None
        );
    }

    #[test]
    fn reads_a_v1_hash_in_hex_or_base32() {
        let hex_link = format!("magnet:?xt=urn:btih:{}", UBUNTU.to_ascii_uppercase());
        assert_eq!(
            MagnetLink::parse(&hex_link).unwrap().v1.as_deref(),
            Some(UBUNTU)
        );
        let base32_link = "magnet:?xt=urn:btih:4TYZZ5RWICNXEVYXM3BK5COJR7BBUEE5";
        let magnet = MagnetLink::parse(base32_link).unwrap();
        assert_eq!(magnet.v1.as_deref(), Some(UBUNTU), "kept as lowercase hex");
        assert_eq!(magnet.key(), UBUNTU);
        assert_eq!(
            MagnetLink::parse(&base32_link.to_ascii_lowercase())
                .unwrap()
                .v1
                .as_deref(),
            Some(UBUNTU)
        );
        assert!(MAGNET_CASES_REFUSED.iter().all(|text| !is_magnet(text)));
    }

    /// Text that names no torrent.
    const MAGNET_CASES_REFUSED: &[&str] = &[
        "magnet:?dn=No+Hash",
        "magnet:?xt=urn:btih:e4f19cf636",
        "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109z",
        "magnet:?xt=urn:sha1:4TYZZ5RWICNXEVYXM3BK5COJR7BBUEE5",
        "e4f19cf636409b72571766c2ae89c98fc21a109d",
        "https://example.com/?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d",
        "",
    ];

    #[test]
    fn reads_a_hybrid_and_a_v2_only_link() {
        let hybrid = format!("magnet:?xt=urn:btih:{UBUNTU}&xt=urn:btmh:{V2}&dn=Hybrid");
        let magnet = MagnetLink::parse(&hybrid).unwrap();
        assert_eq!(magnet.v1.as_deref(), Some(UBUNTU));
        assert_eq!(
            magnet.v2.as_deref(),
            Some(V2_SHA256),
            "both hashes are kept"
        );
        assert_eq!(magnet.key(), UBUNTU, "known by its v1 hash");
        let numbered = format!("magnet:?xt.1=urn:btmh:{V2}&xt.2=urn:btih:{UBUNTU}");
        assert_eq!(MagnetLink::parse(&numbered).unwrap().key(), UBUNTU);

        let v2_only = MagnetLink::parse(&format!("MAGNET:?xt=urn:btmh:{V2}")).unwrap();
        assert_eq!(v2_only.v1, None);
        assert_eq!(v2_only.key(), V2_SHA256);
        assert!(
            !is_magnet(
                "magnet:?xt=urn:btmh:1114caf1e1c30e81cb361b9ee167c4aa64228a7fa4fa9f6105232b28ad099f3a302e"
            ),
            "only SHA-256 multihashes name a v2 torrent"
        );
    }

    #[test]
    fn reads_the_name_with_its_escapes_and_every_tracker() {
        let link = format!(
            "magnet:?xt=urn:btih:{UBUNTU}&dn=Big+Buck+Bunny%20%28HD%29%20%26%20more%20%E7%A9%8D&tr=udp%3A%2F%2Ftracker.example.org%3A1337\
             &tr=https%3A%2F%2Ftorrent.ubuntu.com%2Fannounce&tr=udp%3A%2F%2Ftracker.example.org%3A1337"
        );
        let magnet = MagnetLink::parse(&link).unwrap();
        assert_eq!(
            magnet.name.as_deref(),
            Some("Big Buck Bunny (HD) & more 積")
        );
        assert_eq!(
            magnet.trackers,
            [
                "udp://tracker.example.org:1337",
                "https://torrent.ubuntu.com/announce"
            ]
        );
        let unnamed = MagnetLink::parse(&format!("magnet:?xt=urn:btih:{UBUNTU}&dn=+")).unwrap();
        assert_eq!(unnamed.name, None);
    }

    #[test]
    fn finds_the_magnet_links_in_a_pasted_paragraph() {
        let first = format!("magnet:?xt=urn:btih:{UBUNTU}&dn=Ubuntu");
        let second = format!("magnet:?xt=urn:btmh:{V2}");
        let text = format!(
            "Here: ({first}), and the same torrent again <magnet:?xt=urn:btih:4TYZZ5RWICNXEVYXM3BK5COJR7BBUEE5>.\n\
             Also \"{second}\". Not https://example.com/file.torrent nor magnet:?dn=Nothing."
        );
        assert_eq!(magnets_in(&text), [first, second]);
        assert!(magnets_in("just words").is_empty());
    }
}
