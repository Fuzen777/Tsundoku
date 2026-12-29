//! Opening magnet links and .torrent files with Tsundoku: two switches of Settings → Torrents, off to start with,
//! since turning one on takes them away from a client such as qBittorrent.
//!
//! Turning one on registers this copy of Tsundoku for the current user, from the app itself, so installed and portable
//! copies alike need no administrator rights: a ProgID of its own (`Tsundoku.Magnet`, `Tsundoku.Torrent`) whose command
//! is this exe with the link or file, Capabilities naming them under `Software\Tsundoku` and `RegisteredApplications`
//! (so Windows' Default Apps settings list Tsundoku), `.torrent`'s `OpenWithProgids`, and the slots no other program
//! holds: `Software\Classes\magnet`, written only when it doesn't exist (the command Tsundoku wrote kept under
//! `Software\Tsundoku`, to know it's still Tsundoku's), and `.torrent`'s default ProgID, set only when it has none.
//! Another program's keys are never changed, and the user's own choice (`UserChoice`, which Windows protects) is never
//! touched: when another app opens them, Settings says so and offers Windows' own Default Apps page.
//!
//! Turning one off removes what Tsundoku wrote and nothing else, and only when it's this copy's: when its ProgID names
//! another copy (a portable one, say), that copy holds it. At each start, a copy whose switch is on writes its own path
//! again, so a portable copy moved elsewhere takes it back. The uninstaller removes the installed copy's
//! (`--remove-handlers`).
//!
//! What's written is decided here against `Associations`, so tests check it as data; `WindowsAssociations` is the
//! current user's registry and `AssocQueryStringW`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use std::time::Instant;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::links::MagnetLink;
use super::{AddedTorrents, Origin, RecentRecording, Torrents};
use crate::debug_log::{self, Area};
use crate::pending::files::MAX_FILE_BYTES;
use crate::settings::TorrentHandlers;

/// The argument the uninstaller starts the installed exe with, to remove what it registered.
pub const REMOVE_HANDLERS_ARG: &str = "--remove-handlers";

const CLASSES: &str = r"Software\Classes";
const APP_KEY: &str = r"Software\Tsundoku";
const CAPABILITIES: &str = r"Software\Tsundoku\Capabilities";
const REGISTERED_APPLICATIONS: &str = r"Software\RegisteredApplications";
/// Tsundoku's name under `RegisteredApplications`, which Windows' Default Apps page goes by (`registeredAppUser`).
pub const REGISTERED_NAME: &str = "Tsundoku";
const DESCRIPTION: &str =
    "Downloads videos, posts and torrents, and remembers what you already have.";
const MAGNET_SCHEME: &str = r"Software\Classes\magnet";
const MAGNET_SCHEME_COMMAND: &str = r"Software\Classes\magnet\shell\open\command";
/// Under `APP_KEY`: the command Tsundoku wrote to `MAGNET_SCHEME`, while it's there.
const MAGNET_SCHEME_RECORD: &str = "MagnetScheme";
const TORRENT_TYPE: &str = r"Software\Classes\.torrent";
const TORRENT_OPEN_WITH: &str = r"Software\Classes\.torrent\OpenWithProgids";

/// What Tsundoku can open for Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handler {
    Magnet,
    TorrentFiles,
}

impl Handler {
    pub const ALL: [Self; 2] = [Self::Magnet, Self::TorrentFiles];

    /// Tsundoku's own ProgID for it.
    pub fn prog_id(self) -> &'static str {
        match self {
            Self::Magnet => "Tsundoku.Magnet",
            Self::TorrentFiles => "Tsundoku.Torrent",
        }
    }

    fn type_name(self) -> &'static str {
        match self {
            Self::Magnet => "Magnet Link",
            Self::TorrentFiles => "Torrent File",
        }
    }

    /// Where Capabilities names it: the subkey and the value.
    fn capability(self) -> (&'static str, &'static str) {
        match self {
            Self::Magnet => ("URLAssociations", "magnet"),
            Self::TorrentFiles => ("FileAssociations", ".torrent"),
        }
    }

    fn prog_key(self) -> String {
        format!(r"{CLASSES}\{}", self.prog_id())
    }

    fn command_key(self) -> String {
        format!(r"{}\shell\open\command", self.prog_key())
    }

    /// What Windows is asked about: the scheme, or the extension.
    pub fn association(self) -> &'static str {
        match self {
            Self::Magnet => "magnet",
            Self::TorrentFiles => ".torrent",
        }
    }
}

