//! Makes a .torrent file of a folder (or of one file), hashed by libtorrent, to try the app on this PC: private, with no
//! tracker, so nothing outside this PC ever hears of it, and its download can only find its files already in its folder
//! (checking them finishes it at once).
//!
//! cargo run -p tsundoku-libtorrent --example make_torrent -- "C:\path\to\folder" "C:\path\to\out.torrent" [v1|v2|hybrid]

use std::path::Path;
use std::process::ExitCode;

use tsundoku_libtorrent::{Kind, make_torrent, read_file};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [folder, out, rest @ ..] = arguments.as_slice() else {
        eprintln!(
            "Give the folder, then the .torrent file to write, then optionally v1, v2 or hybrid."
        );
        return ExitCode::from(2);
    };
    let kind = match rest.first().map(String::as_str) {
        Some("v1") => Kind::V1,
        Some("v2") => Kind::V2,
        _ => Kind::Hybrid,
    };
    let torrent = match make_torrent(Path::new(folder), kind, 0, true) {
        Ok(torrent) => torrent,
        Err(error) => {
            eprintln!("Couldn't make it: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = std::fs::write(out, &torrent) {
        eprintln!("Couldn't write {out}: {error}");
        return ExitCode::FAILURE;
    }
    match read_file(&torrent) {
        Ok(contents) => {
            println!(
                "{}: {} files, private {}, v1 {}, v2 {}",
                contents.name,
                contents.files.len(),
                contents.private,
                contents.v1.as_deref().unwrap_or("none"),
                contents.v2.as_deref().unwrap_or("none")
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("It doesn't read back: {error:?}");
            ExitCode::FAILURE
        }
    }
}
