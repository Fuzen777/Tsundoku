//! Downloads a .torrent file's files from one peer at an address given, to try seeding on this PC: a session on the
//! loopback address only, with no DHT, local discovery or port forwarding, so it reaches nothing but that peer, and a
//! download limit that holds on the loopback address too. It prints its progress every second until the files are
//! complete or the time is up.
//!
//! cargo run -p tsundoku-libtorrent --example download_from -- "C:\path\to\file.torrent" "C:\path\to\folder" 127.0.0.1:36245 [KB a second] [seconds]

use std::net::SocketAddr;
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use tsundoku_libtorrent::{Download, Phase, Session, Settings, read_file};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [torrent, folder, peer, rest @ ..] = arguments.as_slice() else {
        eprintln!(
            "Give the .torrent file, the folder to download into and the peer's address (127.0.0.1:36245), then \
             optionally a download limit in KB a second and how many seconds to go on."
        );
        return ExitCode::from(2);
    };
    let Ok(peer) = peer.parse::<SocketAddr>() else {
        eprintln!("{peer} isn't an address with a port.");
        return ExitCode::from(2);
    };
    let limit = rest
        .first()
        .and_then(|kilobytes| kilobytes.parse::<u64>().ok())
        .filter(|kilobytes| *kilobytes > 0)
        .map(|kilobytes| kilobytes * 1024);
    let seconds = rest
        .get(1)
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .unwrap_or(600);
    let metadata = match std::fs::read(torrent) {
        Ok(metadata) => metadata,
        Err(error) => {
            eprintln!("Couldn't read {torrent}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let files = match read_file(&metadata) {
        Ok(contents) => contents.files.len(),
        Err(error) => {
            eprintln!("It isn't a torrent: {error:?}");
            return ExitCode::FAILURE;
        }
    };
    let session = match Session::new(&Settings {
        listen_interfaces: "127.0.0.1:0".to_owned(),
        port_forwarding: false,
        dht: false,
        local_discovery: false,
        download_limit: limit,
        upload_limit: None,
        require_encryption: false,
        // On the loopback address the download limit holds only so.
        limit_local_peers: true,
    }) {
        Ok(session) => session,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let wanted = vec![true; files];
    if let Err(error) = session.start(&Download {
        key: 1,
        metadata: &metadata,
        folder: Path::new(folder),
        wanted: &wanted,
        trackers: &[],
        resume_data: None,
        upload_only: false,
    }) {
        eprintln!("It didn't start: {error}");
        return ExitCode::FAILURE;
    }
    let started = Instant::now();
    let mut connected_at = None;
    while started.elapsed() < Duration::from_secs(seconds) {
        thread::sleep(Duration::from_secs(1));
        let Some(status) = session.statuses().into_iter().next() else {
            continue;
        };
        // Once its own files are checked, it asks the peer.
        if connected_at.is_none() && !matches!(status.phase, Phase::Starting | Phase::Checking(_)) {
            session.connect_peer(1, peer);
            connected_at = Some(Instant::now());
        }
        println!(
            "{:>4} s {:?}: {} of {} bytes, {} KB/s from {} peers",
            started.elapsed().as_secs(),
            status.phase,
            status.done,
            status.wanted,
            status.download_rate / 1024,
            status.peers
        );
        if status.phase == Phase::Complete {
            session.close();
            return ExitCode::SUCCESS;
        }
        // The peer is asked again now and then, should it have let go.
        if status.peers == 0 && connected_at.is_some_and(|at| at.elapsed() > Duration::from_secs(5))
        {
            session.connect_peer(1, peer);
            connected_at = Some(Instant::now());
        }
    }
    session.close();
    eprintln!("Not complete after {seconds} seconds.");
    ExitCode::FAILURE
}