/// The current user's registry (`HKEY_CURRENT_USER`, text values only) and what Windows opens a scheme or an
/// extension with. The app's is `WindowsAssociations`; tests use a fake.
pub trait Associations: Send + Sync {
    /// A text value; `""` names a key's default value.
    fn get(&self, key: &str, name: &str) -> Option<String>;
    fn key_exists(&self, key: &str) -> bool;
    /// A key with neither values nor subkeys (or none at all).
    fn is_empty(&self, key: &str) -> bool;
    /// Writes a text value, making the key and those above it as needed.
    fn set(&self, key: &str, name: &str, data: &str) -> io::Result<()>;
    /// Removes a value; one that isn't there is no error.
    fn remove_value(&self, key: &str, name: &str) -> io::Result<()>;
    /// Removes a key with everything under it; one that isn't there is no error.
    fn remove_key(&self, key: &str) -> io::Result<()>;
    /// What Windows opens it with now, the user's choice first; `None` when nothing does.
    fn opener(&self, handler: Handler) -> Option<Opener>;
    /// Tells Windows the associations changed.
    fn changed(&self);
}

/// Windows' associations as Tsundoku Dev sees them: it can say who opens what, and never changes it.
#[cfg(windows)]
pub struct ReadOnlyAssociations;

#[cfg(windows)]
impl ReadOnlyAssociations {
    fn refuse() -> io::Result<()> {
        Err(io::Error::other(
            "Tsundoku Dev never opens magnet links or torrent files from Windows",
        ))
    }
}

#[cfg(windows)]
impl Associations for ReadOnlyAssociations {
    fn get(&self, key: &str, name: &str) -> Option<String> {
        WindowsAssociations.get(key, name)
    }

    fn key_exists(&self, key: &str) -> bool {
        WindowsAssociations.key_exists(key)
    }

    fn is_empty(&self, key: &str) -> bool {
        WindowsAssociations.is_empty(key)
    }

    fn set(&self, _key: &str, _name: &str, _data: &str) -> io::Result<()> {
        Self::refuse()
    }

    fn remove_value(&self, _key: &str, _name: &str) -> io::Result<()> {
        Self::refuse()
    }

    fn remove_key(&self, _key: &str) -> io::Result<()> {
        Self::refuse()
    }

    fn opener(&self, handler: Handler) -> Option<Opener> {
        WindowsAssociations.opener(handler)
    }

    fn changed(&self) {}
}

/// What Windows opens a scheme or an extension with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opener {
    pub executable: String,
    /// The program's own name ("qBittorrent - A Bittorrent Client"), when it has one.
    pub name: Option<String>,
    /// The ProgID it goes by: Windows says "Undecided" when it asks each time.
    pub prog_id: Option<String>,
}

/// Who opens magnet links, or .torrent files, as Settings → Torrents says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum OpenedBy {
    /// This copy of Tsundoku.
    ThisCopy,
    /// Another copy of Tsundoku: an installed one, or a portable one elsewhere.
    OtherCopy { path: String },
    /// Another program, by its name.
    OtherApp { name: String },
    /// Windows asks which app to use each time ("Pick an app").
    WindowsAsks,
    /// Nothing opens them.
    Nobody,
}

/// What Settings → Torrents says of both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HandlersStatus {
    pub magnet: OpenedBy,
    pub torrent_files: OpenedBy,
    /// Windows' Default Apps page for Tsundoku, to choose it there.
    pub default_apps_page: String,
}

/// The command a ProgID gets: this exe with the link or the file, quoted.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\" \"%1\"", exe.display())
}

/// Windows' Default Apps page, at Tsundoku's own (Windows 11 23H2 and later; others open the page itself).
pub fn default_apps_page() -> String {
    format!("ms-settings:defaultapps?registeredAppUser={REGISTERED_NAME}")
}

/// Registers this exe for one of them: its ProgID, the Capabilities and `RegisteredApplications`, and the classic
/// slot when no other program holds it.
pub fn register(registry: &dyn Associations, handler: Handler, exe: &Path) -> io::Result<()> {
    let command = command_for(exe);
    let icon = format!("{},0", exe.display());
    let prog = handler.prog_key();
    registry.set(&prog, "", handler.type_name())?;
    if handler == Handler::Magnet {
        registry.set(&prog, "URL Protocol", "")?;
    }
    registry.set(&format!(r"{prog}\DefaultIcon"), "", &icon)?;
    registry.set(&handler.command_key(), "", &command)?;
    registry.set(CAPABILITIES, "ApplicationName", REGISTERED_NAME)?;
    registry.set(CAPABILITIES, "ApplicationDescription", DESCRIPTION)?;
    let (subkey, name) = handler.capability();
    registry.set(
        &format!(r"{CAPABILITIES}\{subkey}"),
        name,
        handler.prog_id(),
    )?;
    registry.set(REGISTERED_APPLICATIONS, REGISTERED_NAME, CAPABILITIES)?;
    match handler {
        Handler::Magnet => {
            let recorded = registry.get(APP_KEY, MAGNET_SCHEME_RECORD);
            let ours = recorded.is_some() && recorded == registry.get(MAGNET_SCHEME_COMMAND, "");
            if ours || !registry.key_exists(MAGNET_SCHEME) {
                registry.set(MAGNET_SCHEME, "", "URL:Magnet Link")?;
                registry.set(MAGNET_SCHEME, "URL Protocol", "")?;
                registry.set(&format!(r"{MAGNET_SCHEME}\DefaultIcon"), "", &icon)?;
                registry.set(MAGNET_SCHEME_COMMAND, "", &command)?;
                registry.set(APP_KEY, MAGNET_SCHEME_RECORD, &command)?;
            }
        }
        Handler::TorrentFiles => {
            registry.set(TORRENT_OPEN_WITH, handler.prog_id(), "")?;
            let default = registry
                .get(TORRENT_TYPE, "")
                .filter(|prog_id| !prog_id.is_empty());
            if default.is_none() {
                registry.set(TORRENT_TYPE, "", handler.prog_id())?;
            }
        }
    }
    registry.changed();
    Ok(())
}

