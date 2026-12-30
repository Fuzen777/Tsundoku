//! Installing the app's own copy of a tool from its official release.

use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use zip::ZipArchive;

use super::catalog::{Package, executable_name, spec};
use super::github::{GitHub, Release};
use super::locate::ffprobe_beside;
use super::{ToolError, ToolId, ToolStage, checksum};
use crate::cancel::CancelToken;
use crate::process;

/// The longest an install waits for the runs of the tool's old copy to end before giving up with `ToolError::InUse`.
const IN_USE_LIMIT: Duration = Duration::from_secs(5 * 60);
/// How often it looks again meanwhile.
const IN_USE_RECHECK: Duration = Duration::from_millis(500);
/// Brief pause before retrying a transient Windows `PermissionDenied` (`os error 5`) after a tool exits.
const PERMISSION_RETRY_DELAY: Duration = Duration::from_millis(50);

/// Downloads the tool from `release`, checks it against `expected` (the release's checksum, from `release_checksum`)
/// and puts it in its folder under `tools_folder`, in place of any older copy once nothing runs it.
pub(crate) fn install_release(
    id: ToolId,
    release: &Release,
    expected: &str,
    github: &GitHub,
    tools_folder: &Path,
    cancel: &CancelToken,
    report: &dyn Fn(ToolStage),
) -> Result<(), ToolError> {
    let tool = spec(id);
    let asset = release.asset(tool.release.asset)?;
    // One working folder per tool, since the first-run setup installs several at once.
    let download_folder = tools_folder.join(format!(".download-{}", tool.folder));
    let new_folder = tools_folder.join(format!(".new-{}", tool.folder));

    let installed = (|| {
        recreate_folder(&download_folder)?;
        let download_path = download_folder.join(&asset.name);
        let actual = github.download(
            &asset.browser_download_url,
            &download_path,
            cancel,
            |received, total| report(ToolStage::Downloading { received, total }),
        )?;

        report(ToolStage::Verifying);
        if actual != expected {
            return Err(ToolError::ChecksumMismatch);
        }

        report(ToolStage::Installing);
        recreate_folder(&new_folder)?;
        match tool.release.package {
            Package::Program => fs::rename(
                &download_path,
                new_folder.join(executable_name(tool.command)),
            )?,
            Package::Zip { keep } => extract_zip(&download_path, &new_folder, keep)?,
        }
        require_executables(id, &new_folder)?;
        replace_once_unused(
            &new_folder,
            &tools_folder.join(tool.folder),
            cancel,
            report,
            IN_USE_LIMIT,
        )
    })();

    let _ = fs::remove_dir_all(&download_folder);
    let _ = fs::remove_dir_all(&new_folder);
    installed
}

/// The SHA-256 the release lists for the tool's file, in lowercase hex.
pub(crate) fn release_checksum(
    id: ToolId,
    release: &Release,
    github: &GitHub,
    cancel: &CancelToken,
) -> Result<String, ToolError> {
    let source = &spec(id).release;
    let checksums = release.asset(source.checksums)?;
    let text = github.text(&checksums.browser_download_url, cancel)?;
    checksum::find(&text, source.asset).ok_or_else(|| ToolError::ChecksumMissing {
        file: source.asset.to_owned(),
    })
}

fn recreate_folder(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::create_dir_all(folder)
}

/// Extracts the files `keep` accepts into `destination`, side by side whatever their folder in the zip.
fn extract_zip(
    archive_path: &Path,
    destination: &Path,
    keep: fn(&Path) -> bool,
) -> Result<(), ToolError> {
    let damaged = |error: zip::result::ZipError| ToolError::Storage {
        detail: format!("the downloaded zip can't be read: {error}"),
    };
    let mut archive =
        ZipArchive::new(BufReader::new(File::open(archive_path)?)).map_err(damaged)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(damaged)?;
        // `enclosed_name` refuses paths that would escape the destination, such as "../file".
        let Some(entry_path) = entry.enclosed_name() else {
            continue;
        };
        if entry.is_dir() || !keep(&entry_path) {
            continue;
        }
        let Some(file_name) = entry_path.file_name() else {
            continue;
        };
        let mut output = File::create(destination.join(file_name))?;
        io::copy(&mut entry, &mut output)?;
    }
    Ok(())
}

