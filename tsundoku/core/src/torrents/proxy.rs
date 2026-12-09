//! The torrent proxy's password (Settings → Torrents → Proxy): kept encrypted for this Windows account (`protected`, as
//! Tsundoku's Pixiv sign-in is) in the data folder's `accounts\torrent-proxy.json`, never in settings.json, which keeps
//! the proxy's host, port and user name; never in the debug log, and never in a backup, which leaves `accounts\` out.

use std::fs;
use std::io;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::atomic_file::write_atomically;
use crate::passwords::Password;
use crate::protected::{protect, unprotect};

/// The file in the accounts folder.
const FILE: &str = "torrent-proxy.json";

#[derive(Serialize, Deserialize)]
struct Kept {
    /// The password as `protect` gives it, in base64.
    password: String,
}

/// The password kept in `folder` (the data folder's accounts folder), if one is and it can be read: another Windows
/// account's, or a damaged file, counts as none.
pub(super) fn read(folder: &Path) -> Option<Password> {
    let text = fs::read_to_string(folder.join(FILE)).ok()?;
    let kept: Kept = serde_json::from_str(&text).ok()?;
    let sealed = STANDARD.decode(kept.password).ok()?;
    Password::new(String::from_utf8(unprotect(&sealed).ok()?).ok()?)
}

/// Keeps the password in `folder`, replacing any before it, or deletes it for `None`.
pub(super) fn keep(folder: &Path, password: Option<&Password>) -> io::Result<()> {
    let path = folder.join(FILE);
    let Some(password) = password else {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    };
    let sealed = protect(password.reveal().as_bytes()).map_err(io::Error::other)?;
    let kept = Kept {
        password: STANDARD.encode(sealed),
    };
    write_atomically(
        &path,
        &serde_json::to_vec_pretty(&kept).map_err(io::Error::other)?,
    )
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn keeps_it_encrypted_and_forgets_it() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(read(folder.path()), None);
        keep(folder.path(), Password::new("s3cret pass").as_ref()).unwrap();
        let file = fs::read_to_string(folder.path().join(FILE)).unwrap();
        assert!(!file.contains("s3cret"), "{file}");
        assert_eq!(read(folder.path()), Password::new("s3cret pass"));
        keep(folder.path(), None).unwrap();
        assert_eq!(read(folder.path()), None);
        assert!(!folder.path().join(FILE).exists());
        keep(folder.path(), None).unwrap();
    }
}
