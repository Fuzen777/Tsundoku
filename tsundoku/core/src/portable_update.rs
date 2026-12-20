//! Self-updating for portable copies (`Tsundoku.exe` beside `.portable.txt`) from signed GitHub Release ZIPs
//! (`portable-latest.json` + `Tsundoku-<version>-portable.zip`).
//!
//! Uses the exact same Minisign public key and signed-version trusted comment contract as `tauri-plugin-updater` so
//! portable copies verify authenticity before touching disk, extract only root-level `Tsundoku.exe` into
//! `Tsundoku.exe.new`, never alter `.portable.txt` or `data/`, and perform an atomic `.old` rename swap with rollback.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};
use reqwest::StatusCode;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;
use zip::ZipArchive;

use crate::app_info::compare_versions;

/// Latest portable release manifest published alongside `latest.json` on GitHub Releases.
pub const PORTABLE_MANIFEST_URL: &str =
    "https://github.com/Fuzen777/Tsundoku/releases/latest/download/portable-latest.json";

/// Platform key inside `portable-latest.json`.
pub const PORTABLE_PLATFORM_KEY: &str = "windows-x86_64";

/// Early-startup CLI flag passed when relaunching the swapped portable binary so it waits for the dying instance to
/// release the single-instance lock before starting.
pub const WAIT_FOR_PID_ARG_PREFIX: &str = "--wait-for-pid=";

/// Default Windows executable file name inside portable ZIP archives.
pub const EXE_NAME: &str = "Tsundoku.exe";

const MANIFEST_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_ZIP_BYTES: u64 = 512 * 1024 * 1024;
const MAX_EXE_BYTES: u64 = 512 * 1024 * 1024;
const PROGRESS_STEP_BYTES: u64 = 64 * 1024;
const WRITE_CHECK_PREFIX: &str = ".tsundoku-update-write-check.";

/// Verified metadata for a newer portable release announced by `portable-latest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PortableUpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub url: String,
    pub signature: String,
}

/// Download progress emitted while fetching a portable update ZIP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PortableUpdateProgress {
    #[ts(type = "number")]
    pub received: u64,
    #[ts(type = "number | null")]
    pub total: Option<u64>,
}

/// Errors produced by portable update checks, signature verification, extraction, or swapping.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PortableUpdateError {
    #[error("This copy is not running in portable mode.")]
    NotPortable,
    #[error("The portable folder ({folder}) is not writable: {detail}")]
    NotWritable { folder: String, detail: String },
    #[error("Couldn't reach the update server: {0}")]
    Network(String),
    #[error("Invalid portable update manifest: {0}")]
    InvalidManifest(String),
    #[error("Update signature verification failed: {0}")]
    InvalidSignature(String),
    #[error("Update signature is missing the signed version.")]
    MissingSignedVersion,
    #[error("Update signature version ({signed}) does not match announced version ({announced}).")]
    SignedVersionMismatch { signed: String, announced: String },
    #[error("Invalid portable update archive: {0}")]
    InvalidArchive(String),
    #[error("Couldn't replace Tsundoku.exe ({detail}). Rolled back: {rolled_back}.")]
    SwapFailed { detail: String, rolled_back: bool },
}

#[derive(Debug, Deserialize)]
struct PortableManifest {
    version: String,
    #[serde(default)]
    notes: Option<String>,
    #[serde(default)]
    pub_date: Option<String>,
    #[serde(default)]
    platforms: HashMap<String, PortablePlatform>,
}

#[derive(Debug, Deserialize)]
struct PortablePlatform {
    url: String,
    signature: String,
}

fn validate_url(url: &str, allow_http: bool) -> Result<(), PortableUpdateError> {
    let trimmed = url.trim();
    if trimmed.starts_with("https://") || (allow_http && trimmed.starts_with("http://")) {
        Ok(())
    } else {
        Err(PortableUpdateError::InvalidManifest(
            "update URL must use https://".to_owned(),
        ))
    }
}

