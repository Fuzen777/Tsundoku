//! Which tool reads a link first. gallery-dl goes first for sites that are mostly images, where yt-dlp finds no
//! video in a photo post; yt-dlp goes first everywhere else. Either way, the preview falls back to the other tool
//! when the first can't handle the link, so this list only decides the order.

/// Sites whose posts are mostly images, by domain. A link to one of these or a subdomain of it goes to gallery-dl
/// first.
const IMAGE_SITES: [&str; 15] = [
    "instagram.com",
    "x.com",
    "twitter.com",
    "bsky.app",
    "pixiv.net",
    "deviantart.com",
    "artstation.com",
    "tumblr.com",
    "imgur.com",
    "flickr.com",
    "pinterest.com",
    "danbooru.donmai.us",
    "gelbooru.com",
    "e621.net",
    "wallhaven.cc",
];

/// Sites that limit how fast an account reads them: a post's files can be downloaded with a pause between them, and
/// their links in Pending read with a pause between them too (`DownloadSettings::pause_for`). Instagram always is,
/// the others when Settings → Pacing gives them a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PacedSite {
    Instagram,
    X,
    Pixiv,
    Tumblr,
    Fanbox,
}

impl PacedSite {
    const ALL: [Self; 5] = [
        Self::Instagram,
        Self::X,
        Self::Pixiv,
        Self::Tumblr,
        Self::Fanbox,
    ];

    /// The site's domains: its links, and their subdomains.
    fn domains(self) -> &'static [&'static str] {
        match self {
            Self::Instagram => &["instagram.com"],
            Self::X => &["x.com", "twitter.com"],
            Self::Pixiv => &["pixiv.net"],
            Self::Tumblr => &["tumblr.com"],
            Self::Fanbox => &["fanbox.cc"],
        }
    }
}

/// A site where an account changes what can be read, and the cookies that show a browser is signed in to it.
#[derive(Debug, PartialEq, Eq)]
pub struct SignInSite {
    /// The name shown to the user.
    pub name: &'static str,
    /// The site's domains: its links, and the hosts its cookies are set for.
    pub domains: &'static [&'static str],
    /// The site's name in yt-dlp's and gallery-dl's lists of supported sites, in lowercase.
    pub extractor: &'static str,
    /// Cookies that only exist while signed in. Only their names are ever read, never their values.
    pub cookies: &'static [&'static str],
}

/// Sites whose sign-in Tsundoku can tell from a browser's cookies.
pub const SIGN_IN_SITES: [SignInSite; 10] = [
    SignInSite {
        name: "Instagram",
        domains: &["instagram.com"],
        extractor: "instagram",
        cookies: &["sessionid"],
    },
    SignInSite {
        name: "X",
        domains: &["x.com", "twitter.com"],
        extractor: "twitter",
        cookies: &["auth_token"],
    },
    SignInSite {
        name: "YouTube",
        domains: &["youtube.com", "youtu.be"],
        extractor: "youtube",
        cookies: &["LOGIN_INFO"],
    },
    SignInSite {
        name: "TikTok",
        domains: &["tiktok.com"],
        extractor: "tiktok",
        cookies: &["sessionid"],
    },
    SignInSite {
        name: "Reddit",
        domains: &["reddit.com"],
        extractor: "reddit",
        cookies: &["reddit_session"],
    },
    SignInSite {
        name: "Facebook",
        domains: &["facebook.com"],
        extractor: "facebook",
        cookies: &["c_user"],
    },
    SignInSite {
        name: "Twitch",
        domains: &["twitch.tv"],
        extractor: "twitch",
        cookies: &["auth-token"],
    },
    SignInSite {
        name: "Niconico",
        domains: &["nicovideo.jp"],
        extractor: "niconico",
        cookies: &["user_session"],
    },
    SignInSite {
        name: "Bilibili",
        domains: &["bilibili.com"],
        extractor: "bilibili",
        cookies: &["SESSDATA"],
    },
    // A post's video or audio for a creator's members opens with the account's membership, through yt-dlp (`patreon`).
    SignInSite {
        name: "Patreon",
        domains: &["patreon.com"],
        extractor: "patreon",
        cookies: &["session_id"],
    },
];