/// Removes what Tsundoku wrote for one of them, when it's this exe's: nothing when its ProgID names another copy.
pub fn unregister(registry: &dyn Associations, handler: Handler, exe: &Path) -> io::Result<()> {
    if holder(registry, handler).is_some_and(|holder| !same_path(&holder, exe)) {
        return Ok(());
    }
    registry.remove_key(&handler.prog_key())?;
    let (subkey, name) = handler.capability();
    let capability = format!(r"{CAPABILITIES}\{subkey}");
    registry.remove_value(&capability, name)?;
    if registry.is_empty(&capability) {
        registry.remove_key(&capability)?;
    }
    match handler {
        Handler::Magnet => {
            if let Some(recorded) = registry.get(APP_KEY, MAGNET_SCHEME_RECORD) {
                // Still the command Tsundoku wrote: no other program took the scheme since.
                if registry.get(MAGNET_SCHEME_COMMAND, "").as_deref() == Some(recorded.as_str()) {
                    registry.remove_key(MAGNET_SCHEME)?;
                }
                registry.remove_value(APP_KEY, MAGNET_SCHEME_RECORD)?;
            }
        }
        Handler::TorrentFiles => {
            registry.remove_value(TORRENT_OPEN_WITH, handler.prog_id())?;
            if registry.get(TORRENT_TYPE, "").as_deref() == Some(handler.prog_id()) {
                registry.remove_value(TORRENT_TYPE, "")?;
            }
            for key in [TORRENT_OPEN_WITH, TORRENT_TYPE] {
                if registry.key_exists(key) && registry.is_empty(key) {
                    registry.remove_key(key)?;
                }
            }
        }
    }
    // Neither left: Tsundoku is no longer listed among the apps that open anything.
    if !Handler::ALL
        .iter()
        .any(|other| registry.key_exists(&other.prog_key()))
    {
        registry.remove_value(REGISTERED_APPLICATIONS, REGISTERED_NAME)?;
        registry.remove_key(CAPABILITIES)?;
        if registry.key_exists(APP_KEY) && registry.is_empty(APP_KEY) {
            registry.remove_key(APP_KEY)?;
        }
    }
    registry.changed();
    Ok(())
}

/// The exe Tsundoku's ProgID for it names, when it's registered.
pub fn holder(registry: &dyn Associations, handler: Handler) -> Option<PathBuf> {
    exe_in(&registry.get(&handler.command_key(), "")?)
}

/// Who Windows opens it with, as Settings says it: `opener` from Windows, `exe` this copy's.
pub fn opened_by(opener: Option<Opener>, exe: &Path) -> OpenedBy {
    let Some(opener) = opener else {
        return OpenedBy::Nobody;
    };
    let executable = Path::new(&opener.executable);
    let file_name = executable
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if opener.prog_id.as_deref() == Some("Undecided")
        || file_name.eq_ignore_ascii_case("OpenWith.exe")
    {
        return OpenedBy::WindowsAsks;
    }
    if same_path(executable, exe) {
        return OpenedBy::ThisCopy;
    }
    if opener.prog_id.as_deref().is_some_and(|prog_id| {
        Handler::ALL
            .iter()
            .any(|handler| handler.prog_id() == prog_id)
    }) {
        return OpenedBy::OtherCopy {
            path: opener.executable,
        };
    }
    let name = opener
        .name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| {
            executable
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or(opener.executable.clone())
        });
    OpenedBy::OtherApp { name }
}

/// What a launch was handed by Windows: a magnet link clicked, or a file opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    Magnet(String),
    File(PathBuf),
}

/// What a launch's arguments (the exe first) hand Tsundoku to open: a single argument that's a magnet link, or the path
/// of an existing file. Anything else (no argument, several, a switch, a path to nothing) is nothing; whether a file
/// is a torrent is told when it's read.
pub fn opened_in(args: &[String]) -> Option<Opened> {
    let [_, argument] = args else {
        return None;
    };
    let argument = argument.trim();
    if MagnetLink::parse(argument).is_some() {
        return Some(Opened::Magnet(argument.to_owned()));
    }
    if argument.starts_with('-') {
        return None;
    }
    let path = PathBuf::from(argument);
    (path.is_absolute() && path.is_file()).then_some(Opened::File(path))
}

