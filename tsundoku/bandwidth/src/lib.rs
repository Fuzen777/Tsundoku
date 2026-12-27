//! Exact Bandwidth (TSUN-198): an optional Windows service that measures what Tsundoku sends and receives, down and up
//! apart. Windows only tells it to an administrator or a service, so Tsundoku itself never needs to run as admin.
//!
//! - `events` reads Windows' network and process events, `meter` adds up those of each copy of Tsundoku and the tools it
//!   started.
//! - `service` is the service: a live trace, and a pipe that answers each app about itself alone.
//! - `setup` installs and removes it, run once as admin; `client` is the app's side.

pub mod events;
pub mod meter;

#[cfg(windows)]
pub mod client;
#[cfg(windows)]
pub mod service;
#[cfg(windows)]
pub mod setup;

/// The service's name in Windows, also its trace session's.
pub const SERVICE_NAME: &str = "TsundokuBandwidth";
/// Its folder under Program Files, where only an administrator can change it.
pub const FOLDER_NAME: &str = "Tsundoku Bandwidth Service";
/// The pipe it answers on.
pub const PIPE_NAME: &str = r"\\.\pipe\tsundoku-bandwidth";
/// What each line of the pipe starts with. Raised when the service must be installed again to work with the app: an
/// installed service that says another one counts as off, and is offered again.
pub const PROTOCOL: u32 = 1;

/// Everything sent and received since the app connected, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub sent: u64,
    pub received: u64,
}

/// A line of the pipe.
pub fn line_of(totals: Totals) -> String {
    format!("{PROTOCOL} {} {}\n", totals.sent, totals.received)
}

/// Reads a line of the pipe: `None` when it's another protocol's.
pub fn read_line(line: &str) -> Option<Totals> {
    let mut parts = line.split_ascii_whitespace();
    if parts.next()?.parse::<u32>().ok()? != PROTOCOL {
        return None;
    }
    Some(Totals {
        sent: parts.next()?.parse().ok()?,
        received: parts.next()?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_reads_back_and_another_protocols_does_not() {
        let totals = Totals {
            sent: 105,
            received: 10_001_517,
        };
        assert_eq!(read_line(&line_of(totals)), Some(totals));
        assert_eq!(read_line("2 105 10001517"), None);
        assert_eq!(read_line("1 105"), None);
        assert_eq!(read_line(""), None);
    }
}