/// Whether gallery-dl should read `link` first. `link` must come from `metadata::normalize_link`.
pub fn prefers_images(link: &str) -> bool {
    let Some(host) = host(link) else {
        return false;
    };
    IMAGE_SITES.iter().any(|site| on_domain(&host, site))
}

/// The site `link` is on, if it's one that may be paced (`PacedSite`).
pub fn paced_site(link: &str) -> Option<PacedSite> {
    let host = host(link)?;
    PacedSite::ALL
        .into_iter()
        .find(|site| site.domains().iter().any(|domain| on_domain(&host, domain)))
}

/// The sign-in site `link` belongs to, if any.
pub fn sign_in_site(link: &str) -> Option<&'static SignInSite> {
    let host = host(link)?;
    SIGN_IN_SITES
        .iter()
        .find(|site| site.domains.iter().any(|domain| on_domain(&host, domain)))
}

/// A site as far as its limits go (`site_limits`): what a "too many requests" from one of its links holds back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// The same for every domain the site goes by: "x.com" for a twitter.com link too.
    pub key: String,
    /// What the user knows it by: "Instagram", "MEGA", or its domain ("vimeo.com").
    pub name: String,
}

/// The site `link` belongs to: a sign-in site or a file host by its name, any other by its domain's last two labels
/// ("player.vimeo.com" → "vimeo.com"). `link` must come from `metadata::normalize_link`.
pub fn site_of(link: &str) -> Option<Site> {
    if let Some(site) = sign_in_site(link) {
        return Some(Site {
            key: site.domains[0].to_owned(),
            name: site.name.to_owned(),
        });
    }
    if let Some(host) = crate::hosts::Host::of(link) {
        return Some(Site {
            key: host.site().to_owned(),
            name: host.name().to_owned(),
        });
    }
    let domain = cookie_domains(link).pop()?;
    (!domain.is_empty()).then(|| Site {
        key: domain.clone(),
        name: domain,
    })
}

/// Whether `host` is `domain` or one of its subdomains. A cookie host's leading dot is ignored.
pub fn on_domain(host: &str, domain: &str) -> bool {
    let host = host.strip_prefix('.').unwrap_or(host);
    host.eq_ignore_ascii_case(domain)
        || host.len() > domain.len()
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.'
            && host[host.len() - domain.len()..].eq_ignore_ascii_case(domain)
}

/// The domains whose cookies count for `link`: the sign-in site's domains, or else the host's last two labels
/// ("www.example.com" → "example.com").
pub(crate) fn cookie_domains(link: &str) -> Vec<String> {
    if let Some(site) = sign_in_site(link) {
        return site
            .domains
            .iter()
            .map(|domain| (*domain).to_owned())
            .collect();
    }
    let Some(host) = host(link) else {
        return Vec::new();
    };
    let labels: Vec<&str> = host.split('.').collect();
    let start = labels.len().saturating_sub(2);
    vec![labels[start..].join(".")]
}

/// The domains whose cookies are a sign-in to `link`'s site, for a browser asked for them (`extension_sign_ins`): the
/// sign-in site's, or else the host's registrable one ("www.example.co.uk" → "example.co.uk"), never a whole suffix.
pub(crate) fn sign_in_domains(link: &str) -> Vec<String> {
    match sign_in_site(link) {
        Some(site) => site
            .domains
            .iter()
            .map(|domain| (*domain).to_owned())
            .collect(),
        None => host(link)
            .map(|host| registrable_and_stem(&host).0)
            .into_iter()
            .collect(),
    }
}

/// A site resolved to its canonical History identity (`key`) and bare display label (`stem`, `TSUN-091`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalSite {
    /// Canonical lowercase key used for History grouping, filtering, and tie-breaking
    /// (`"pixiv.net"`, `"youtube.com"`, `"x.com"`, `"bbc.co.uk"`, `"torrent"`).
    pub key: String,
    /// Bare display label shown unless multiple distinct canonical domains share it
    /// (`"pixiv"`, `"youtube"`, `"x"`, `"bbc"`, `"Torrent"`).
    pub stem: String,
}

