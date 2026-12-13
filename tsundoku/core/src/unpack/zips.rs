//! Zip archives, through the `zip` crate: deflate (and deflate64, bzip2), with ZipCrypto's or AES's password.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

use zip::ZipArchive;
use zip::result::ZipError;

use super::files::{Output, from_local_time};
use super::joined::Joined;
use super::{ArchiveEntry, Failure, Listing};

/// Whether pieces of a zip ("Album.zip.001"…) open as one: its directory, at its end, is there.
pub(super) fn opens(parts: &[&Path]) -> bool {
    Joined::open(parts)
        .ok()
        .is_some_and(|joined| ZipArchive::new(joined).is_ok())
}

fn open(parts: &[&Path]) -> Result<ZipArchive<Joined>, Failure> {
    let joined = Joined::open(parts).map_err(|error| Failure::read(&error))?;
    ZipArchive::new(joined).map_err(failure)
}

/// What it holds. Its directory isn't encrypted, so this never needs the password.
pub(super) fn list(parts: &[&Path]) -> Result<Listing, Failure> {
    let mut archive = open(parts)?;
    let mut listing = Listing::default();
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(failure)?;
        if entry.is_file() {
            listing.bytes = listing.bytes.saturating_add(entry.size());
        }
    }
    Ok(listing)
}

/// Lists every entry inside a ZIP/CBZ archive, verifying `password` when any file entry is encrypted.
pub(super) fn list_entries(
    parts: &[&Path],
    password: Option<&str>,
) -> Result<Vec<ArchiveEntry>, Failure> {
    let mut archive = open(parts)?;
    let mut entries = Vec::with_capacity(archive.len());
    let mut first_encrypted: Option<usize> = None;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(failure)?;
        let is_dir = entry.is_dir();
        let is_symlink = entry.is_symlink();
        let path = entry
            .name()
            .map(|name| name.into_owned())
            .map_err(failure)?;
        let size = entry.size();
        if !is_dir && !is_symlink && first_encrypted.is_none() && entry.encrypted() {
            first_encrypted = Some(index);
        }
        let entry_index = u32::try_from(index)
            .map_err(|_| Failure::Unsupported("too many archive entries".to_owned()))?;
        entries.push(ArchiveEntry {
            index: entry_index,
            path,
            size,
            is_dir,
            is_symlink,
        });
    }
    if let Some(encrypted_index) = first_encrypted {
        let mut file = match password {
            Some(pw) => archive.by_index_decrypt(encrypted_index, pw.as_bytes()),
            None => archive.by_index(encrypted_index),
        }
        .map_err(failure)?;
        let mut probe = [0_u8; 1];
        if let Err(error) = file.read(&mut probe) {
            if password.is_some() {
                return Err(Failure::WrongPassword);
            }
            return Err(Failure::read(&error));
        }
    }
    Ok(entries)
}

/// Reads a single ZIP/CBZ entry's decompressed bytes into memory, bounded at `max_bytes`.
pub(super) fn read_entry(
    parts: &[&Path],
    entry_index: u32,
    password: Option<&str>,
    max_bytes: u64,
) -> Result<Vec<u8>, Failure> {
    let mut archive = open(parts)?;
    let index = entry_index as usize;
    let mut file = match password {
        Some(pw) => archive.by_index_decrypt(index, pw.as_bytes()),
        None => archive.by_index(index),
    }
    .map_err(failure)?;
    if file.is_dir() || file.is_symlink() {
        return Err(Failure::Unsupported(
            "selected entry is not a regular file".to_owned(),
        ));
    }
    if file.size() > max_bytes {
        return Err(Failure::Unsupported(format!(
            "entry exceeds {max_bytes} bytes"
        )));
    }
    let capacity = usize::try_from(file.size().min(max_bytes)).unwrap_or(0);
    let mut out = Vec::with_capacity(capacity);
    let mut limited = (&mut file).take(max_bytes.saturating_add(1));
    limited
        .read_to_end(&mut out)
        .map_err(|error| map_read_error(error, password.is_some()))?;
    if out.len() as u64 > max_bytes {
        return Err(Failure::Unsupported(format!(
            "entry exceeds {max_bytes} bytes"
        )));
    }
    Ok(out)
}

/// Streams a single ZIP/CBZ entry directly to `dest` via a temporary `.part` file.
pub(super) fn extract_entry_to(
    parts: &[&Path],
    entry_index: u32,
    password: Option<&str>,
    dest: &Path,
) -> Result<u64, Failure> {
    let mut archive = open(parts)?;
    let index = entry_index as usize;
    let mut file = match password {
        Some(pw) => archive.by_index_decrypt(index, pw.as_bytes()),
        None => archive.by_index(index),
    }
    .map_err(failure)?;
    if file.is_dir() || file.is_symlink() {
        return Err(Failure::Unsupported(
            "selected entry is not a regular file".to_owned(),
        ));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|error| Failure::write(dest, &error))?;
    }
    let part = dest.with_extension("part");
    let copied = (|| -> Result<u64, Failure> {
        let mut out = File::create(&part).map_err(|error| Failure::write(&part, &error))?;
        let written = io::copy(&mut file, &mut out)
            .map_err(|error| map_read_error(error, password.is_some()))?;
        out.sync_all()
            .map_err(|error| Failure::write(&part, &error))?;
        Ok(written)
    })();
    match copied {
        Ok(written) => {
            fs::rename(&part, dest).map_err(|error| {
                let _ = fs::remove_file(&part);
                Failure::write(dest, &error)
            })?;
            Ok(written)
        }
        Err(error) => {
            let _ = fs::remove_file(&part);
            Err(error)
        }
    }
}

fn map_read_error(error: io::Error, had_password: bool) -> Failure {
    if had_password && error.kind() == io::ErrorKind::InvalidData {
        Failure::WrongPassword
    } else {
        Failure::read(&error)
    }
}

pub(super) fn unpack(
    parts: &[&Path],
    password: Option<&str>,
    output: &mut Output,
) -> Result<(), Failure> {
    let mut archive = open(parts)?;
    for index in 0..archive.len() {
        if output.is_cancelled() {
            return Err(Failure::Cancelled);
        }
        let entry = match password {
            Some(password) => archive.by_index_decrypt(index, password.as_bytes()),
            None => archive.by_index(index),
        };
        let mut entry = entry.map_err(failure)?;
        let name = entry
            .name()
            .map(|name| name.into_owned())
            .map_err(failure)?;
        if entry.is_symlink() {
            output.leave_out(&name);
        } else if entry.is_dir() {
            output.directory(&name)?;
        } else {
            let modified = entry.last_modified().and_then(|date| {
                from_local_time(
                    date.year(),
                    u16::from(date.month()),
                    u16::from(date.day()),
                    u16::from(date.hour()),
                    u16::from(date.minute()),
                    u16::from(date.second()),
                )
            });
            output.file(&name, &mut entry, modified)?;
        }
    }
    Ok(())
}

fn failure(error: ZipError) -> Failure {
    match error {
        ZipError::InvalidPassword => Failure::WrongPassword,
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => Failure::NeedsPassword,
        ZipError::UnsupportedArchive(detail) => Failure::Unsupported(detail.to_owned()),
        ZipError::CompressionMethodNotSupported(method) => {
            Failure::Unsupported(format!("compression method {method}"))
        }
        ZipError::Io(error) => Failure::read(&error),
        other => Failure::Damaged(other.to_string()),
    }
}