/// The exe a command names: its first part, quoted or not.
fn exe_in(command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let exe = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => command.split(' ').next()?,
    };
    (!exe.is_empty()).then(|| PathBuf::from(exe))
}

/// Normalizes a path for case-insensitive Windows comparison without touching the filesystem.
fn plain_normalized_path(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .replace('/', r"\")
        .to_lowercase()
}

/// Canonicalizes (when present on disk) and normalizes a path for case-insensitive race deduplication.
pub(super) fn normalized_path(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    plain_normalized_path(&resolved)
}

/// Whether two paths name the same file, ignoring case and a verbatim prefix, as Windows does.
fn same_path(first: &Path, second: &Path) -> bool {
    plain_normalized_path(first) == plain_normalized_path(second)
}

impl Torrents {
    /// At the start, each switch on registers this copy again: a portable copy moved elsewhere, or one another copy
    /// took them from, takes them back.
    pub(super) fn claim_handlers(&self) {
        let on = self.settings.get().torrents.handlers;
        for handler in Handler::ALL
            .into_iter()
            .filter(|handler| switched(on, *handler))
        {
            if let Err(error) = register(self.associations.as_ref(), handler, &self.exe) {
                debug_log::write(
                    Area::Torrents,
                    format_args!(
                        "couldn't register {} with Windows: {error}",
                        handler.prog_id()
                    ),
                );
            }
        }
    }

    /// Registers this copy for the switches turned on, and removes its registration for those turned off.
    pub(super) fn switch_handlers(
        &self,
        before: TorrentHandlers,
        after: TorrentHandlers,
    ) -> io::Result<()> {
        for handler in Handler::ALL {
            match (switched(before, handler), switched(after, handler)) {
                (false, true) => register(self.associations.as_ref(), handler, &self.exe)?,
                (true, false) => unregister(self.associations.as_ref(), handler, &self.exe)?,
                _ => continue,
            }
            debug_log::write(
                Area::Torrents,
                format_args!(
                    "{} {} with Windows",
                    handler.prog_id(),
                    if switched(after, handler) {
                        "registered"
                    } else {
                        "unregistered"
                    }
                ),
            );
        }
        Ok(())
    }

    /// Who Windows opens magnet links and .torrent files with now, for Settings → Torrents.
    pub fn handlers_status(&self) -> HandlersStatus {
        let opened = |handler| opened_by(self.associations.opener(handler), &self.exe);
        HandlersStatus {
            magnet: opened(Handler::Magnet),
            torrent_files: opened(Handler::TorrentFiles),
            default_apps_page: default_apps_page(),
        }
    }

    /// Adds what Windows opened with Tsundoku, as a pasted magnet link or a dropped .torrent file is, started once
    /// read when Download Right Away says so, as the clipboard shortcut's are. A file that isn't a torrent, or one
    /// just adopted from the browser, is left alone: `None`, as for nothing added.
    pub fn add_opened(&self, opened: &Opened) -> Option<AddedTorrents> {
        self.add_opened_at(opened, Instant::now())
    }

    pub(super) fn add_opened_at(&self, opened: &Opened, now: Instant) -> Option<AddedTorrents> {
        match opened {
            Opened::Magnet(link) => self
                .insert_magnets(std::slice::from_ref(link), Origin::Opened, false)
                .ok(),
            Opened::File(path) => {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                let norm = normalized_path(path);
                if self.is_recently_adopted_path(&norm, now) {
                    debug_log::write(
                        Area::Torrents,
                        format_args!(
                            "{name} opened with Tsundoku, silently ignored: recently adopted from browser"
                        ),
                    );
                    return None;
                }
                let bytes = fs::metadata(path)
                    .ok()
                    .filter(|metadata| metadata.len() <= MAX_FILE_BYTES)
                    .and_then(|_| fs::read(path).ok());
                match bytes.map(|bytes| self.engine.read_file(&bytes)) {
                    Some(Ok(contents)) => {
                        if self.is_recently_adopted_hashes(
                            contents.v1.as_deref(),
                            contents.v2.as_deref(),
                            now,
                        ) {
                            debug_log::write(
                                Area::Torrents,
                                format_args!(
                                    "{name} opened with Tsundoku, silently ignored: recently adopted from browser"
                                ),
                            );
                            return None;
                        }
                        self.add_read_inner(
                            &name,
                            Ok(contents),
                            Origin::Opened,
                            None,
                            false,
                            Some(RecentRecording::OpenedFile {
                                path: norm,
                                at: now,
                            }),
                        )
                        .ok()
                        .map(|(added, _)| added)
                    }
                    _ => {
                        debug_log::write(
                            Area::Torrents,
                            format_args!("{name} opened with Tsundoku, left alone: not a torrent"),
                        );
                        None
                    }
                }
            }
        }
    }
}

/// Whether Settings has the switch for it on.
fn switched(handlers: TorrentHandlers, handler: Handler) -> bool {
    match handler {
        Handler::Magnet => handlers.magnet,
        Handler::TorrentFiles => handlers.torrent_files,
    }
}

/// The current user's registry and Windows' associations.
pub struct WindowsAssociations;

#[cfg(windows)]
mod windows {
    use std::io;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
        RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW,
        RegOpenKeyExW, RegQueryInfoKeyW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::Shell::{
        ASSOCF_IS_PROTOCOL, ASSOCF_NONE, ASSOCSTR, ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
        ASSOCSTR_PROGID, AssocQueryStringW, SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
        SHDeleteKeyW,
    };

    use super::{Associations, Handler, Opener, WindowsAssociations};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn checked(status: u32) -> io::Result<()> {
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    }

    /// A key opened for reading, closed when dropped.
    struct OpenKey(HKEY);

    impl OpenKey {
        fn read(key: &str) -> Option<Self> {
            let key = wide(key);
            let mut handle: HKEY = ptr::null_mut();
            // SAFETY: the name is NUL-terminated and outlives the call, which writes the handle on success.
            let status =
                unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_READ, &mut handle) };
            (status == ERROR_SUCCESS).then_some(Self(handle))
        }
    }

    impl Drop for OpenKey {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by `read` and is closed once.
            unsafe { RegCloseKey(self.0) };
        }
    }

    impl Associations for WindowsAssociations {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            let key = wide(key);
            let name = wide(name);
            let mut size = 0u32;
            // SAFETY: the key and name are NUL-terminated and live through both calls; the first only reads the
            // size, and the second writes at most `size` bytes into `data`, which has that many.
            unsafe {
                let status = RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut size,
                );
                if status != ERROR_SUCCESS {
                    return None;
                }
                let mut data = vec![0u16; (size as usize).div_ceil(2)];
                let status = RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    RRF_RT_REG_SZ,
                    ptr::null_mut(),
                    data.as_mut_ptr().cast(),
                    &mut size,
                );
                if status != ERROR_SUCCESS {
                    return None;
                }
                let text: Vec<u16> = data
                    .into_iter()
                    .take_while(|&character| character != 0)
                    .collect();
                Some(String::from_utf16_lossy(&text))
            }
        }

        fn key_exists(&self, key: &str) -> bool {
            OpenKey::read(key).is_some()
        }

        fn is_empty(&self, key: &str) -> bool {
            let Some(open) = OpenKey::read(key) else {
                return true;
            };
            let (mut subkeys, mut values) = (0u32, 0u32);
            // SAFETY: the handle is open; only the two counts are asked for, the other pointers are null.
            let status = unsafe {
                RegQueryInfoKeyW(
                    open.0,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null(),
                    &mut subkeys,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut values,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            status == ERROR_SUCCESS && subkeys == 0 && values == 0
        }

        fn set(&self, key: &str, name: &str, data: &str) -> io::Result<()> {
            let key = wide(key);
            let name = wide(name);
            let data = wide(data);
            let mut handle: HKEY = ptr::null_mut();
            // SAFETY: the strings are NUL-terminated and outlive the calls; the handle is closed after the write.
            unsafe {
                checked(RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    0,
                    ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE,
                    ptr::null(),
                    &mut handle,
                    ptr::null_mut(),
                ))?;
                let written = checked(RegSetValueExW(
                    handle,
                    name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    (data.len() * 2) as u32,
                ));
                RegCloseKey(handle);
                written
            }
        }

        fn remove_value(&self, key: &str, name: &str) -> io::Result<()> {
            let key = wide(key);
            let name = wide(name);
            // SAFETY: the strings are NUL-terminated and outlive the call.
            let status =
                unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            checked(status)
        }

        fn remove_key(&self, key: &str) -> io::Result<()> {
            let key = wide(key);
            // SAFETY: the name is NUL-terminated and outlives the call, which deletes the key and everything under it.
            let status = unsafe { SHDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr()) };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            checked(status)
        }

        fn opener(&self, handler: Handler) -> Option<Opener> {
            let flags = match handler {
                Handler::Magnet => ASSOCF_IS_PROTOCOL,
                Handler::TorrentFiles => ASSOCF_NONE,
            };
            let association = handler.association();
            let executable = query(flags, ASSOCSTR_EXECUTABLE, association)?;
            Some(Opener {
                executable,
                name: query(flags, ASSOCSTR_FRIENDLYAPPNAME, association),
                prog_id: query(flags, ASSOCSTR_PROGID, association),
            })
        }

        fn changed(&self) {
            // SAFETY: SHCNE_ASSOCCHANGED takes no items.
            unsafe {
                SHChangeNotify(
                    SHCNE_ASSOCCHANGED as i32,
                    SHCNF_IDLIST,
                    ptr::null(),
                    ptr::null(),
                )
            };
        }
    }

    /// One string Windows tells of an association, honoring the user's choice.
    fn query(flags: u32, what: ASSOCSTR, association: &str) -> Option<String> {
        let association = wide(association);
        let verb = wide("open");
        let mut length = 1024u32;
        let mut output = vec![0u16; length as usize];
        // SAFETY: the strings are NUL-terminated; `output` has `length` characters, which the call writes at most.
        let result = unsafe {
            AssocQueryStringW(
                flags,
                what,
                association.as_ptr(),
                verb.as_ptr(),
                output.as_mut_ptr(),
                &mut length,
            )
        };
        if result != 0 {
            return None;
        }
        let text: Vec<u16> = output
            .into_iter()
            .take_while(|&character| character != 0)
            .collect();
        (!text.is_empty()).then(|| String::from_utf16_lossy(&text))
    }
}