/// Normalizes raw History `(site, site_name, url)` into a canonical site key and collision-eligible bare stem.
/// Collapses subdomains to their registrable domain (with common two-part public suffixes) and unifies known
/// CDN/short-domain/extractor aliases while keeping distinct domains (e.g. `foo.com` vs `foo.org`) separate.
pub fn canonical_site(site: &str, site_name: &str, url: &str) -> CanonicalSite {
    if site.trim().eq_ignore_ascii_case("torrent")
        || site_name.trim().eq_ignore_ascii_case("torrent")
    {
        return CanonicalSite {
            key: "torrent".to_owned(),
            stem: "Torrent".to_owned(),
        };
    }

    for candidate in [
        normalize_site_token(site_name),
        normalize_site_token(site),
        normalize_site_token(url),
    ]
    .into_iter()
    .flatten()
    {
        if let Some(resolved) = resolve_domain_or_alias(&candidate) {
            return resolved;
        }
    }

    let fallback = normalize_site_token(site)
        .or_else(|| normalize_site_token(site_name))
        .unwrap_or_default();
    CanonicalSite {
        key: fallback.clone(),
        stem: fallback,
    }
}

/// Canonicalizes a filter input (`HistoryQuery::site`) into the canonical `canonical_site` key.
pub fn canonical_site_key(site: &str) -> String {
    canonical_site(site, site, "").key
}

fn normalize_site_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let after_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
    let authority = after_scheme.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() {
        return None;
    }
    let host_and_port = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let cleaned = if let Some(bracketed) = host_and_port.strip_prefix('[') {
        bracketed.split(']').next().unwrap_or(bracketed)
    } else if let Some((host_part, maybe_port)) = host_and_port.rsplit_once(':') {
        if !host_part.contains(':') && maybe_port.chars().all(|ch| ch.is_ascii_digit()) {
            host_part
        } else {
            host_and_port
        }
    } else {
        host_and_port
    };
    let host = cleaned.trim_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

fn resolve_domain_or_alias(token: &str) -> Option<CanonicalSite> {
    if let Some(aliased) = alias_domain(token) {
        let (_, stem) = registrable_and_stem(aliased);
        return Some(CanonicalSite {
            key: aliased.to_owned(),
            stem,
        });
    }
    if !token.contains('.') {
        let base = token.split(':').next().unwrap_or(token);
        if let Some(aliased) = alias_domain(base) {
            let (_, stem) = registrable_and_stem(aliased);
            return Some(CanonicalSite {
                key: aliased.to_owned(),
                stem,
            });
        }
        return None;
    }
    let (registrable, stem) = registrable_and_stem(token);
    if let Some(aliased) = alias_domain(&registrable) {
        let (_, alias_stem) = registrable_and_stem(aliased);
        return Some(CanonicalSite {
            key: aliased.to_owned(),
            stem: alias_stem,
        });
    }
    Some(CanonicalSite {
        key: registrable,
        stem,
    })
}

fn alias_domain(token: &str) -> Option<&'static str> {
    Some(match token {
        "pixiv" | "pixiv.net" | "pximg.net" | "pixiv.me" => "pixiv.net",
        "youtube" | "youtube.com" | "youtu.be" | "ytimg.com" | "googlevideo.com" => "youtube.com",
        "x" | "twitter" | "x.com" | "twitter.com" | "twimg.com" | "t.co" => "x.com",
        "instagram" | "instagram.com" | "cdninstagram.com" | "instagr.am" => "instagram.com",
        "reddit" | "reddit.com" | "redd.it" | "redditmedia.com" | "redditstatic.com" => {
            "reddit.com"
        }
        "twitch" | "twitch.tv" | "ttvnw.net" => "twitch.tv",
        "tiktok" | "tiktok.com" | "tiktokcdn.com" | "tiktokv.com" => "tiktok.com",
        "vimeo" | "vimeo.com" | "vimeocdn.com" => "vimeo.com",
        "soundcloud" | "soundcloud.com" | "sndcdn.com" => "soundcloud.com",
        "github" | "github.com" | "githubusercontent.com" => "github.com",
        "patreon" | "patreon.com" | "patreonusercontent.com" => "patreon.com",
        "fanbox" | "fanbox.cc" => "fanbox.cc",
        "tumblr" | "tumblr.com" => "tumblr.com",
        "bilibili" | "bilibili.com" | "b23.tv" | "hdslb.com" => "bilibili.com",
        "niconico" | "nicovideo" | "nicovideo.jp" | "nico.ms" => "nicovideo.jp",
        "facebook" | "facebook.com" | "fb.watch" | "fbcdn.net" => "facebook.com",
        "bluesky" | "bsky" | "bsky.app" | "bsky.network" => "bsky.app",
        "deviantart" | "deviantart.com" => "deviantart.com",
        "artstation" | "artstation.com" => "artstation.com",
        "imgur" | "imgur.com" => "imgur.com",
        "flickr" | "flickr.com" | "flic.kr" | "staticflickr.com" => "flickr.com",
        "pinterest" | "pinterest.com" | "pin.it" | "pinimg.com" => "pinterest.com",
        "discord" | "discord.com" | "discordapp.com" | "discordapp.net" => "discord.com",
        "mega" | "mega.nz" | "mega.co.nz" => "mega.nz",
        "gofile" | "gofile.io" => "gofile.io",
        "mediafire" | "mediafire.com" => "mediafire.com",
        "pixeldrain" | "pixeldrain.com" => "pixeldrain.com",
        "bunkr" | "bunkr.cr" => "bunkr.cr",
        "1fichier" | "1fichier.com" => "1fichier.com",
        "buzzheavier" | "buzzheavier.com" => "buzzheavier.com",
        "workupload" | "workupload.com" => "workupload.com",
        "danbooru" | "donmai.us" => "donmai.us",
        "gelbooru" | "gelbooru.com" => "gelbooru.com",
        "e621" | "e621.net" => "e621.net",
        "wallhaven" | "wallhaven.cc" => "wallhaven.cc",
        _ => return None,
    })
}

