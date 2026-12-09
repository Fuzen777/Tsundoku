#include "tsundoku-libtorrent/src/shim.h"
#include "tsundoku-libtorrent/src/lib.rs.h"

#include <algorithm>
#include <chrono>
#include <exception>
#include <map>
#include <memory>
#include <mutex>
#include <sstream>
#include <string>
#include <vector>

#include <libtorrent/add_torrent_params.hpp>
#include <libtorrent/alert_types.hpp>
#include <libtorrent/error_code.hpp>
#include <libtorrent/load_torrent.hpp>
#include <libtorrent/magnet_uri.hpp>
#include <libtorrent/session.hpp>
#include <libtorrent/settings_pack.hpp>
#include <libtorrent/span.hpp>
#include <libtorrent/torrent_flags.hpp>
#include <libtorrent/torrent_handle.hpp>
#include <libtorrent/torrent_info.hpp>
#include <libtorrent/version.hpp>

namespace tsundoku_libtorrent {

namespace {

using steady = std::chrono::steady_clock;

// How often a torrent's peers are looked up again through the DHT until its metadata arrives. Its first lookup goes
// out when it's added, before the DHT has bootstrapped, so it finds nobody, and libtorrent's own next one would only
// come dht_announce_interval later (15 minutes).
constexpr auto LOOKUP_EVERY = std::chrono::seconds(10);

Contents failed(std::string const& why) {
    Contents contents{};
    contents.ok = false;
    contents.error = why;
    return contents;
}

template <typename Hash>
std::string hex(Hash const& hash) {
    std::ostringstream text;
    text << hash;
    return text.str();
}

// A torrent's contents: its hashes, its name, and each file's path with "/" (under the torrent's name for several
// files), padding files left out.
Contents describe(lt::torrent_info const& info) {
    Contents contents{};
    contents.ok = true;
    lt::info_hash_t const hashes = info.info_hashes();
    if (hashes.has_v1()) contents.v1 = hex(hashes.v1);
    if (hashes.has_v2()) contents.v2 = hex(hashes.v2);
    contents.name = info.name();
    contents.private_torrent = info.priv();
    lt::file_storage const& files = info.layout();
    for (lt::file_index_t index : files.file_range()) {
        if (files.pad_file_at(index)) continue;
        std::string path = files.file_path(index);
        std::replace(path.begin(), path.end(), '\\', '/');
        TorrentFile file{};
        file.path = path;
        file.size = static_cast<std::uint64_t>(files.file_size(index));
        contents.files.push_back(std::move(file));
    }
    return contents;
}

// A .torrent file of a torrent's info section alone, as a magnet link's peers sent it: enough to add it again without
// asking them.
void keep_metadata(lt::torrent_info const& info, Contents& contents) {
    lt::span<char const> const section = info.info_section();
    std::string const start = "d4:info";
    contents.torrent.reserve(start.size() + static_cast<std::size_t>(section.size()) + 1);
    for (char byte : start) contents.torrent.push_back(static_cast<std::uint8_t>(byte));
    for (char byte : section) contents.torrent.push_back(static_cast<std::uint8_t>(byte));
    contents.torrent.push_back(static_cast<std::uint8_t>('e'));
}

// A read in progress, in the session the reads share.
struct Read {
    lt::torrent_handle handle;
    bool done = false;
    Contents contents{};
    steady::time_point next_lookup = steady::time_point::max();
};

// The session the reads share, started with the first and ended after the last, and the reads.
struct Reads {
    std::mutex mutex;
    std::unique_ptr<lt::session> session;
    bool dht_ready = false;
    std::map<std::uint64_t, Read> reads;
    std::uint64_t next_id = 1;
};

Reads& reads() {
    static Reads shared;
    return shared;
}

// The session's settings: the DHT and trackers find the torrent's peers, nothing is announced to the router (UPnP,
// NAT-PMP) or the local network (local discovery), and nothing is kept on disk. Peers that call in are turned away,
// since a read only asks. libtorrent's DHT runs on its listening sockets, so a read can't go without one, and each has
// a TCP listener, which brings up Windows' firewall prompt the first time: tried on 2026-12-09, turning incoming TCP
// off only rejects connections once accepted, outgoing_interfaces opens no socket of its own, and no listening
// interface at all turns the DHT off.
lt::settings_pack read_settings() {
    lt::settings_pack settings;
    settings.set_int(lt::settings_pack::alert_mask,
                     lt::alert_category::status | lt::alert_category::error | lt::alert_category::dht);
    settings.set_str(lt::settings_pack::listen_interfaces, "0.0.0.0:0,[::]:0");
    settings.set_bool(lt::settings_pack::enable_upnp, false);
    settings.set_bool(lt::settings_pack::enable_natpmp, false);
    settings.set_bool(lt::settings_pack::enable_lsd, false);
    settings.set_bool(lt::settings_pack::enable_incoming_tcp, false);
    settings.set_bool(lt::settings_pack::enable_incoming_utp, false);
    settings.set_bool(lt::settings_pack::enable_dht, true);
    settings.set_str(lt::settings_pack::dht_bootstrap_nodes,
                     "dht.libtorrent.org:25401,router.bittorrent.com:6881,dht.transmissionbt.com:6881");
    return settings;
}

// Takes the session's alerts, for every read: the DHT bootstrapped, a torrent's metadata arrived, or it failed.
// Called with the lock held.
void take_alerts(Reads& shared) {
    std::vector<lt::alert*> alerts;
    shared.session->pop_alerts(&alerts);
    for (lt::alert* alert : alerts) {
        if (lt::alert_cast<lt::dht_bootstrap_alert>(alert)) {
            shared.dht_ready = true;
            for (auto& [id, read] : shared.reads) read.next_lookup = steady::now();
        } else if (auto* received = lt::alert_cast<lt::metadata_received_alert>(alert)) {
            for (auto& [id, read] : shared.reads) {
                if (read.done || !(read.handle == received->handle)) continue;
                std::shared_ptr<const lt::torrent_info> info = read.handle.torrent_file();
                if (!info) continue;
                read.contents = describe(*info);
                keep_metadata(*info, read.contents);
                read.done = true;
            }
        } else if (auto* broken = lt::alert_cast<lt::torrent_error_alert>(alert)) {
            for (auto& [id, read] : shared.reads) {
                if (read.done || !(read.handle == broken->handle)) continue;
                read.contents = failed(broken->error.message());
                read.done = true;
            }
        }
    }
}

}  // namespace

rust::String version() { return rust::String(lt::version()); }

Contents read_torrent_file(rust::Slice<const std::uint8_t> bytes) {
    try {
        lt::error_code error;
        lt::span<char const> buffer(reinterpret_cast<char const*>(bytes.data()),
                                    static_cast<std::ptrdiff_t>(bytes.size()));
        lt::add_torrent_params params = lt::load_torrent_buffer(buffer, error, lt::load_torrent_limits{});
        if (error || !params.ti) return failed(error ? error.message() : "no torrent in it");
        return describe(*params.ti);
    } catch (std::exception const& problem) {
        return failed(problem.what());
    }
}

Started start_read(rust::Str link, rust::Str work_folder) {
    Started started{};
    try {
        lt::error_code error;
        lt::add_torrent_params params = lt::parse_magnet_uri(std::string(link), error);
        if (error) {
            started.not_a_magnet = true;
            started.error = error.message();
            return started;
        }
        params.save_path = std::string(work_folder);
        // Running on its own (not queued), taking nothing of its files and uploading nothing: only the metadata is
        // asked for.
        params.flags &= ~lt::torrent_flags::auto_managed;
        params.flags &= ~lt::torrent_flags::paused;
        params.flags |= lt::torrent_flags::upload_mode;
        params.flags |= lt::torrent_flags::default_dont_download;

        Reads& shared = reads();
        std::lock_guard<std::mutex> lock(shared.mutex);
        if (!shared.session) {
            shared.session = std::make_unique<lt::session>(lt::session_params(read_settings()));
            shared.dht_ready = false;
        }
        Read read;
        read.handle = shared.session->add_torrent(std::move(params), error);
        if (error) {
            started.error = error.message();
            if (shared.reads.empty()) shared.session.reset();
            return started;
        }
        // Once the DHT is up, a torrent added later is looked up again at once too.
        if (shared.dht_ready) read.next_lookup = steady::now();
        started.id = shared.next_id++;
        shared.reads.emplace(started.id, std::move(read));
        started.ok = true;
    } catch (std::exception const& problem) {
        started.error = problem.what();
    }
    return started;
}

Polled poll_read(std::uint64_t id) {
    Polled polled{};
    try {
        Reads& shared = reads();
        std::lock_guard<std::mutex> lock(shared.mutex);
        auto found = shared.reads.find(id);
        if (found == shared.reads.end() || !shared.session) {
            polled.done = true;
            polled.contents = failed("the read was ended");
            return polled;
        }
        take_alerts(shared);
        auto const now = steady::now();
        for (auto& [other, read] : shared.reads) {
            if (read.done || !shared.dht_ready || now < read.next_lookup) continue;
            read.handle.force_dht_announce();
            read.next_lookup = now + LOOKUP_EVERY;
        }
        Read& read = found->second;
        polled.done = read.done;
        if (read.done) polled.contents = read.contents;
    } catch (std::exception const& problem) {
        polled.done = true;
        polled.contents = failed(problem.what());
    }
    return polled;
}

void end_read(std::uint64_t id) {
    std::unique_ptr<lt::session> ending;
    try {
        Reads& shared = reads();
        std::lock_guard<std::mutex> lock(shared.mutex);
        auto found = shared.reads.find(id);
        if (found == shared.reads.end()) return;
        if (shared.session && found->second.handle.is_valid()) shared.session->remove_torrent(found->second.handle);
        shared.reads.erase(found);
        if (shared.reads.empty()) {
            ending = std::move(shared.session);
            shared.dht_ready = false;
        }
    } catch (std::exception const&) {
        // Nothing to tell: the read is over either way.
    }
    // Outside the lock: ending the session waits a moment for its DHT and trackers to stop, and a new read meanwhile
    // starts a session of its own.
    ending.reset();
}

}  // namespace tsundoku_libtorrent
