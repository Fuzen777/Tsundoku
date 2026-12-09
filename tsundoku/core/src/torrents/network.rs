//! What Settings → Torrents says of the engine's network, under its port: whether the engine listens on the port, what
//! the router said of forwarding it, and whether a peer from outside the home network has connected in. Only what the
//! engine knows: no answer from a router isn't a refusal, and no peer connected in yet isn't a blocked port.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What the engine's session knows of its network, since its port or port forwarding last changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineNetwork {
    /// The ports it listens on for peers, each once.
    pub listening: Vec<u16>,
    /// Ports it couldn't listen on, the latest last.
    pub failures: Vec<ListenFailure>,
    pub forwarding: PortForwarding,
    /// A peer from outside the home network connected in over TCP, by IPv4 or by IPv6.
    pub connected_in_v4: bool,
    pub connected_in_v6: bool,
    /// The latest error with the proxy since it was set, in the engine's words: it couldn't be reached, say.
    pub proxy_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListenFailure {
    pub port: u16,
    /// Another program holds it.
    pub taken: bool,
    /// Why, in the system's words.
    pub error: String,
}

/// What Settings → Torrents says of the engine's network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum NetworkStatus {
    /// No session runs: it starts with the first magnet link read or torrent started, and nothing listens till then.
    NotRunning,
    Running {
        listening: PortListening,
        forwarding: PortForwarding,
        /// A peer from outside the home network has connected in over TCP, by IPv4 or by IPv6, since the port last
        /// changed: the port can be reached that way.
        connected_in_v4: bool,
        connected_in_v6: bool,
    },
    /// Everything goes through the proxy: nothing listens on the port, and no router is asked to forward it.
    Proxied {
        /// A torrent is connected to a peer now, through the proxy, the only way there is.
        connected: bool,
        /// The latest error with it since it was set, in the engine's words; `None` while there's none.
        error: Option<String>,
    },
}

/// Whether the engine listens on the port it was given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PortListening {
    /// Not known yet: it was just asked to.
    Opening,
    Listening,
    /// It couldn't open the port, and listens on another one instead (the next free one, or one the system picked).
    Elsewhere {
        port: u16,
        /// Another program holds the port.
        taken: bool,
    },
    /// It couldn't open the port, and listens on none.
    Failed {
        taken: bool,
        /// Why, in the system's words.
        error: String,
    },
}

/// What the router said of forwarding the port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PortForwarding {
    /// Forward the Port is off.
    Off,
    /// Asked, and no router answered yet: there may be none that takes such requests.
    NoAnswer,
    /// A router forwards this port of its own to the engine's.
    Forwarded { port: u16, by: PortMapper },
    /// A router answered, and didn't forward it.
    Failed { error: String, by: PortMapper },
}

/// How the router was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PortMapper {
    Upnp,
    NatPmp,
}

impl NetworkStatus {
    /// What the engine says of its network, for the port it was given, or through the proxy: `None` while no session
    /// runs. `connected`: a torrent is connected to a peer now.
    pub fn of(network: Option<EngineNetwork>, port: u16, proxied: bool, connected: bool) -> Self {
        let Some(network) = network else {
            return Self::NotRunning;
        };
        if proxied {
            return Self::Proxied {
                connected,
                error: network.proxy_error,
            };
        }
        let failed = network
            .failures
            .iter()
            .rev()
            .find(|failure| failure.port == port);
        let taken = failed.is_some_and(|failure| failure.taken);
        let listening = if network.listening.contains(&port) {
            PortListening::Listening
        } else if let Some(other) = network.listening.first() {
            PortListening::Elsewhere {
                port: *other,
                taken,
            }
        } else if let Some(failure) = failed {
            PortListening::Failed {
                taken,
                error: failure.error.clone(),
            }
        } else {
            PortListening::Opening
        };
        Self::Running {
            listening,
            forwarding: network.forwarding,
            connected_in_v4: network.connected_in_v4,
            connected_in_v6: network.connected_in_v6,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(listening: &[u16], failures: &[(u16, bool)]) -> EngineNetwork {
        EngineNetwork {
            listening: listening.to_vec(),
            failures: failures
                .iter()
                .map(|(port, taken)| ListenFailure {
                    port: *port,
                    taken: *taken,
                    error: "in use".to_owned(),
                })
                .collect(),
            forwarding: PortForwarding::NoAnswer,
            connected_in_v4: false,
            connected_in_v6: false,
            proxy_error: None,
        }
    }

    fn listening(status: NetworkStatus) -> PortListening {
        match status {
            NetworkStatus::Running { listening, .. } => listening,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn says_only_what_the_engine_knows() {
        assert_eq!(
            NetworkStatus::of(None, 36245, false, false),
            NetworkStatus::NotRunning
        );
        assert_eq!(
            listening(NetworkStatus::of(
                Some(network(&[], &[])),
                36245,
                false,
                false
            )),
            PortListening::Opening
        );
        assert_eq!(
            listening(NetworkStatus::of(
                Some(network(&[36245], &[])),
                36245,
                false,
                false
            )),
            PortListening::Listening
        );
        assert_eq!(
            listening(NetworkStatus::of(
                Some(network(&[36246], &[(36245, true)])),
                36245,
                false,
                false
            )),
            PortListening::Elsewhere {
                port: 36246,
                taken: true
            }
        );
        assert_eq!(
            listening(NetworkStatus::of(
                Some(network(&[36246], &[])),
                36245,
                false,
                false
            )),
            PortListening::Elsewhere {
                port: 36246,
                taken: false
            },
            "moved without saying why: not said to be taken"
        );
        assert_eq!(
            listening(NetworkStatus::of(
                Some(network(&[], &[(36245, false), (1, true)])),
                36245,
                false,
                false
            )),
            PortListening::Failed {
                taken: false,
                error: "in use".to_owned()
            },
            "only the port's own failure"
        );
        assert_eq!(
            NetworkStatus::of(Some(network(&[], &[])), 36245, true, false),
            NetworkStatus::Proxied {
                connected: false,
                error: None
            },
            "through a proxy, nothing of the port"
        );
    }
}