const TWO_PART_PUBLIC_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "me.uk", "net.uk", "ltd.uk", "plc.uk", "co.jp", "ne.jp",
    "or.jp", "ac.jp", "go.jp", "ed.jp", "gr.jp", "lg.jp", "ad.jp", "com.au", "net.au", "org.au",
    "edu.au", "gov.au", "asn.au", "id.au", "co.nz", "net.nz", "org.nz", "govt.nz", "ac.nz",
    "geek.nz", "gen.nz", "co.kr", "ne.kr", "or.kr", "re.kr", "pe.kr", "go.kr", "ac.kr", "com.br",
    "net.br", "org.br", "gov.br", "edu.br", "art.br", "blog.br", "ind.br", "com.cn", "net.cn",
    "org.cn", "gov.cn", "edu.cn", "com.tw", "net.tw", "org.tw", "edu.tw", "gov.tw", "com.hk",
    "org.hk", "edu.hk", "gov.hk", "com.sg", "net.sg", "org.sg", "edu.sg", "gov.sg", "co.in",
    "net.in", "org.in", "ac.in", "gov.in", "co.id", "or.id", "ac.id", "go.id", "web.id", "co.th",
    "in.th", "or.th", "ac.th", "go.th", "co.il", "org.il", "ac.il", "gov.il", "co.za", "org.za",
    "gov.za", "ac.za", "net.za", "com.mx", "org.mx", "gob.mx", "edu.mx", "com.ar", "org.ar",
    "gov.ar", "com.co", "org.co", "com.tr", "net.tr", "org.tr", "gov.tr", "edu.tr", "com.ua",
    "net.ua", "org.ua", "com.pl", "net.pl", "org.pl", "info.pl", "com.es", "nom.es", "org.es",
    "com.my", "net.my", "org.my", "com.ph", "org.ph", "com.vn", "net.vn", "org.vn", "com.pk",
    "com.eg", "com.sa", "com.ng", "com.pe", "com.ve", "com.ec", "com.uy", "com.py", "com.bo",
    "com.gt", "com.do", "com.sv", "com.hn", "com.ni", "com.pa", "com.pr", "co.ke", "co.cr",
    "co.ve", "co.ma", "com.ru", "net.ru", "org.ru", "pp.ru", "spb.ru", "msk.ru", "co.at", "or.at",
    "gv.at", "ac.at",
];