/// Fails when the release didn't contain the tool's program (and, for ffmpeg, ffprobe).
fn require_executables(id: ToolId, folder: &Path) -> Result<(), ToolError> {
    let executable = folder.join(executable_name(spec(id).command));
    let mut required = vec![executable.clone()];
    if id == ToolId::Ffmpeg {
        required.push(ffprobe_beside(&executable));
    }
    match required.into_iter().find(|path| !path.is_file()) {
        Some(missing) => Err(ToolError::MissingFromRelease {
            file: missing
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        }),
        None => Ok(()),
    }
}

/// Puts `new_folder` in place of `target` once no program in `target` runs (a preview, a read or a download), so a
/// run is never left with its program swapped under it. Gives up with `ToolError::InUse` after `limit`.
fn replace_once_unused(
    new_folder: &Path,
    target: &Path,
    cancel: &CancelToken,
    report: &dyn Fn(ToolStage),
    limit: Duration,
) -> Result<(), ToolError> {
    let started = Instant::now();
    let mut waiting = false;
    loop {
        match process::unless_running_from(target, || replace_folder(new_folder, target)) {
            Some(Ok(())) => return Ok(()),
            Some(Err(error)) if error.kind() == io::ErrorKind::PermissionDenied => {
                if cancel.is_cancelled() {
                    return Err(ToolError::Cancelled);
                }
                if started.elapsed() >= limit {
                    return Err(error.into());
                }
                thread::sleep(PERMISSION_RETRY_DELAY);
                continue;
            }
            Some(Err(error)) => return Err(error.into()),
            None => {}
        }
        if cancel.is_cancelled() {
            return Err(ToolError::Cancelled);
        }
        if started.elapsed() >= limit {
            return Err(ToolError::InUse);
        }
        if !waiting {
            report(ToolStage::Waiting);
            waiting = true;
        }
        thread::sleep(IN_USE_RECHECK);
    }
}