/// Parses `portable-latest.json` and returns `Some(PortableUpdateInfo)` only when the announced version is newer than
/// `current_version` and includes a valid `windows-x86_64` artifact entry.
pub fn parse_update_for_current(
    manifest_json: &str,
    current_version: &str,
    allow_http: bool,
) -> Result<Option<PortableUpdateInfo>, PortableUpdateError> {
    let manifest: PortableManifest = serde_json::from_str(manifest_json)
        .map_err(|error| PortableUpdateError::InvalidManifest(error.to_string()))?;
    let version = manifest.version.trim();
    if version.is_empty() {
        return Err(PortableUpdateError::InvalidManifest(
            "manifest version is empty".to_owned(),
        ));
    }
    if compare_versions(version, current_version) != Ordering::Greater {
        return Ok(None);
    }
    let platform = manifest
        .platforms
        .get(PORTABLE_PLATFORM_KEY)
        .ok_or_else(|| {
            PortableUpdateError::InvalidManifest(format!(
                "missing platform entry '{PORTABLE_PLATFORM_KEY}'"
            ))
        })?;
    let url = platform.url.trim();
    let signature = platform.signature.trim();
    validate_url(url, allow_http)?;
    if signature.is_empty() {
        return Err(PortableUpdateError::InvalidManifest(
            "signature is empty".to_owned(),
        ));
    }
    let notes = manifest
        .notes
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    let pub_date = manifest
        .pub_date
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    Ok(Some(PortableUpdateInfo {
        version: version.to_owned(),
        notes,
        pub_date,
        url: url.to_owned(),
        signature: signature.to_owned(),
    }))
}

/// Checks `manifest_url` over HTTPS for a portable release newer than `current_version`.
pub fn check_manifest(
    manifest_url: &str,
    current_version: &str,
) -> Result<Option<PortableUpdateInfo>, PortableUpdateError> {
    check_manifest_inner(manifest_url, current_version, false)
}

fn check_manifest_inner(
    manifest_url: &str,
    current_version: &str,
    allow_http: bool,
) -> Result<Option<PortableUpdateInfo>, PortableUpdateError> {
    validate_url(manifest_url, allow_http)?;
    let client = Client::builder()
        .timeout(MANIFEST_TIMEOUT)
        .user_agent(format!("Tsundoku/{current_version}"))
        .build()
        .map_err(|error| PortableUpdateError::Network(error.to_string()))?;
    let response = client
        .get(manifest_url)
        .send()
        .map_err(|error| PortableUpdateError::Network(error.to_string()))?;
    if response.status() == StatusCode::NO_CONTENT {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(PortableUpdateError::Network(format!(
            "HTTP {}",
            response.status()
        )));
    }
    let body = response
        .text()
        .map_err(|error| PortableUpdateError::Network(error.to_string()))?;
    parse_update_for_current(&body, current_version, allow_http)
}

/// Verifies `folder` accepts creating and deleting files before spending bandwidth downloading an update archive.
pub fn check_folder_writable(folder: &Path) -> Result<(), PortableUpdateError> {
    let probe = folder.join(format!("{WRITE_CHECK_PREFIX}{}.tmp", std::process::id()));
    let mut file = File::create(&probe).map_err(|error| PortableUpdateError::NotWritable {
        folder: folder.display().to_string(),
        detail: error.to_string(),
    })?;
    let write_result = file.write_all(b"ok").and_then(|()| file.sync_all());
    drop(file);
    let _ = fs::remove_file(&probe);
    write_result.map_err(|error| PortableUpdateError::NotWritable {
        folder: folder.display().to_string(),
        detail: error.to_string(),
    })
}

fn decode_base64_utf8(encoded: &str, what: &str) -> Result<String, PortableUpdateError> {
    let bytes = STANDARD.decode(encoded.trim()).map_err(|error| {
        PortableUpdateError::InvalidSignature(format!("invalid {what}: {error}"))
    })?;
    String::from_utf8(bytes)
        .map_err(|error| PortableUpdateError::InvalidSignature(format!("invalid {what}: {error}")))
}

fn extract_signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .map(str::trim)
        .filter(|version| !version.is_empty())
}