fn registrable_and_stem(host: &str) -> (String, String) {
    if host.contains(':') {
        return (host.to_owned(), host.to_owned());
    }
    let labels: Vec<&str> = host.split('.').filter(|part| !part.is_empty()).collect();
    if labels.len() < 2 {
        let bare = labels.first().copied().unwrap_or(host);
        return (bare.to_owned(), bare.to_owned());
    }
    if labels
        .iter()
        .all(|part| part.chars().all(|ch| ch.is_ascii_digit()))
    {
        let ipv4 = labels.join(".");
        return (ipv4.clone(), ipv4);
    }
    if labels.len() >= 3 {
        let tail = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
        if TWO_PART_PUBLIC_SUFFIXES.contains(&tail.as_str()) {
            let stem = labels[labels.len() - 3];
            return (format!("{stem}.{tail}"), stem.to_owned());
        }
    }
    let stem = labels[labels.len() - 2];
    let tld = labels[labels.len() - 1];
    (format!("{stem}.{tld}"), stem.to_owned())
}

/// The link's host in lowercase, without a port.
pub(crate) fn host(link: &str) -> Option<String> {
    let after_scheme = link.split_once("://")?.1;
    let authority = after_scheme.split(['/', '?', '#']).next()?;
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = host.split(':').next()?;
    Some(host.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_a_browser_for_one_sites_cookies_only() {
        let domains = |link: &str| sign_in_domains(link).join(" ");
        assert_eq!(domains("https://www.instagram.com/p/abc/"), "instagram.com");
        assert_eq!(domains("https://forum.example.org/t/1"), "example.org");
        // Never every site under a suffix.
        assert_eq!(domains("https://news.example.co.uk/a"), "example.co.uk");
        assert_eq!(domains("http://127.0.0.1:8080/a"), "127.0.0.1");
        assert_eq!(domains("nothing"), "");
    }

    #[test]
    fn sends_image_sites_to_gallery_dl_first() {
        for link in [
            "https://www.instagram.com/p/DfPQchkG1tg/",
            "https://instagram.com/reel/DfH-Y3JugI4/",
            "https://x.com/NASA/status/2105698284354367897",
            "https://mobile.twitter.com/NASA/status/1",
            "https://WWW.PIXIV.NET/en/artworks/1",
            "https://someone.tumblr.com/post/1",
            "https://i.imgur.com/abc.jpg",
        ] {
            assert!(prefers_images(link), "{link}");
        }
    }

    #[test]
    fn knows_the_sites_that_may_be_paced() {
        assert_eq!(
            paced_site("https://www.instagram.com/p/DfPQchkG1tg/"),
            Some(PacedSite::Instagram)
        );
        assert_eq!(
            paced_site("https://x.com/NASA/status/2105698284354367897"),
            Some(PacedSite::X)
        );
        assert_eq!(
            paced_site("https://twitter.com/NASA/status/1"),
            Some(PacedSite::X)
        );
        assert_eq!(
            paced_site("https://www.pixiv.net/en/artworks/1"),
            Some(PacedSite::Pixiv)
        );
        assert_eq!(
            paced_site("https://someone.tumblr.com/post/1"),
            Some(PacedSite::Tumblr)
        );
        assert_eq!(
            paced_site("https://someone.fanbox.cc/posts/1"),
            Some(PacedSite::Fanbox)
        );
        assert_eq!(paced_site("https://notinstagram.com/p/1"), None);
        assert_eq!(paced_site("https://www.youtube.com/watch?v=1"), None);
    }

    #[test]
    fn sends_everything_else_to_yt_dlp_first() {
        for link in [
            "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            "https://soundcloud.com/a/b",
            "https://notinstagram.com/p/1",
            "https://instagram.com.example.org/p/1",
            "https://example.com/?next=https://instagram.com/p/1",
        ] {
            assert!(!prefers_images(link), "{link}");
        }
    }

    #[test]
    fn finds_the_sign_in_site_of_a_link() {
        let name = |link| sign_in_site(link).map(|site| site.name);
        assert_eq!(
            name("https://www.instagram.com/p/DfPQchkG1tg/"),
            Some("Instagram")
        );
        assert_eq!(name("https://mobile.twitter.com/NASA/status/1"), Some("X"));
        assert_eq!(name("https://youtu.be/jNQXAC9IVRw"), Some("YouTube"));
        assert_eq!(name("https://soundcloud.com/a/b"), None);
        assert_eq!(name("https://notinstagram.com/p/1"), None);
    }

    #[test]
    fn names_the_site_a_limit_holds_back() {
        let site = |link| site_of(link).map(|site| (site.key, site.name));
        let pair = |key: &str, name: &str| Some((key.to_owned(), name.to_owned()));
        assert_eq!(
            site("https://www.instagram.com/p/DfPQchkG1tg/"),
            pair("instagram.com", "Instagram")
        );
        assert_eq!(
            site("https://mobile.twitter.com/NASA/status/1"),
            site("https://x.com/NASA/status/2"),
            "one site under both its domains"
        );
        assert_eq!(
            site("https://mega.nz/file/AbCdEf12#key"),
            pair("mega", "MEGA")
        );
        assert_eq!(
            site("https://player.vimeo.com/video/1"),
            pair("vimeo.com", "vimeo.com")
        );
        assert_eq!(site("not a link"), None);
    }

    #[test]
    fn matches_cookie_hosts_to_domains() {
        assert!(on_domain(".instagram.com", "instagram.com"));
        assert!(on_domain("www.Instagram.com", "instagram.com"));
        assert!(!on_domain("notinstagram.com", "instagram.com"));
        assert!(!on_domain("instagram.com.evil.org", "instagram.com"));
    }

    #[test]
    fn reads_cookies_of_the_whole_site() {
        assert_eq!(
            cookie_domains("https://x.com/NASA/status/1"),
            ["x.com", "twitter.com"]
        );
        assert_eq!(cookie_domains("https://media.example.co/a"), ["example.co"]);
    }

    #[test]
    fn normalizes_subdomains_multi_part_tlds_and_known_aliases() {
        let canon = |site, name, url| {
            let c = canonical_site(site, name, url);
            (c.key, c.stem)
        };
        assert_eq!(
            canon("pixiv", "pixiv.net", ""),
            ("pixiv.net".into(), "pixiv".into())
        );
        assert_eq!(
            canon("pixiv", "www.pixiv.net", ""),
            ("pixiv.net".into(), "pixiv".into())
        );
        assert_eq!(
            canon("pixiv", "embed.pixiv.net", ""),
            ("pixiv.net".into(), "pixiv".into())
        );
        assert_eq!(
            canon("direct", "i.pximg.net", ""),
            ("pixiv.net".into(), "pixiv".into())
        );
        assert_eq!(
            canon("direct", "pximg.net", ""),
            ("pixiv.net".into(), "pixiv".into())
        );

        assert_eq!(
            canon("youtube", "YouTube", ""),
            ("youtube.com".into(), "youtube".into())
        );
        assert_eq!(
            canon("youtube:tab", "", ""),
            ("youtube.com".into(), "youtube".into())
        );
        assert_eq!(
            canon("direct", "youtu.be", ""),
            ("youtube.com".into(), "youtube".into())
        );
        assert_eq!(
            canon("youtube", "music.youtube.com", ""),
            ("youtube.com".into(), "youtube".into())
        );

        assert_eq!(
            canon("twitter", "twitter.com", ""),
            ("x.com".into(), "x".into())
        );
        assert_eq!(
            canon("twitter", "mobile.twitter.com", ""),
            ("x.com".into(), "x".into())
        );
        assert_eq!(
            canon("direct", "pbs.twimg.com", ""),
            ("x.com".into(), "x".into())
        );
        assert_eq!(
            canon("direct", "video.twimg.com", ""),
            ("x.com".into(), "x".into())
        );

        assert_eq!(
            canon("bbc", "news.bbc.co.uk", ""),
            ("bbc.co.uk".into(), "bbc".into())
        );
        assert_eq!(
            canon("shop", "shop.example.co.jp:8443", ""),
            ("example.co.jp".into(), "example".into())
        );
        assert_eq!(
            canon("au", "media.abc.com.au", ""),
            ("abc.com.au".into(), "abc".into())
        );

        assert_eq!(
            canon("ex", "sub.example.com", ""),
            ("example.com".into(), "example".into())
        );
        assert_eq!(
            canon("ex", "sub.example.org", ""),
            ("example.org".into(), "example".into())
        );

        assert_eq!(
            canon("torrent", "Torrent", "magnet:?xt=urn:btih:abc"),
            ("torrent".into(), "Torrent".into())
        );
        assert_eq!(
            canon("local", "127.0.0.1:8080", ""),
            ("127.0.0.1".into(), "127.0.0.1".into())
        );
        assert_eq!(
            canon("CustomExtractor", "CustomExtractor", ""),
            ("customextractor".into(), "customextractor".into())
        );
    }
}
