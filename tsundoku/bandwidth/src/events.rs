//! What Windows' own events say, read from their raw fields: Microsoft-Windows-Kernel-Network's bytes sent and received,
//! by process, and Microsoft-Windows-Kernel-Process' starts, which say what started each.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A process sent or received bytes of data, headers left out.
    Moved {
        process: u32,
        sent: bool,
        bytes: u32,
    },
    Started {
        process: u32,
        parent: u32,
        /// Its program's file name.
        name: String,
    },
}

/// Reads a network event: `None` for one that moves nothing (a connection opened or closed) or whose data stays on this
/// PC.
pub fn network(id: u16, data: &[u8]) -> Option<Event> {
    let (sent, six) = match id {
        // TCP, then UDP; over IPv4, then IPv6.
        10 | 42 => (true, false),
        11 | 43 => (false, false),
        26 | 58 => (true, true),
        27 | 59 => (false, true),
        _ => return None,
    };
    let width = if six { 16 } else { 4 };
    let to = address(data.get(8..8 + width)?)?;
    let from = address(data.get(8 + width..8 + 2 * width)?)?;
    if to == from || to.to_canonical().is_loopback() || from.to_canonical().is_loopback() {
        return None;
    }
    Some(Event::Moved {
        process: number(data, 0)?,
        sent,
        bytes: number(data, 4)?,
    })
}

/// Reads a process' start (event 1), whose fields moved in version 3.
pub fn process_started(version: u8, data: &[u8]) -> Option<Event> {
    let (parent, name) = match version {
        0 => (12, 20),
        1 | 2 => (12, 24),
        // Its integrity label comes before its name: a SID, as long as it says.
        _ => (20, 48 + 8 + 4 * usize::from(*data.get(49)?)),
    };
    let path: Vec<u16> = data
        .get(name..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    let path = String::from_utf16_lossy(&path);
    Some(Event::Started {
        process: number(data, 0)?,
        parent: number(data, parent)?,
        name: path.rsplit('\\').next().unwrap_or_default().to_owned(),
    })
}

fn number(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn address(bytes: &[u8]) -> Option<IpAddr> {
    if let Ok(four) = <[u8; 4]>::try_from(bytes) {
        return Some(Ipv4Addr::from(four).into());
    }
    Some(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(process: u32, bytes: u32, to: IpAddr, from: IpAddr) -> Vec<u8> {
        let mut data = [process.to_le_bytes(), bytes.to_le_bytes()].concat();
        for address in [to, from] {
            match address {
                IpAddr::V4(four) => data.extend(four.octets()),
                IpAddr::V6(six) => data.extend(six.octets()),
            }
        }
        data.extend([0u8; 24]);
        data
    }

    #[test]
    fn reads_bytes_each_way_over_both_ips() {
        let (site, pc) = (
            "104.16.1.1".parse().unwrap(),
            "192.168.0.2".parse().unwrap(),
        );
        let (site6, pc6) = ("2606:4700::1".parse().unwrap(), "2a01::2".parse().unwrap());
        for (id, sent, to, from) in [
            (10, true, site, pc),
            (11, false, site, pc),
            (42, true, site, pc),
            (43, false, site, pc),
            (26, true, site6, pc6),
            (27, false, site6, pc6),
            (58, true, site6, pc6),
            (59, false, site6, pc6),
        ] {
            assert_eq!(
                network(id, &moved(7, 1460, to, from)),
                Some(Event::Moved {
                    process: 7,
                    sent,
                    bytes: 1460
                }),
                "event {id}"
            );
        }
        assert_eq!(network(12, &moved(7, 0, site, pc)), None, "a connection");
        assert_eq!(network(10, &[1, 2, 3]), None, "cut short");
    }

    #[test]
    fn leaves_out_what_stays_on_this_pc() {
        let local = |text: &str| text.parse::<IpAddr>().unwrap();
        for (id, to, from) in [
            (10, "127.0.0.1", "127.0.0.1"),
            (11, "192.168.0.2", "192.168.0.2"),
            (26, "::1", "::1"),
            (27, "::ffff:127.0.0.1", "::ffff:127.0.0.1"),
        ] {
            assert_eq!(
                network(id, &moved(7, 10, local(to), local(from))),
                None,
                "{to}"
            );
        }
    }

    #[test]
    fn reads_what_started_a_process_in_each_version() {
        let name: Vec<u8> = "\\Device\\HarddiskVolume3\\Tools\\yt-dlp.exe\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let started = Some(Event::Started {
            process: 42,
            parent: 7,
            name: "yt-dlp.exe".to_owned(),
        });
        let start = |gap: usize, rest: usize| {
            [
                &42u32.to_le_bytes()[..],
                &vec![0; gap],
                &7u32.to_le_bytes(),
                &vec![0; rest],
            ]
            .concat()
        };
        assert_eq!(
            process_started(0, &[start(8, 4), name.clone()].concat()),
            started
        );
        assert_eq!(
            process_started(2, &[start(8, 8), name.clone()].concat()),
            started
        );
        // A medium integrity label: S-1-16-8192.
        let label = [1u8, 1, 0, 0, 0, 0, 0, 16, 0, 32, 0, 0];
        let data = [start(16, 24), label.to_vec(), name].concat();
        assert_eq!(process_started(3, &data), started);
        assert_eq!(process_started(4, &data), started);
        assert_eq!(process_started(4, &data[..30]), None, "cut short");
    }
}
