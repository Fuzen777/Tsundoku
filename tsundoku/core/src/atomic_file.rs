//! Replacing a file's contents without ever leaving it half-written.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Tells apart the temporary files of writes happening at once.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Writes `contents` to a temporary file beside `path`, then renames it over `path`, so a crash mid-write leaves the
/// old file whole. Creates the folder if needed. Each write has a temporary file of its own, so two writing the same
/// file at once (two threads keeping the same torrent's metadata) both succeed, the last one's contents staying.
pub fn write_atomically(path: &Path, contents: &[u8]) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path has no folder"))?;
    fs::create_dir_all(folder)?;

    let mut temporary_name = path.file_name().unwrap_or_default().to_os_string();
    temporary_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    let temporary_path = folder.join(temporary_name);

    let written = File::create(&temporary_path).and_then(|mut file| {
        file.write_all(contents)?;
        file.sync_all()
    });
    // On Windows, rename replaces an existing file (MoveFileExW with MOVEFILE_REPLACE_EXISTING).
    let result = written.and_then(|()| fs::rename(&temporary_path, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary_path);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_file_and_leaves_no_temporary_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("nested").join("file.txt");

        write_atomically(&path, b"first").unwrap();
        write_atomically(&path, b"second").unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"second");
        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["file.txt"]);
    }

    #[test]
    fn writes_of_the_same_file_at_once_all_succeed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("same.torrent");
        let writers: Vec<_> = (0..8u8)
            .map(|writer| {
                let path = path.clone();
                std::thread::spawn(move || {
                    (0..20).all(|_| write_atomically(&path, &[writer; 64]).is_ok())
                })
            })
            .collect();
        for writer in writers {
            assert!(writer.join().unwrap(), "every write succeeded");
        }
        let kept = fs::read(&path).unwrap();
        assert!(
            kept.len() == 64 && kept.iter().all(|byte| *byte == kept[0]),
            "one writer's whole"
        );
        assert_eq!(
            fs::read_dir(folder.path()).unwrap().count(),
            1,
            "no temporary file left"
        );
    }
}