/// Verifies a Minisign signature generated by `tauri signer sign --app-version <ver>` against Tauri's base64-encoded
/// public key and enforces that the signed version matches `announced_version`.
pub fn verify_minisign_signature(
    data: &[u8],
    signature_b64: &str,
    pubkey_b64: &str,
    announced_version: &str,
) -> Result<(), PortableUpdateError> {
    let pubkey_text = decode_base64_utf8(pubkey_b64, "public key")?;
    let public_key = PublicKey::decode(&pubkey_text)
        .map_err(|error| PortableUpdateError::InvalidSignature(error.to_string()))?;
    let sig_text = decode_base64_utf8(signature_b64, "signature")?;
    let signature = Signature::decode(&sig_text)
        .map_err(|error| PortableUpdateError::InvalidSignature(error.to_string()))?;

    public_key
        .verify(data, &signature, true)
        .map_err(|error| PortableUpdateError::InvalidSignature(error.to_string()))?;

    let signed_version = extract_signed_version(signature.trusted_comment())
        .ok_or(PortableUpdateError::MissingSignedVersion)?;
    if compare_versions(signed_version, announced_version) != Ordering::Equal {
        return Err(PortableUpdateError::SignedVersionMismatch {
            signed: signed_version.to_owned(),
            announced: announced_version.to_owned(),
        });
    }
    Ok(())
}

fn is_safe_archive_path(name: &str) -> bool {
    if name.contains(':') || name.starts_with('/') || name.starts_with('\\') {
        return false;
    }
    let normalized = name.replace('\\', "/");
    !normalized.split('/').any(|part| part == "..")
}

/// Safely validates every entry in `zip_bytes` (rejecting path traversal, absolute paths, drive prefixes, and
/// symlinks), then extracts only the single root-level `Tsundoku.exe` to `dest_staged_path`.
pub fn extract_exe_from_zip(
    zip_bytes: &[u8],
    dest_staged_path: &Path,
) -> Result<(), PortableUpdateError> {
    let mut archive = ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|error| PortableUpdateError::InvalidArchive(error.to_string()))?;

    let mut exe_index: Option<usize> = None;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| PortableUpdateError::InvalidArchive(error.to_string()))?;
        let raw_name = entry
            .name()
            .map_err(|error| PortableUpdateError::InvalidArchive(error.to_string()))?
            .into_owned();
        if !is_safe_archive_path(&raw_name) {
            return Err(PortableUpdateError::InvalidArchive(format!(
                "unsafe path in archive: {raw_name}"
            )));
        }
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(PortableUpdateError::InvalidArchive(format!(
                "unsafe path in archive: {raw_name}"
            )));
        };
        if entry.is_symlink() {
            return Err(PortableUpdateError::InvalidArchive(format!(
                "unexpected symlink in archive: {raw_name}"
            )));
        }
        if entry.is_file() {
            let components: Vec<Component<'_>> = enclosed.components().collect();
            if components.len() == 1
                && enclosed
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(EXE_NAME))
            {
                if exe_index.is_some() {
                    return Err(PortableUpdateError::InvalidArchive(
                        "archive contains multiple Tsundoku.exe entries".to_owned(),
                    ));
                }
                if entry.size() > MAX_EXE_BYTES {
                    return Err(PortableUpdateError::InvalidArchive(
                        "Tsundoku.exe exceeds maximum allowed size".to_owned(),
                    ));
                }
                exe_index = Some(index);
            }
        }
    }

    let index = exe_index.ok_or_else(|| {
        PortableUpdateError::InvalidArchive("archive does not contain root Tsundoku.exe".to_owned())
    })?;
    let entry = archive
        .by_index(index)
        .map_err(|error| PortableUpdateError::InvalidArchive(error.to_string()))?;

    let mut out = File::create(dest_staged_path)
        .map_err(|error| PortableUpdateError::InvalidArchive(error.to_string()))?;
    let mut limited = entry.take(MAX_EXE_BYTES + 1);
    let copied = std::io::copy(&mut limited, &mut out).map_err(|error| {
        let _ = fs::remove_file(dest_staged_path);
        PortableUpdateError::InvalidArchive(error.to_string())
    })?;
    if copied > MAX_EXE_BYTES {
        let _ = fs::remove_file(dest_staged_path);
        return Err(PortableUpdateError::InvalidArchive(
            "Tsundoku.exe exceeded maximum allowed size".to_owned(),
        ));
    }
    if let Err(error) = out.sync_all() {
        let _ = fs::remove_file(dest_staged_path);
        return Err(PortableUpdateError::InvalidArchive(error.to_string()));
    }
    Ok(())
}