/// Elsewhere (the core's tests on Linux), there's nothing to register with.
#[cfg(not(windows))]
impl Associations for WindowsAssociations {
    fn get(&self, _key: &str, _name: &str) -> Option<String> {
        None
    }

    fn key_exists(&self, _key: &str) -> bool {
        false
    }

    fn is_empty(&self, _key: &str) -> bool {
        true
    }

    fn set(&self, _key: &str, _name: &str, _data: &str) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    fn remove_value(&self, _key: &str, _name: &str) -> io::Result<()> {
        Ok(())
    }

    fn remove_key(&self, _key: &str) -> io::Result<()> {
        Ok(())
    }

    fn opener(&self, _handler: Handler) -> Option<Opener> {
        None
    }

    fn changed(&self) {}
}

/// The current user's registry as a map, and what Windows opens each with as a test says.
#[cfg(test)]
pub(crate) mod fake {
    use std::collections::{BTreeMap, HashMap};
    use std::io;

    use super::{Associations, Handler, Opener};
    use crate::sync::lock;

    #[derive(Default)]
    pub struct FakeAssociations {
        /// Values by key (in lowercase, as the registry ignores case), then by name.
        pub keys: std::sync::Mutex<BTreeMap<String, BTreeMap<String, String>>>,
        pub openers: std::sync::Mutex<HashMap<&'static str, Opener>>,
    }