/// Puts `new_folder` in place of `target`. The old copy is moved aside first and deleted after, or put back if the
/// new one can't take its place.
fn replace_folder(new_folder: &Path, target: &Path) -> io::Result<()> {
    let mut old_name = std::ffi::OsString::from(".old-");
    old_name.push(target.file_name().unwrap_or_default());
    let old_folder = target.with_file_name(old_name);
    let _ = fs::remove_dir_all(&old_folder);

    let had_old_copy = target.exists();
    if had_old_copy {
        fs::rename(target, &old_folder)?;
    }
    if let Err(error) = fs::rename(new_folder, target) {
        if had_old_copy {
            let _ = fs::rename(&old_folder, target);
        }
        return Err(error);
    }
    let _ = fs::remove_dir_all(&old_folder);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;
    use crate::tools::github::ReleaseAsset;
    use crate::tools::github::tests::{Answer, quick_client, serve};

    fn write_zip(path: &Path, entries: &[&str]) {
        let mut writer = ZipWriter::new(File::create(path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for name in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(name.as_bytes()).unwrap();
        }
        writer.finish().unwrap();
    }

    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn extracts_ffmpeg_flat_without_ffplay() {
        let folder = tempfile::tempdir().unwrap();
        let archive = folder.path().join("ffmpeg.zip");
        write_zip(
            &archive,
            &[
                "build/LICENSE.txt",
                "build/bin/avcodec-63.dll",
                "build/bin/ffmpeg.exe",
                "build/bin/ffplay.exe",
                "build/bin/ffprobe.exe",
                "build/doc/ffmpeg.html",
            ],
        );
        let destination = folder.path().join("ffmpeg");
        fs::create_dir(&destination).unwrap();

        let Package::Zip { keep } = &spec(ToolId::Ffmpeg).release.package else {
            panic!("ffmpeg comes as a zip");
        };
        extract_zip(&archive, &destination, *keep).unwrap();

        assert_eq!(
            names_in(&destination),
            ["avcodec-63.dll", "ffmpeg.exe", "ffprobe.exe"]
        );
        assert_eq!(
            fs::read(destination.join("ffmpeg.exe")).unwrap(),
            b"build/bin/ffmpeg.exe"
        );
        require_executables(ToolId::Ffmpeg, &destination).unwrap();
    }

    #[test]
    fn reports_a_missing_program() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("ffmpeg.exe"), b"").unwrap();
        let error = require_executables(ToolId::Ffmpeg, folder.path()).unwrap_err();
        assert_eq!(
            error,
            ToolError::MissingFromRelease {
                file: executable_name("ffprobe")
            }
        );
    }

    #[test]
    fn replaces_an_old_copy() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("deno");
        let new_folder = folder.path().join(".new-deno");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("old.txt"), b"old").unwrap();
        fs::create_dir(&new_folder).unwrap();
        fs::write(new_folder.join("new.txt"), b"new").unwrap();

        replace_folder(&new_folder, &target).unwrap();

        assert_eq!(names_in(&target), ["new.txt"]);
        assert_eq!(names_in(folder.path()), ["deno"]);
    }

    /// A program counted as running from `folder` for as long as the returned run lasts: a `cmd.exe` copied there,
    /// waiting on ping.
    #[cfg(windows)]
    fn run_from(folder: &Path) -> (CancelToken, thread::JoinHandle<()>) {
        let program = folder.join("cmd.exe");
        let shell = std::env::var_os("ComSpec").expect("Windows sets ComSpec");
        fs::copy(shell, &program).unwrap();
        let cancel = CancelToken::new();
        let run_cancel = cancel.clone();
        let runner = thread::spawn(move || {
            let command =
                process::ProgramCommand::new(program).args(["/d", "/c", "ping -n 30 127.0.0.1"]);
            let _ = process::run(&command, &run_cancel, None, |_| {});
        });
        while !process::is_running_from(folder) {
            thread::sleep(Duration::from_millis(10));
        }
        (cancel, runner)
    }

    #[cfg(windows)]
    #[test]
    fn waits_for_the_old_copy_to_stop_running() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("gallery-dl");
        let new_folder = folder.path().join(".new-gallery-dl");
        fs::create_dir(&target).unwrap();
        fs::create_dir(&new_folder).unwrap();
        fs::write(new_folder.join("new.txt"), b"new").unwrap();
        let (cancel_run, runner) = run_from(&target);
        let stages = std::sync::Mutex::new(Vec::new());
        let report = |stage| stages.lock().unwrap().push(stage);

        let error = replace_once_unused(
            &new_folder,
            &target,
            &CancelToken::new(),
            &report,
            Duration::from_millis(600),
        )
        .unwrap_err();
        assert_eq!(error, ToolError::InUse);
        assert_eq!(*stages.lock().unwrap(), [ToolStage::Waiting]);
        assert!(target.join("cmd.exe").is_file(), "the old copy stays");
        assert!(new_folder.join("new.txt").is_file());

        let cancel_install = CancelToken::new();
        cancel_install.cancel();
        let error = replace_once_unused(
            &new_folder,
            &target,
            &cancel_install,
            &report,
            Duration::from_secs(60),
        )
        .unwrap_err();
        assert_eq!(error, ToolError::Cancelled);

        cancel_run.cancel();
        runner.join().unwrap();
        replace_once_unused(
            &new_folder,
            &target,
            &CancelToken::new(),
            &report,
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(names_in(&target), ["new.txt"]);
    }

    #[test]
    fn never_installs_a_download_that_fails_its_checksum_or_never_comes() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("gallery-dl");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("old.txt"), b"old").unwrap();
        let install = |answer: Answer, checksum: &str| {
            let (address, _) = serve(&[answer; 3]);
            let release = Release {
                tag_name: "v1.0".into(),
                published_at: None,
                assets: vec![ReleaseAsset {
                    name: "gallery-dl.exe".into(),
                    size: 3,
                    browser_download_url: address,
                }],
            };
            install_release(
                ToolId::GalleryDl,
                &release,
                checksum,
                &quick_client(),
                folder.path(),
                &CancelToken::new(),
                &|_| {},
            )
        };

        assert_eq!(
            install(Answer::Body("new"), &"0".repeat(64)),
            Err(ToolError::ChecksumMismatch)
        );
        assert!(matches!(
            install(Answer::Status("504 Gateway Timeout"), &"0".repeat(64)),
            Err(ToolError::NotAnswering { .. })
        ));
        assert_eq!(names_in(&target), ["old.txt"], "the old copy stays");
        assert_eq!(names_in(folder.path()), ["gallery-dl"]);

        // SHA-256 of "new".
        let checksum = "11507a0e2f5e69d5dfa40a62a1bd7b6ee57e6bcd85c67c9b8431b36fff21c437";
        install(Answer::Body("new"), checksum).unwrap();
        assert_eq!(fs::read(target.join("gallery-dl.exe")).unwrap(), b"new");
    }

    #[test]
    fn installs_where_there_was_no_copy() {
        let folder = tempfile::tempdir().unwrap();
        let new_folder = folder.path().join(".new-deno");
        fs::create_dir(&new_folder).unwrap();
        replace_folder(&new_folder, &folder.path().join("deno")).unwrap();
        assert_eq!(names_in(folder.path()), ["deno"]);
    }
}
