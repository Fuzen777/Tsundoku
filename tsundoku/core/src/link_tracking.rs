//! Tracking parameters dropped from every link added (`metadata::normalize_link` calls `without_tracking`): the parts
//! of a link's query that only say where it was shared or clicked from (`utm_source=newsletter`, `fbclid=…`), never
//! what it leads to. Only a known list goes: any other parameter stays, so a signed link (`X-Amz-Signature`,
//! `Expires`, `Key-Pair-Id`, `resourcekey`) or a site's own (`v`, `list`, `t`) is kept byte for byte.

use reqwest::Url;

use crate::sites;

/// Tracking parameters on any site: ad and newsletter click IDs, analytics' hand-over IDs.
const ANYWHERE: &[&str] = &[
    // Facebook, Google Ads, Microsoft Ads, Yandex, Twitter, TikTok ads.
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "yclid",
    "twclid",
    "ttclid",
    // Mailchimp.
    "mc_cid",
    "mc_eid",
    // Instagram's share links.
    "igsh",
    "igshid",
    // Google Analytics' cross-site hand-over.
    "_ga",
    "_gl",
    // HubSpot, Marketo, Omeda, Vero newsletters.
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "oly_anon_id",
    "oly_enc_id",
    "vero_id",
];

/// Tracking parameters on some sites only, where they mean nothing else.
const ON_SITES: &[(&[&str], &[&str])] = &[
    // The share sheet's ID and where the share came from.
    (&["youtube.com", "youtu.be", "open.spotify.com"], &["si"]),
    (&["youtube.com", "youtu.be"], &["feature"]),
    (&["twitter.com", "x.com"], &["ref_src", "ref_url", "s"]),
    (
        &["tiktok.com"],
        &[
            "_t",
            "_r",
            "is_from_webapp",
            "sender_device",
            "sender_web_id",
            "is_copy_url",
        ],
    ),
    (&["reddit.com"], &["share_id", "rdt"]),
];

/// `link` without its tracking parameters, the others in their order, its fragment kept, and no `?` left when none
/// stays. `link` unchanged when it has none.
pub fn without_tracking(link: &str) -> String {
    let (before_fragment, fragment) = link.split_at(link.find('#').unwrap_or(link.len()));
    let Some(question) = before_fragment.find('?') else {
        return link.to_owned();
    };
    let (address, query) = (
        &before_fragment[..question],
        &before_fragment[question + 1..],
    );
    let host = Url::parse(address)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default();
    let parts: Vec<&str> = query.split('&').collect();
    let kept: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|part| !tracks(part, &host, address))
        .collect();
    if kept.len() == parts.len() {
        return link.to_owned();
    }
    let kept: Vec<&str> = kept.into_iter().filter(|part| !part.is_empty()).collect();
    if kept.is_empty() {
        format!("{address}{fragment}")
    } else {
        format!("{address}?{}{fragment}", kept.join("&"))
    }
}

/// Whether a query's part (`key=value`) only tracks, on `host`, for the link `address` (without its query).
fn tracks(part: &str, host: &str, address: &str) -> bool {
    let (key, value) = part.split_once('=').unwrap_or((part, ""));
    let key = key.to_ascii_lowercase();
    if key.is_empty() {
        return false;
    }
    if key.starts_with("utm_") || ANYWHERE.contains(&key.as_str()) {
        return true;
    }
    if ON_SITES.iter().any(|(domains, keys)| {
        keys.contains(&key.as_str()) && domains.iter().any(|domain| sites::on_domain(host, domain))
    }) {
        return true;
    }
    // Patreon's newsletters repeat the post's ID, already in its address.
    key == "post_id" && crate::patreon::post_id(address).is_some_and(|id| id == value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_every_listed_parameter() {
        for key in ANYWHERE
            .iter()
            .chain(["utm_source", "utm_medium", "UTM_Campaign", "utm_whatever"].iter())
        {
            assert_eq!(
                without_tracking(&format!("https://example.com/a?{key}=1")),
                "https://example.com/a",
                "{key}"
            );
        }
    }

    #[test]
    fn keeps_the_others_in_their_order_and_the_fragment() {
        assert_eq!(
            without_tracking(
                "https://www.youtube.com/watch?v=jNQXAC9IVRw&si=abc&list=PL1&t=42&feature=shared#c"
            ),
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL1&t=42#c"
        );
        assert_eq!(
            without_tracking("https://youtu.be/jNQXAC9IVRw?si=abc"),
            "https://youtu.be/jNQXAC9IVRw"
        );
        assert_eq!(
            without_tracking("https://example.com/a?id=7&utm_source=x&page=2"),
            "https://example.com/a?id=7&page=2"
        );
        assert_eq!(
            without_tracking("https://example.com/a?utm_source=x#top"),
            "https://example.com/a#top"
        );
    }

    #[test]
    fn drops_site_parameters_only_on_their_site() {
        assert_eq!(
            without_tracking("https://x.com/user/status/1?s=20&ref_src=twsrc"),
            "https://x.com/user/status/1"
        );
        assert_eq!(
            without_tracking("https://example.com/a?si=1&s=2"),
            "https://example.com/a?si=1&s=2"
        );
        assert_eq!(
            without_tracking("https://open.spotify.com/track/1?si=abc"),
            "https://open.spotify.com/track/1"
        );
    }

    #[test]
    fn cleans_a_patreon_newsletter_link() {
        assert_eq!(
            without_tracking(
                "https://www.patreon.com/MumiHime/posts/your-pole-cat-gf-176478641?utm_campaign=free_member_locked_newsletter&utm_source=post_link&post_id=176478641&utm_id=15fee7a2-a19d-4db3-9026-3c3663da6925&utm_medium=email"
            ),
            "https://www.patreon.com/MumiHime/posts/your-pole-cat-gf-176478641"
        );
        assert_eq!(
            without_tracking(
                "https://www.patreon.com/MumiHime/posts/crazy-scientist-176721590?post_id=176721590"
            ),
            "https://www.patreon.com/MumiHime/posts/crazy-scientist-176721590"
        );
        // Another post's ID, or on another site, means something.
        assert_eq!(
            without_tracking("https://www.patreon.com/posts/a-1?post_id=2"),
            "https://www.patreon.com/posts/a-1?post_id=2"
        );
        assert_eq!(
            without_tracking("https://example.com/posts/a-1?post_id=1"),
            "https://example.com/posts/a-1?post_id=1"
        );
    }

    #[test]
    fn leaves_signed_and_unknown_links_untouched() {
        for link in [
            "https://bucket.s3.amazonaws.com/f.zip?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Credential=a%2Fb&X-Amz-Date=20261210T000000Z&X-Amz-Expires=3600&X-Amz-SignedHeaders=host&X-Amz-Signature=abc123",
            "https://d1.cloudfront.net/v.mp4?Expires=1796000000&Signature=a~b_c-&Key-Pair-Id=APKA123",
            "https://drive.google.com/file/d/1abc/view?usp=sharing&resourcekey=0-xyz",
            "https://example.com/a?b=1&&c&=d",
            "https://example.com/a?",
            "https://example.com/a",
        ] {
            assert_eq!(without_tracking(link), link);
        }
    }
}
