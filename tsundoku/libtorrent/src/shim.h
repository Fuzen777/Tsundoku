// The C++ side of the bridge: libtorrent's reads, declared for cxx (see src/lib.rs).
#pragma once
#include <cstdint>

#include "rust/cxx.h"

namespace tsundoku_libtorrent {

struct Contents;
struct Started;
struct Polled;

// libtorrent's own version, as it names itself ("2.1.3.0").
rust::String version();

// What a .torrent file's bytes hold, without the network.
Contents read_torrent_file(rust::Slice<const std::uint8_t> bytes);

// A magnet link's read: its torrent is added to the session the reads share (started by the first) so that nothing of
// its files is downloaded and nothing is uploaded, until a peer sends its metadata. `poll_read` says whether it came,
// and `end_read` removes the torrent, ending the session with the last read.
Started start_read(rust::Str link, rust::Str work_folder);
Polled poll_read(std::uint64_t id);
void end_read(std::uint64_t id);

}  // namespace tsundoku_libtorrent
