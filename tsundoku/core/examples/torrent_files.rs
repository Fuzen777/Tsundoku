//! Reads what a magnet link or a .torrent file holds, as Pending would before anything is picked, and prints it: the
//! torrent's name, info hash, files and how long its peers took to answer. Nothing is downloaded or uploaded.
//!
//! cargo run -p tsundoku-core --features torrents --example torrent_files -- "magnet:?xt=urn:btih:…" [seconds]
//! cargo run -p tsundoku-core --features torrents --example torrent_files -- "C:\path\to\file.torrent"

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use tsundoku_core::torrents::{self, TorrentContents};

/// How long a magnet link's peers are given to send the metadata, unless the second argument says otherwise.
const DEFAULT_WAIT: Duration = Duration::from_secs(90);

/// The most files printed one by one.
const FILES_SHOWN: usize = 25;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let Some(source) = arguments.next() else {
        eprintln!(
            "Give a magnet link or a .torrent file, then optionally the seconds to wait for peers."
        );
        return ExitCode::from(2);
    };
    let wait = arguments
        .next()
        .and_then(|seconds| seconds.parse().ok())
        .map_or(DEFAULT_WAIT, Duration::from_secs);
    let started = Instant::now();
    let read = if torrents::is_magnet(&source) {
        if let Some(name) = torrents::magnet_name(&source) {
            println!("Reading \"{name}\"…");
        }
        // A read writes nothing there; the folder only has to exist.
        let work_folder = std::env::temp_dir().join("tsundoku-torrent-read");
        if let Err(error) = std::fs::create_dir_all(&work_folder) {
            eprintln!("Couldn't make {}: {error}", work_folder.display());
            return ExitCode::FAILURE;
        }
        torrents::read_magnet(&source, &work_folder, wait)
    } else {
        match std::fs::read(Path::new(&source)) {
            Ok(bytes) => torrents::contents_of_file(&bytes),
            Err(error) => {
                eprintln!("Couldn't read {source}: {error}");
                return ExitCode::FAILURE;
            }
        }
    };
    match read {
        Ok(contents) => {
            print_contents(&contents, started.elapsed());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!(
                "Failed after {:.1} s: {error}",
                started.elapsed().as_secs_f64()
            );
            ExitCode::FAILURE
        }
    }
}

fn print_contents(contents: &TorrentContents, took: Duration) {
    println!("Name: {}", contents.name);
    println!("Info hash: {}", contents.info_hash);
    println!(
        "{} files, {} bytes{}",
        contents.files.len(),
        contents.bytes,
        if contents.private { ", private" } else { "" }
    );
    for file in contents.files.iter().take(FILES_SHOWN) {
        println!("  {} ({} bytes)", file.path, file.size);
    }
    if contents.files.len() > FILES_SHOWN {
        println!("  … and {} more", contents.files.len() - FILES_SHOWN);
    }
    println!("Metadata: {} bytes", contents.torrent.len());
    println!("Took {:.1} s", took.as_secs_f64());
}
