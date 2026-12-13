//! Site pictures the window can't show by itself: Pixiv's (on i.pximg.net), which Pixiv only serves to its own pages
//! (403 without its Referer). The app crate's `sitepicture` protocol fetches them here, with that Referer, for the
//! preview card, the pickers and Downloads (`api.ts`'s `sitePictureUrl` names them by their address in base64url).
//! Only Pixiv's picture servers are asked, so the protocol can't be made to fetch anything else.

use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::header::{CONTENT_TYPE, REFERER};

use crate::hosts;

/// Pixiv (`i.pximg.net`, `s.pximg.net`) and Fanbox (`pixiv.pximg.net`, `downloads.fanbox.cc`) servers require
/// site `Referer` headers (and Fanbox downloads may need the signed-in cookie), which the WebView cannot send.
const PIXIV_PICTURE_HOSTS: [&str; 2] = ["i.pximg.net", "s.pximg.net"];
const FANBOX_PICTURE_HOSTS: [&str; 2] = ["pixiv.pximg.net", "downloads.fanbox.cc"];
const PIXIV_REFERER: &str = "https://www.pixiv.net/";
const FANBOX_REFERER: &str = "https://www.fanbox.cc/";
/// The largest picture read: a preview's is far smaller.
const LARGEST: u64 = 15 * 1024 * 1024;

/// A picture as the protocol serves it.
pub struct SitePicture {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

pub fn referer_for_host(host: &str) -> Option<&'static str> {
    if PIXIV_PICTURE_HOSTS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        Some(PIXIV_REFERER)
    } else if FANBOX_PICTURE_HOSTS
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        Some(FANBOX_REFERER)
    } else {
        None
    }
}

/// The picture whose address is `name` in base64url (no padding), when it's on an allowed Pixiv or Fanbox picture
/// server and answers with a picture. Why not, otherwise.
pub fn fetch(name: &str) -> Result<SitePicture, String> {
    let address = URL_SAFE_NO_PAD
        .decode(name.trim_start_matches('/'))
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or("not a picture's address")?;
    let url = reqwest::Url::parse(&address).map_err(|error| error.to_string())?;
    let host = url.host_str().unwrap_or_default();
    let referer = (url.scheme() == "https")
        .then(|| referer_for_host(host))
        .flatten()
        .ok_or_else(|| format!("{address} isn't an allowed Pixiv or Fanbox picture"))?;
    let client = hosts::client().map_err(|error| error.to_string())?;
    let mut request = client.get(url.clone()).header(REFERER, referer);
    if host.eq_ignore_ascii_case("downloads.fanbox.cc")
        && let Some(cookie) = hosts::fanbox::session_header()
    {
        request = request.header(reqwest::header::COOKIE, cookie);
    }
    let response = request.send().map_err(|error| error.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Pixiv answered {status}"));
    }
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    if !content_type.starts_with("image/") {
        return Err(format!("Pixiv's answer is {content_type}, not a picture"));
    }
    let mut bytes = Vec::new();
    response
        .take(LARGEST + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > LARGEST {
        return Err("larger than 15 MB".to_owned());
    }
    Ok(SitePicture {
        content_type,
        bytes,
    })
}

/// A Pixiv picture at the size previews take (`c/540x540_70`, its proportions kept), for a page's original
/// (`img-original/img/…/<id>_p<n>.<ext>`) or an animation's zip of frames (`img-zip-ugoira/img/…/<id>_ugoira….zip`),
/// as Pixiv names its smaller copies: `img-master/img/…/<id>_p<n>_master1200.jpg`, or `<id>_master1200.jpg` for an
/// animation. `None` for any other address.
pub fn pixiv_preview(url: &str) -> Option<String> {
    const SERVER: &str = "https://i.pximg.net/";
    const SMALLER: &str = "https://i.pximg.net/c/540x540_70/img-master/img/";
    let rest = url.strip_prefix(SERVER)?;
    if let Some(path) = rest.strip_prefix("img-original/img/") {
        let (stem, _extension) = path.rsplit_once('.')?;
        return Some(format!("{SMALLER}{stem}_master1200.jpg"));
    }
    let path = rest.strip_prefix("img-zip-ugoira/img/")?;
    let (stem, _) = path.rsplit_once("_ugoira")?;
    Some(format!("{SMALLER}{stem}_master1200.jpg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_pixiv_for_its_smaller_copies() {
        assert_eq!(
            pixiv_preview(
                "https://i.pximg.net/img-original/img/2016/04/15/11/53/44/56360615_p2.png"
            )
            .as_deref(),
            Some(
                "https://i.pximg.net/c/540x540_70/img-master/img/2016/04/15/11/53/44/56360615_p2_master1200.jpg"
            )
        );
        assert_eq!(
            pixiv_preview(
                "https://i.pximg.net/img-zip-ugoira/img/2018/01/15/13/24/48/66806629_ugoira1920x1080.zip"
            )
            .as_deref(),
            Some("https://i.pximg.net/c/540x540_70/img-master/img/2018/01/15/13/24/48/66806629_master1200.jpg")
        );
        assert_eq!(pixiv_preview("https://pbs.twimg.com/media/x.jpg"), None);
    }

    #[test]
    fn allows_pixiv_and_fanbox_hosts_with_expected_referers() {
        assert_eq!(referer_for_host("i.pximg.net"), Some(PIXIV_REFERER));
        assert_eq!(referer_for_host("s.pximg.net"), Some(PIXIV_REFERER));
        assert_eq!(referer_for_host("pixiv.pximg.net"), Some(FANBOX_REFERER));
        assert_eq!(
            referer_for_host("downloads.fanbox.cc"),
            Some(FANBOX_REFERER)
        );
        assert_eq!(referer_for_host("example.com"), None);
    }

    #[test]
    fn fetches_only_pixivs_pictures() {
        let named = |address: &str| URL_SAFE_NO_PAD.encode(address);
        assert!(fetch(&named("https://example.com/a.jpg")).is_err());
        assert!(
            fetch(&named("http://i.pximg.net/a.jpg")).is_err(),
            "only https"
        );
        assert!(fetch(&named("https://i.pximg.net.example.com/a.jpg")).is_err());
        assert!(fetch("not base64 !").is_err());
    }
}