    impl FakeAssociations {
        /// Every value, as "key | name = data" ("(Default)" for a key's default value), for a test to compare.
        pub fn values(&self) -> Vec<String> {
            lock(&self.keys)
                .iter()
                .flat_map(|(key, values)| {
                    values.iter().map(move |(name, data)| {
                        let name = if name.is_empty() { "(Default)" } else { name };
                        format!("{key} | {name} = {data}")
                    })
                })
                .collect()
        }

        /// The keys left, values or not.
        pub fn keys_left(&self) -> Vec<String> {
            lock(&self.keys).keys().cloned().collect()
        }
    }

    fn below(key: &str, other: &str) -> bool {
        other == key || other.starts_with(&format!("{key}\\"))
    }

    impl Associations for FakeAssociations {
        fn get(&self, key: &str, name: &str) -> Option<String> {
            lock(&self.keys)
                .get(&key.to_lowercase())
                .and_then(|values| values.get(name).cloned())
        }

        fn key_exists(&self, key: &str) -> bool {
            let key = key.to_lowercase();
            lock(&self.keys).keys().any(|other| below(&key, other))
        }

        fn is_empty(&self, key: &str) -> bool {
            let key = key.to_lowercase();
            let keys = lock(&self.keys);
            keys.get(&key).is_none_or(|values| values.is_empty())
                && !keys.keys().any(|other| other != &key && below(&key, other))
        }

        fn set(&self, key: &str, name: &str, data: &str) -> io::Result<()> {
            lock(&self.keys)
                .entry(key.to_lowercase())
                .or_default()
                .insert(name.to_owned(), data.to_owned());
            Ok(())
        }

        fn remove_value(&self, key: &str, name: &str) -> io::Result<()> {
            if let Some(values) = lock(&self.keys).get_mut(&key.to_lowercase()) {
                values.remove(name);
            }
            Ok(())
        }

        fn remove_key(&self, key: &str) -> io::Result<()> {
            let key = key.to_lowercase();
            lock(&self.keys).retain(|other, _| !below(&key, other));
            Ok(())
        }

        fn opener(&self, handler: Handler) -> Option<Opener> {
            lock(&self.openers).get(handler.association()).cloned()
        }