/// Checks write access, downloads the signed portable ZIP with progress callbacks, verifies its Minisign signature and
/// signed version, and extracts `Tsundoku.exe` to `<portable_folder>/<exe_name>.new`.
pub fn download_and_stage_update(
    update: &PortableUpdateInfo,
    pubkey_b64: &str,
    portable_folder: &Path,
    exe_name: &str,
    on_progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, PortableUpdateError> {
    download_and_stage_update_inner(
        update,
        pubkey_b64,
        portable_folder,
        exe_name,
        false,
        on_progress,
    )
}

fn download_and_stage_update_inner(
    update: &PortableUpdateInfo,
    pubkey_b64: &str,
    portable_folder: &Path,
    exe_name: &str,
    allow_http: bool,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, PortableUpdateError> {
    check_folder_writable(portable_folder)?;
    validate_url(&update.url, allow_http)?;

    let client = Client::builder()
        .timeout(DOWNLOAD_TIMEOUT)
        .user_agent(format!("Tsundoku/{}", update.version))
        .build()
        .map_err(|error| PortableUpdateError::Network(error.to_string()))?;
    let mut response = client
        .get(&update.url)
        .send()
        .map_err(|error| PortableUpdateError::Network(error.to_string()))?;
    if !response.status().is_success() {
        return Err(PortableUpdateError::Network(format!(
            "HTTP {}",
            response.status()
        )));
    }
    let total = response.content_length();
    if let Some(len) = total
        && len > MAX_ZIP_BYTES
    {
        return Err(PortableUpdateError::InvalidArchive(
            "portable update archive exceeds maximum allowed size".to_owned(),
        ));
    }

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 32 * 1024];
    let mut received: u64 = 0;
    let mut last_reported: u64 = 0;
    loop {
        let read = response
            .read(&mut chunk)
            .map_err(|error| PortableUpdateError::Network(error.to_string()))?;
        if read == 0 {
            break;
        }
        received = received.saturating_add(read as u64);
        if received > MAX_ZIP_BYTES {
            return Err(PortableUpdateError::InvalidArchive(
                "portable update archive exceeded maximum allowed size".to_owned(),
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
        if received.saturating_sub(last_reported) >= PROGRESS_STEP_BYTES {
            last_reported = received;
            on_progress(received, total);
        }
    }
    if received != last_reported || received == 0 {
        on_progress(received, total);
    }

    verify_minisign_signature(&buffer, &update.signature, pubkey_b64, &update.version)?;

    let staged_path = portable_folder.join(format!("{exe_name}.new"));
    extract_exe_from_zip(&buffer, &staged_path)?;
    Ok(staged_path)
}

/// Atomically swaps `current_exe` out to `<exe_name>.<pid>-<ms>.old` and moves `staged_exe` into `current_exe`,
/// rolling back cleanly if moving `staged_exe` fails. Returns the `.old` backup path on success.
pub fn swap_executable(
    current_exe: &Path,
    staged_exe: &Path,
) -> Result<PathBuf, PortableUpdateError> {
    let parent = current_exe
        .parent()
        .ok_or_else(|| PortableUpdateError::SwapFailed {
            detail: "current executable has no parent folder".to_owned(),
            rolled_back: false,
        })?;
    let exe_name = current_exe
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(EXE_NAME);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let old_path = parent.join(format!("{exe_name}.{}-{stamp}.old", std::process::id()));

    fs::rename(current_exe, &old_path).map_err(|error| PortableUpdateError::SwapFailed {
        detail: format!("couldn't rename running executable: {error}"),
        rolled_back: false,
    })?;

    if let Err(error) = fs::rename(staged_exe, current_exe) {
        let rolled_back = fs::rename(&old_path, current_exe).is_ok();
        let _ = fs::remove_file(staged_exe);
        return Err(PortableUpdateError::SwapFailed {
            detail: format!("couldn't move staged executable into place: {error}"),
            rolled_back,
        });
    }
    Ok(old_path)
}

/// Restores `old_exe` back onto `current_exe` if relaunching the newly swapped binary fails.
pub fn rollback_swap(current_exe: &Path, old_exe: &Path) -> std::io::Result<()> {
    let _ = fs::remove_file(current_exe);
    fs::rename(old_exe, current_exe)
}

/// Removes leftover `.new`, `.old`, and write-check `.tmp` files from prior portable updates while ignoring any `.old`
/// binary still held open by a browser-extension helper process.
pub fn cleanup_stale_binaries(portable_folder: &Path, current_exe_name: &str) {
    let Ok(entries) = fs::read_dir(portable_folder) else {
        return;
    };
    let lower_exe = current_exe_name.to_ascii_lowercase();
    let new_name = format!("{lower_exe}.new");
    let old_name = format!("{lower_exe}.old");
    let old_prefix = format!("{lower_exe}.");
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let is_stale = lower == new_name
            || lower == old_name
            || (lower.starts_with(&old_prefix) && lower.ends_with(".old"))
            || (lower.starts_with(WRITE_CHECK_PREFIX) && lower.ends_with(".tmp"));
        if is_stale {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Parses `--wait-for-pid=<pid>` from command-line arguments.
pub fn parse_wait_for_pid_arg(args: &[String]) -> Option<u32> {
    args.iter().find_map(|arg| {
        arg.strip_prefix(WAIT_FOR_PID_ARG_PREFIX)?
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|pid| *pid > 0)
    })
}

/// Waits up to `timeout` for the previous portable instance (`pid`) to exit and release the single-instance lock.
#[cfg(windows)]
pub fn wait_for_parent_pid(pid: u32, timeout: Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: `OpenProcess` returns NULL if the process already exited or access is denied; valid handles are waited
    // on and closed immediately afterward.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return;
        }
        let _ = WaitForSingleObject(handle, ms);
        CloseHandle(handle);
    }
}

#[cfg(not(windows))]
pub fn wait_for_parent_pid(_pid: u32, _timeout: Duration) {}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    // Throwaway test-only Minisign keypair + signed ZIP generated solely for unit tests (private key discarded).
    const TEST_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDE0NThFMTAzQjJFRjkwNDYKUldSR2tPK3lBK0ZZRkVCelUvOVNMby9XRWxob0p3SUVGeitVYnp0ZWhub1hTSlBpb0t6dWNOY0cK";
    const TEST_ZIP_B64: &str = "UEsDBBQAAAAIAOa+lF1kpm3CCgAAAAgAAAANAAAALnBvcnRhYmxlLnR4dCvILypJTMpJBQBQSwMEFAAAAAgA5r6UXT6MAdoKAAAACAAAAAwAAABUc3VuZG9rdS5leGXzjZrAwMjEzAIAUEsBAhQAFAAAAAgA5r6UXWSmbcIKAAAACAAAAA0AAAAAAAAAAAAAAAAAAAAAAC5wb3J0YWJsZS50eHRQSwECFAAUAAAACADmvpRdPowB2goAAAAIAAAADAAAAAAAAAAAAAAAAAA1AAAAVHN1bmRva3UuZXhlUEsFBgAAAAACAAIAdQAAAGkAAAAAAA==";
    const TEST_SIG_V040: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSR2tPK3lBK0ZZRk9yMXBIdkc4cEt4c2k1bW83THY3TTlZVXZyZnFhejZ2MEhiRGhTWnZZV1lvSVJKYSt5bVdPcU90REkxV2t1b1lLYmRzOGR1b1YvNlVhZFZMSHJ0SXcwPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3ODA3MzE0CWZpbGU6dGVzdC56aXAJdmVyc2lvbjowLjQuMApQSk1wdjJybnJKY0VsemxnRlQvS1F0QVZNRTlIZ1psTHdhMjBCc2hWbFpZbURlakN6TXpiUVZLR09LQWU1ZFJyQ2NuVWZZRE1MTTJxVnNpUVlwMEtBUT09Cg==";
    const TEST_SIG_LEGACY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSR2tPK3lBK0ZZRlBzM1hhWHdDSkhqS0J5cnlCOTArZ1NQeGk0aitHN3d1c1BrVXBLcy9SQUNuUTlyQUtTZ3IxK0JtUzlNL2kxWDhyZW9Wdnkzd0hkQWNWcXlxYy9WbGdVPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3ODA3MzE2CWZpbGU6dGVzdC56aXAKZG9jWVRhL3AvaFlmZ1A3NTFvU1ArejBUNkRKVnBaQ1dZaVFwQzVjVzYyd0Q1MDRzUXRkWHA4VUVNckpML0dNeDRQdE43c0llSVNGeE1wcEpuMTZ2QUE9PQo=";
    const EXPECTED_EXE_BYTES: &[u8] = &[0x4D, 0x5A, 0x90, 0x00, 0x01, 0x02, 0x03, 0x04];

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn parses_manifest_and_compares_semver() {
        let manifest = r#"{
            "version": "0.4.0",
            "notes": "  ### Added\n\n- **New** - Something.  ",
            "pub_date": "2026-12-20T22:00:00Z",
            "platforms": {
                "windows-x86_64": {
                    "url": "https://example.com/Tsundoku-0.4.0-portable.zip",
                    "signature": "abc"
                }
            }
        }"#;
        let newer = parse_update_for_current(manifest, "0.3.2", false)
            .unwrap()
            .expect("newer version");
        assert_eq!(newer.version, "0.4.0");
        assert_eq!(
            newer.notes.as_deref(),
            Some("### Added\n\n- **New** - Something.")
        );

        assert_eq!(
            parse_update_for_current(manifest, "0.4.0", false).unwrap(),
            None
        );
        assert_eq!(
            parse_update_for_current(manifest, "0.5.0", false).unwrap(),
            None
        );

        let insecure = r#"{
            "version": "0.4.0",
            "platforms": {
                "windows-x86_64": {
                    "url": "http://example.com/Tsundoku-0.4.0-portable.zip",
                    "signature": "abc"
                }
            }
        }"#;
        assert!(matches!(
            parse_update_for_current(insecure, "0.3.2", false),
            Err(PortableUpdateError::InvalidManifest(_))
        ));
        assert!(
            parse_update_for_current(insecure, "0.3.2", true)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn verifies_minisign_signature_and_enforces_signed_version() {
        let zip_bytes = STANDARD.decode(TEST_ZIP_B64).unwrap();
        assert!(verify_minisign_signature(&zip_bytes, TEST_SIG_V040, TEST_PUBKEY, "0.4.0").is_ok());

        let mut tampered = zip_bytes.clone();
        tampered[0] ^= 0xFF;
        assert!(matches!(
            verify_minisign_signature(&tampered, TEST_SIG_V040, TEST_PUBKEY, "0.4.0"),
            Err(PortableUpdateError::InvalidSignature(_))
        ));

        let wrong_pubkey = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVBQUNBMkQ2QkQwQjUyNzIKUldSeVVndTkxcUtzNnR6cVNwZzZhQmxBZUE4Nm1zUmlwOVpiNTdMOXY5SHJjbzRjRnZrVHNydnYK";
        assert!(matches!(
            verify_minisign_signature(&zip_bytes, TEST_SIG_V040, wrong_pubkey, "0.4.0"),
            Err(PortableUpdateError::InvalidSignature(_))
        ));

        assert!(matches!(
            verify_minisign_signature(&zip_bytes, TEST_SIG_V040, TEST_PUBKEY, "0.9.9"),
            Err(PortableUpdateError::SignedVersionMismatch { signed, announced })
                if signed == "0.4.0" && announced == "0.9.9"
        ));

        assert!(matches!(
            verify_minisign_signature(&zip_bytes, TEST_SIG_LEGACY, TEST_PUBKEY, "0.4.0"),
            Err(PortableUpdateError::MissingSignedVersion)
        ));
    }

    #[test]
    fn extracts_only_root_exe_and_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let staged = dir.path().join("Tsundoku.exe.new");
        let zip_bytes = STANDARD.decode(TEST_ZIP_B64).unwrap();
        extract_exe_from_zip(&zip_bytes, &staged).unwrap();
        assert_eq!(fs::read(&staged).unwrap(), EXPECTED_EXE_BYTES);
        assert!(!dir.path().join(".portable.txt").exists());

        let traversal = make_zip(&[("../evil.exe", b"bad"), ("Tsundoku.exe", b"ok")]);
        assert!(matches!(
            extract_exe_from_zip(&traversal, &staged),
            Err(PortableUpdateError::InvalidArchive(_))
        ));

        let nested = make_zip(&[("sub/Tsundoku.exe", b"nested")]);
        assert!(matches!(
            extract_exe_from_zip(&nested, &staged),
            Err(PortableUpdateError::InvalidArchive(_))
        ));

        let missing = make_zip(&[(".portable.txt", b"marker")]);
        assert!(matches!(
            extract_exe_from_zip(&missing, &staged),
            Err(PortableUpdateError::InvalidArchive(_))
        ));
    }

    #[test]
    fn swaps_rolls_back_cleans_stale_files_and_parses_wait_pid() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Tsundoku.exe");
        let staged = dir.path().join("Tsundoku.exe.new");
        let marker = dir.path().join(".portable.txt");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&data_dir).unwrap();
        fs::write(&exe, b"old-bin").unwrap();
        fs::write(&staged, b"new-bin").unwrap();
        fs::write(&marker, b"keep").unwrap();
        fs::write(data_dir.join("settings.json"), b"{}").unwrap();

        let old_path = swap_executable(&exe, &staged).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new-bin");
        assert_eq!(fs::read(&old_path).unwrap(), b"old-bin");

        rollback_swap(&exe, &old_path).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"old-bin");

        // Missing staged binary fails swap and rolls old exe back cleanly.
        let missing_staged = dir.path().join("missing.new");
        let err = swap_executable(&exe, &missing_staged).unwrap_err();
        assert!(matches!(
            err,
            PortableUpdateError::SwapFailed {
                rolled_back: true,
                ..
            }
        ));
        assert_eq!(fs::read(&exe).unwrap(), b"old-bin");

        // Cleanup removes stale files without touching exe, marker, or data/.
        fs::write(dir.path().join("Tsundoku.exe.new"), b"stale").unwrap();
        fs::write(dir.path().join("Tsundoku.exe.123-456.old"), b"stale").unwrap();
        fs::write(dir.path().join("Tsundoku.exe.old"), b"stale").unwrap();
        fs::write(
            dir.path().join(".tsundoku-update-write-check.99.tmp"),
            b"ok",
        )
        .unwrap();
        cleanup_stale_binaries(dir.path(), "Tsundoku.exe");
        assert!(exe.exists());
        assert!(marker.exists());
        assert!(data_dir.join("settings.json").exists());
        assert!(!dir.path().join("Tsundoku.exe.new").exists());
        assert!(!dir.path().join("Tsundoku.exe.123-456.old").exists());
        assert!(!dir.path().join("Tsundoku.exe.old").exists());
        assert!(
            !dir.path()
                .join(".tsundoku-update-write-check.99.tmp")
                .exists()
        );

        assert_eq!(
            parse_wait_for_pid_arg(&["Tsundoku.exe".to_owned(), "--wait-for-pid=4242".to_owned()]),
            Some(4242)
        );
        assert_eq!(
            parse_wait_for_pid_arg(&["Tsundoku.exe".to_owned(), "--wait-for-pid=0".to_owned()]),
            None
        );
        assert_eq!(parse_wait_for_pid_arg(&["Tsundoku.exe".to_owned()]), None);
    }

    #[test]
    fn downloads_verifies_stages_and_swaps_from_mock_http_server() {
        let zip_bytes = STANDARD.decode(TEST_ZIP_B64).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let manifest = serde_json::json!({
            "version": "0.4.0",
            "notes": "### Added\n\n- **Portable** - Self update.",
            "platforms": {
                "windows-x86_64": {
                    "url": format!("http://{addr}/portable.zip"),
                    "signature": TEST_SIG_V040
                }
            }
        })
        .to_string();

        let server = thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req = [0u8; 1024];
                let n = stream.read(&mut req).unwrap();
                let first_line = String::from_utf8_lossy(&req[..n]);
                if first_line.starts_with("GET /portable-latest.json") {
                    let body = manifest.as_bytes();
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n",
                        body.len()
                    )
                    .unwrap();
                    stream.write_all(body).unwrap();
                } else {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/zip\r\nConnection: close\r\n\r\n",
                        zip_bytes.len()
                    )
                    .unwrap();
                    stream.write_all(&zip_bytes).unwrap();
                }
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("Tsundoku.exe");
        fs::write(&exe, b"old-binary").unwrap();

        let update = check_manifest_inner(
            &format!("http://{addr}/portable-latest.json"),
            "0.3.2",
            true,
        )
        .unwrap()
        .expect("update available");
        let mut last_received = 0;
        let staged = download_and_stage_update_inner(
            &update,
            TEST_PUBKEY,
            dir.path(),
            "Tsundoku.exe",
            true,
            |received, _total| {
                last_received = received;
            },
        )
        .unwrap();
        assert_eq!(
            last_received,
            STANDARD.decode(TEST_ZIP_B64).unwrap().len() as u64
        );

        let old = swap_executable(&exe, &staged).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), EXPECTED_EXE_BYTES);
        assert_eq!(fs::read(&old).unwrap(), b"old-binary");
        server.join().unwrap();
    }
}
