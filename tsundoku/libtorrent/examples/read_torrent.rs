//! Reads what a magnet link or a .torrent file holds, as the Torrents view does, and prints it: the torrent's hashes,
//! name, files and how long its peers took to answer. Nothing is downloaded or uploaded.
//!
//! cargo run -p tsundoku-libtorrent --example read_torrent -- "magnet:?xt=urn:btih:…" [seconds]
//! cargo run -p tsundoku-libtorrent --example read_torrent -- "C:\path\to\file.torrent"

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use tsundoku_libtorrent::{Contents, Session, Settings, read_file, version};

/// How long a magnet link's peers are given to send the metadata, unless the second argument says otherwise.
const DEFAULT_WAIT: Duration = Duration::from_secs(180);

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
    println!("libtorrent {}", version());
    let started = Instant::now();
    let read = if source.to_ascii_lowercase().starts_with("magnet:?") {
        // As the app's session runs, but listening on any free port and without port forwarding or local discovery.
        let session = match Session::new(&Settings {
            listen_interfaces: Settings::listening_on(0),
            port_forwarding: false,
            dht: true,
            local_discovery: false,
            download_limit: None,
            upload_limit: None,
            require_encryption: false,
            limit_local_peers: false,
        }) {
            Ok(session) => session,
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        };
        session.read_magnet(&source, wait, || false)
    } else {
        match std::fs::read(Path::new(&source)) {
            Ok(bytes) => read_file(&bytes),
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
                "Failed after {:.1} s: {error:?}",
                started.elapsed().as_secs_f64()
            );
            ExitCode::FAILURE
        }
    }
}

fn print_contents(contents: &Contents, took: Duration) {
    println!("Name: {}", contents.name);
    println!("v1 hash: {}", contents.v1.as_deref().unwrap_or("none"));
    println!("v2 hash: {}", contents.v2.as_deref().unwrap_or("none"));
    let bytes: u64 = contents.files.iter().map(|file| file.size).sum();
    println!(
        "{} files, {bytes} bytes{}",
        contents.files.len(),
        if contents.private { ", private" } else { "" }
    );
    for file in contents.files.iter().take(FILES_SHOWN) {
        println!("  {} ({} bytes)", file.path, file.size);
    }
    if contents.files.len() > FILES_SHOWN {
        println!("  … and {} more", contents.files.len() - FILES_SHOWN);
    }
    for tracker in &contents.trackers {
        println!("Tracker: {tracker}");
    }
    println!("Metadata: {} bytes", contents.torrent.len());
    println!("Took {:.1} s", took.as_secs_f64());
}