        fn changed(&self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeAssociations;
    use super::*;

    const EXE: &str = r"C:\Users\Someone\AppData\Local\Tsundoku\Tsundoku.exe";
    const PORTABLE: &str = r"E:\Tsundoku\Tsundoku.exe";

    fn exe() -> PathBuf {
        PathBuf::from(EXE)
    }

    #[test]
    fn writes_its_own_keys_and_removes_exactly_those() {
        let registry = FakeAssociations::default();
        register(&registry, Handler::Magnet, &exe()).unwrap();
        let command = format!("\"{EXE}\" \"%1\"");
        let icon = format!("{EXE},0");
        assert_eq!(
            registry.values(),
            [
                r"software\classes\magnet | (Default) = URL:Magnet Link".to_owned(),
                r"software\classes\magnet | URL Protocol = ".to_owned(),
                format!(r"software\classes\magnet\defaulticon | (Default) = {icon}"),
                format!(r"software\classes\magnet\shell\open\command | (Default) = {command}"),
                r"software\classes\tsundoku.magnet | (Default) = Magnet Link".to_owned(),
                r"software\classes\tsundoku.magnet | URL Protocol = ".to_owned(),
                format!(r"software\classes\tsundoku.magnet\defaulticon | (Default) = {icon}"),
                format!(r"software\classes\tsundoku.magnet\shell\open\command | (Default) = {command}"),
                r"software\registeredapplications | Tsundoku = Software\Tsundoku\Capabilities".to_owned(),
                format!(r"software\tsundoku | MagnetScheme = {command}"),
                r"software\tsundoku\capabilities | ApplicationDescription = Downloads videos, posts and torrents, and remembers what you already have.".to_owned(),
                r"software\tsundoku\capabilities | ApplicationName = Tsundoku".to_owned(),
                r"software\tsundoku\capabilities\urlassociations | magnet = Tsundoku.Magnet".to_owned(),
            ],
            "the scheme taken, as no other program has it"
        );
        assert_eq!(holder(&registry, Handler::Magnet), Some(exe()));
        unregister(&registry, Handler::Magnet, &exe()).unwrap();
        assert_eq!(registry.values(), Vec::<String>::new());
        assert!(lock_keys_empty(&registry));
    }

    /// Nothing of Tsundoku's is left: only `RegisteredApplications` itself, which other apps share, empty.
    fn lock_keys_empty(registry: &FakeAssociations) -> bool {
        registry.values().is_empty()
            && registry
                .keys_left()
                .iter()
                .all(|key| key == r"software\registeredapplications")
    }

    #[test]
    fn leaves_another_programs_scheme_and_file_type_alone() {
        let registry = FakeAssociations::default();
        let prism = r#""C:\Users\Someone\AppData\Local\Prism\prism.exe" "%1""#;
        registry.set(MAGNET_SCHEME, "", "URL:Magnet link").unwrap();
        registry.set(MAGNET_SCHEME_COMMAND, "", prism).unwrap();
        registry.set(TORRENT_TYPE, "", "BitTorrent file").unwrap();
        registry.set(TORRENT_OPEN_WITH, "Torrent File", "").unwrap();
        let theirs = registry.values();

        register(&registry, Handler::Magnet, &exe()).unwrap();
        register(&registry, Handler::TorrentFiles, &exe()).unwrap();
        assert_eq!(
            registry.get(MAGNET_SCHEME_COMMAND, "").as_deref(),
            Some(prism)
        );
        assert_eq!(registry.get(APP_KEY, MAGNET_SCHEME_RECORD), None);
        assert_eq!(
            registry.get(TORRENT_TYPE, "").as_deref(),
            Some("BitTorrent file")
        );
        assert_eq!(
            registry
                .get(TORRENT_OPEN_WITH, "Tsundoku.Torrent")
                .as_deref(),
            Some("")
        );

        unregister(&registry, Handler::Magnet, &exe()).unwrap();
        unregister(&registry, Handler::TorrentFiles, &exe()).unwrap();
        assert_eq!(
            registry.values(),
            theirs,
            "theirs as they were, nothing of Tsundoku's left"
        );
    }

    #[test]
    fn takes_a_file_type_nobody_holds_and_gives_it_back() {
        let registry = FakeAssociations::default();
        register(&registry, Handler::TorrentFiles, &exe()).unwrap();
        assert_eq!(
            registry.get(TORRENT_TYPE, "").as_deref(),
            Some("Tsundoku.Torrent")
        );
        assert_eq!(
            registry
                .get(
                    r"Software\Tsundoku\Capabilities\FileAssociations",
                    ".torrent"
                )
                .as_deref(),
            Some("Tsundoku.Torrent")
        );
        unregister(&registry, Handler::TorrentFiles, &exe()).unwrap();
        assert!(lock_keys_empty(&registry), "{:?}", registry.values());
    }

    #[test]
    fn a_scheme_another_program_took_since_stays_theirs() {
        let registry = FakeAssociations::default();
        register(&registry, Handler::Magnet, &exe()).unwrap();
        let qbittorrent = r#""C:\Program Files\qBittorrent\qbittorrent.exe" "%1""#;
        registry
            .set(MAGNET_SCHEME_COMMAND, "", qbittorrent)
            .unwrap();
        unregister(&registry, Handler::Magnet, &exe()).unwrap();
        assert_eq!(
            registry.get(MAGNET_SCHEME_COMMAND, "").as_deref(),
            Some(qbittorrent)
        );
        assert_eq!(registry.get(APP_KEY, MAGNET_SCHEME_RECORD), None);
        assert!(!registry.key_exists(r"Software\Classes\Tsundoku.Magnet"));
    }

    #[test]
    fn one_switch_off_keeps_the_others_registration() {
        let registry = FakeAssociations::default();
        register(&registry, Handler::Magnet, &exe()).unwrap();
        register(&registry, Handler::TorrentFiles, &exe()).unwrap();
        unregister(&registry, Handler::Magnet, &exe()).unwrap();
        assert_eq!(
            registry
                .get(REGISTERED_APPLICATIONS, REGISTERED_NAME)
                .as_deref(),
            Some(CAPABILITIES)
        );
        assert!(!registry.key_exists(r"Software\Tsundoku\Capabilities\URLAssociations"));
        assert!(registry.key_exists(r"Software\Classes\Tsundoku.Torrent"));
        unregister(&registry, Handler::TorrentFiles, &exe()).unwrap();
        assert!(lock_keys_empty(&registry), "{:?}", registry.values());
    }

    #[test]
    fn another_copys_registration_is_that_copys() {
        let registry = FakeAssociations::default();
        register(&registry, Handler::Magnet, Path::new(PORTABLE)).unwrap();
        let portable = registry.values();
        unregister(&registry, Handler::Magnet, &exe()).unwrap();
        assert_eq!(
            registry.values(),
            portable,
            "turned off here, the portable copy keeps it"
        );

        // A copy that registers takes it, as at its start, the scheme Tsundoku wrote included.
        register(&registry, Handler::Magnet, &exe()).unwrap();
        assert_eq!(holder(&registry, Handler::Magnet), Some(exe()));
        assert_eq!(
            registry.get(MAGNET_SCHEME_COMMAND, ""),
            Some(command_for(&exe()))
        );
        // Moved: the same copy elsewhere puts its own path back.
        register(&registry, Handler::Magnet, Path::new(PORTABLE)).unwrap();
        assert_eq!(
            holder(&registry, Handler::Magnet),
            Some(PathBuf::from(PORTABLE))
        );
    }

    fn opener(executable: &str, name: Option<&str>, prog_id: Option<&str>) -> Option<Opener> {
        Some(Opener {
            executable: executable.to_owned(),
            name: name.map(str::to_owned),
            prog_id: prog_id.map(str::to_owned),
        })
    }

    #[test]
    fn says_who_opens_them() {
        assert_eq!(opened_by(None, &exe()), OpenedBy::Nobody);
        assert_eq!(
            opened_by(
                opener(
                    r"C:\WINDOWS\system32\OpenWith.exe",
                    Some("Pick an app"),
                    Some("Undecided")
                ),
                &exe()
            ),
            OpenedBy::WindowsAsks
        );
        assert_eq!(
            opened_by(
                opener(
                    &EXE.to_uppercase(),
                    Some("Tsundoku"),
                    Some("Tsundoku.Magnet")
                ),
                &exe()
            ),
            OpenedBy::ThisCopy,
            "paths compare as Windows does"
        );
        assert_eq!(
            opened_by(
                opener(PORTABLE, Some("Tsundoku"), Some("Tsundoku.Torrent")),
                &exe()
            ),
            OpenedBy::OtherCopy {
                path: PORTABLE.to_owned()
            }
        );
        assert_eq!(
            opened_by(
                opener(
                    r"D:\Apps\qBittorrent\qbittorrent.exe",
                    Some("qBittorrent - A Bittorrent Client"),
                    Some("qBittorrent.File.Torrent")
                ),
                &exe()
            ),
            OpenedBy::OtherApp {
                name: "qBittorrent - A Bittorrent Client".to_owned()
            }
        );
        assert_eq!(
            opened_by(opener(r"C:\Tools\prism.exe", None, Some("magnet")), &exe()),
            OpenedBy::OtherApp {
                name: "prism".to_owned()
            }
        );
    }

    #[test]
    fn takes_a_magnet_link_or_an_existing_file_and_nothing_else() {
        let args = |argument: &str| vec![EXE.to_owned(), argument.to_owned()];
        let magnet = "magnet:?xt=urn:btih:e4f19cf636409b72571766c2ae89c98fc21a109d&dn=Ubuntu";
        assert_eq!(
            opened_in(&args(magnet)),
            Some(Opened::Magnet(magnet.to_owned()))
        );
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("Ubuntu.torrent");
        std::fs::write(&file, b"d4:infoe").unwrap();
        assert_eq!(
            opened_in(&args(&file.display().to_string())),
            Some(Opened::File(file.clone()))
        );
        for junk in [
            "magnet:?dn=No+Hash",
            "https://example.com/a.torrent",
            "--in-tray",
            "tsundoku://add?url=x",
            "Ubuntu.torrent",
            r"C:\Nowhere\missing.torrent",
            "",
        ] {
            assert_eq!(opened_in(&args(junk)), None, "{junk}");
        }
        assert_eq!(
            opened_in(&args(&folder.path().display().to_string())),
            None,
            "a folder"
        );
        assert_eq!(opened_in(&[EXE.to_owned()]), None);
        assert_eq!(
            opened_in(&[EXE.to_owned(), magnet.to_owned(), magnet.to_owned()]),
            None,
            "one argument only"
        );
    }
}
