//! What each connected copy of Tsundoku sent and received, with the tools and the WebView it started: worked out from
//! Windows' events in the order they happened, so a tool that lives a moment counts, and a process ID used again doesn't.

use std::collections::HashSet;

use crate::Totals;
use crate::events::Event;

/// How the programs Tsundoku starts for itself are named. Anything else it opens, such as a downloaded program
/// double-clicked in Downloads, isn't its own traffic. What these start in turn counts, whatever its name.
const OWN_PROGRAMS: &[&str] = &[
    "msedgewebview2",
    "yt-dlp",
    "gallery-dl",
    "ffmpeg",
    "ffprobe",
    "deno",
];

/// A process running when a copy connects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub process: u32,
    pub parent: u32,
    pub name: String,
}

struct Copy {
    id: u64,
    root: u32,
    processes: HashSet<u32>,
    totals: Totals,
}

impl Copy {
    fn takes(&self, parent: u32, name: &str) -> bool {
        if parent == self.root {
            let name = name.to_ascii_lowercase();
            return OWN_PROGRAMS.iter().any(|program| name.starts_with(program));
        }
        self.processes.contains(&parent)
    }
}

#[derive(Default)]
pub struct Meter {
    copies: Vec<Copy>,
    next_id: u64,
}

impl Meter {
    /// Starts counting the copy whose process is `root`, with what it started among `running`. Answers its number here.
    pub fn connect(&mut self, root: u32, running: &[Running]) -> u64 {
        let mut copy = Copy {
            id: self.next_id,
            root,
            processes: HashSet::from([root]),
            totals: Totals::default(),
        };
        self.next_id += 1;
        // Until nothing more is found: a snapshot isn't in the order the processes started.
        loop {
            let before = copy.processes.len();
            for process in running {
                if process.process != root && copy.takes(process.parent, &process.name) {
                    copy.processes.insert(process.process);
                }
            }
            if copy.processes.len() == before {
                break;
            }
        }
        let id = copy.id;
        self.copies.push(copy);
        id
    }

    pub fn disconnect(&mut self, id: u64) {
        self.copies.retain(|copy| copy.id != id);
    }

    pub fn totals(&self, id: u64) -> Totals {
        self.copies
            .iter()
            .find(|copy| copy.id == id)
            .map_or_else(Totals::default, |copy| copy.totals)
    }

    pub fn connected(&self) -> usize {
        self.copies.len()
    }

    pub fn note(&mut self, event: &Event) {
        for copy in &mut self.copies {
            match event {
                Event::Moved {
                    process,
                    sent,
                    bytes,
                } if copy.processes.contains(process) => {
                    let total = if *sent {
                        &mut copy.totals.sent
                    } else {
                        &mut copy.totals.received
                    };
                    *total += u64::from(*bytes);
                }
                Event::Moved { .. } => {}
                Event::Started {
                    process,
                    parent,
                    name,
                } => {
                    if copy.takes(*parent, name) {
                        copy.processes.insert(*process);
                    } else {
                        // The ID of one that ended, given to a program that isn't Tsundoku's.
                        copy.processes.remove(process);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(process: u32, parent: u32, name: &str) -> Running {
        Running {
            process,
            parent,
            name: name.to_owned(),
        }
    }

    fn started(process: u32, parent: u32, name: &str) -> Event {
        Event::Started {
            process,
            parent,
            name: name.to_owned(),
        }
    }

    fn moved(process: u32, sent: bool, bytes: u32) -> Event {
        Event::Moved {
            process,
            sent,
            bytes,
        }
    }

    #[test]
    fn counts_a_copy_with_what_it_started_and_nothing_else() {
        let mut meter = Meter::default();
        // Out of order: the WebView's child comes before it.
        let id = meter.connect(
            10,
            &[
                running(12, 11, "utility.exe"),
                running(11, 10, "msedgewebview2.exe"),
                running(13, 10, "Downloaded Game.exe"),
                running(14, 13, "yt-dlp.exe"),
                running(20, 1, "msedgewebview2.exe"),
            ],
        );
        for process in [10, 11, 12, 13, 14, 20] {
            meter.note(&moved(process, true, 1));
            meter.note(&moved(process, false, 100));
        }
        let mine = |sent, received| Totals { sent, received };
        assert_eq!(meter.totals(id), mine(3, 300));

        // A tool and the one it starts, both gone before anyone could look.
        meter.note(&started(30, 10, "YT-DLP_x86.exe"));
        meter.note(&started(31, 30, "anything.exe"));
        meter.note(&moved(31, false, 1000));
        assert_eq!(meter.totals(id), mine(3, 1300));
        // Its ID used again by another program.
        meter.note(&started(31, 1, "steam.exe"));
        meter.note(&moved(31, false, 9999));
        assert_eq!(meter.totals(id), mine(3, 1300));
        // A program opened from Downloads.
        meter.note(&started(32, 10, "setup.exe"));
        meter.note(&moved(32, false, 9999));
        assert_eq!(meter.totals(id), mine(3, 1300));
    }

    #[test]
    fn keeps_two_copies_apart_and_forgets_one_that_left() {
        let mut meter = Meter::default();
        let (first, second) = (meter.connect(10, &[]), meter.connect(20, &[]));
        meter.note(&moved(10, true, 5));
        meter.note(&moved(20, false, 7));
        assert_eq!(meter.totals(first).sent, 5);
        assert_eq!(meter.totals(first).received, 0);
        assert_eq!(meter.totals(second).received, 7);
        meter.disconnect(first);
        assert_eq!(meter.connected(), 1);
        assert_eq!(meter.totals(first), Totals::default());
    }
}
