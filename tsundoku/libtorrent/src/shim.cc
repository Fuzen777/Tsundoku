#include "tsundoku-libtorrent/src/shim.h"
#include "tsundoku-libtorrent/src/lib.rs.h"

#include <algorithm>
#include <chrono>
#include <climits>
#include <exception>
#include <filesystem>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

#include <libtorrent/add_torrent_params.hpp>
#include <libtorrent/address.hpp>
#include <libtorrent/alert_types.hpp>
#include <libtorrent/announce_entry.hpp>
#include <libtorrent/create_torrent.hpp>
#include <libtorrent/download_priority.hpp>
#include <libtorrent/error_code.hpp>
#include <libtorrent/file_storage.hpp>
#include <libtorrent/ip_filter.hpp>
#include <libtorrent/load_torrent.hpp>
#include <libtorrent/magnet_uri.hpp>
#include <libtorrent/operations.hpp>
#include <libtorrent/peer_info.hpp>
#include <libtorrent/portmap.hpp>
#include <libtorrent/read_resume_data.hpp>
#include <libtorrent/session.hpp>
#include <libtorrent/session_params.hpp>
#include <libtorrent/settings_pack.hpp>
#include <libtorrent/socket.hpp>
#include <libtorrent/span.hpp>
#include <libtorrent/torrent_flags.hpp>
#include <libtorrent/torrent_handle.hpp>
#include <libtorrent/torrent_info.hpp>
#include <libtorrent/torrent_status.hpp>
#include <libtorrent/version.hpp>
#include <libtorrent/write_resume_data.hpp>

namespace tsundoku_libtorrent {

namespace {

using steady = std::chrono::steady_clock;

// How often a magnet link's peers are looked up again through the DHT until its metadata arrives. Its first lookup goes
// out when it's added, before the DHT has bootstrapped, so it finds nobody, and libtorrent's own next one would only
// come dht_announce_interval later (15 minutes).
constexpr auto READ_LOOKUP_EVERY = std::chrono::seconds(10);

// How often a download without peers is looked up again through the DHT, for the same reason.
constexpr auto DOWNLOAD_LOOKUP_EVERY = std::chrono::seconds(60);

// How long removing a download whose files are then deleted waits for libtorrent to let go of them.
constexpr auto RELEASE_WAIT = std::chrono::seconds(30);

// How long renaming an active download's file waits for libtorrent's storage alert.
constexpr auto RENAME_WAIT = std::chrono::seconds(30);

// How long closing the session waits for what the downloads have in memory to be written to their files.
constexpr auto FLUSH_WAIT = std::chrono::seconds(5);

// How long asking for resume data waits for the answers.
constexpr auto RESUME_DATA_WAIT = std::chrono::seconds(10);

// The DHT's first nodes.
constexpr char const* BOOTSTRAP_NODES =
    "dht.libtorrent.org:25401,router.bittorrent.com:6881,dht.transmissionbt.com:6881";

// Phases and tracker answers as lib.rs reads them.
constexpr std::uint8_t PHASE_CHECKING = 0;
constexpr std::uint8_t PHASE_DOWNLOADING = 1;
constexpr std::uint8_t PHASE_COMPLETE = 2;
constexpr std::uint8_t PHASE_PAUSED = 3;
constexpr std::uint8_t PHASE_STARTING = 4;

// A piece's state in `DownloadStatus::pieces`.
constexpr std::uint8_t PIECE_NOT_WANTED = 0;
constexpr std::uint8_t PIECE_HAD = 1;
constexpr std::uint8_t PIECE_MISSING = 2;
constexpr std::uint8_t PIECE_UNAVAILABLE = 3;
constexpr std::uint8_t ANSWER_NOT_YET = 0;
constexpr std::uint8_t ANSWER_WORKING = 1;
constexpr std::uint8_t ANSWER_REFUSED = 2;
constexpr std::uint8_t ANSWER_UNREACHABLE = 3;
constexpr std::uint8_t FORWARDING_NOT_ASKED = 0;
constexpr std::uint8_t FORWARDING_NO_ANSWER = 1;
constexpr std::uint8_t FORWARDING_DONE = 2;
constexpr std::uint8_t FORWARDING_FAILED = 3;
constexpr std::uint8_t ENCRYPTION_REQUIRED = 1;
constexpr std::uint8_t ENCRYPTION_REFUSED = 2;

// How many listening failures are kept, the latest.
constexpr std::size_t FAILURES_KEPT = 8;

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

// A file's path with "/" between its parts.
std::string path_of(lt::file_storage const& files, lt::file_index_t index) {
    std::string path = files.file_path(index);
    std::replace(path.begin(), path.end(), '\\', '/');
    return path;
}

// A torrent's contents: its hashes, its name, and each file's path with "/" (under the torrent's name
// for several files), padding files left out.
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
        TorrentFile file{};
        file.path = path_of(files, index);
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

lt::span<char const> span_of(rust::Slice<const std::uint8_t> bytes) {
    return lt::span<char const>(reinterpret_cast<char const*>(bytes.data()), static_cast<std::ptrdiff_t>(bytes.size()));
}

std::string text_of(rust::Str text) { return std::string(text.data(), text.size()); }

// libtorrent's most connections of a download: -1 for no limit of its own, else 2 at least.
int max_connections(std::uint32_t peers) {
    if (peers == 0) return -1;
    return static_cast<int>(std::clamp<std::uint32_t>(peers, 2, static_cast<std::uint32_t>(INT_MAX)));
}

int rate_limit(std::uint64_t bytes) {
    return static_cast<int>(std::min<std::uint64_t>(bytes, static_cast<std::uint64_t>(INT_MAX)));
}

// A read in progress.
struct Read {
    lt::torrent_handle handle;
    // The magnet link's trackers, which its metadata doesn't name.
    std::vector<std::string> trackers;
    bool done = false;
    Contents contents{};
    steady::time_point next_lookup = steady::time_point::max();
};

// A tracker's last answer.
struct Answer {
    std::uint8_t kind = ANSWER_NOT_YET;
    std::string message;
    std::uint32_t peers = 0;
    // The PC's own address it was asked from.
    lt::address from;
};

// A download, with its trackers' last answers by their URL.
struct Download {
    lt::torrent_handle handle;
    // Whether some files aren't wanted: then what's done and wanted is counted by file, not by piece.
    bool leaves_some_out = false;
    // libtorrent says a torrent is finished once its pieces are checked, which may be before they're written to its
    // files: it's complete only once a flush asked for since has ended.
    bool flush_asked = false;
    bool flushed = false;
    std::map<std::string, Answer> answers;
    steady::time_point next_lookup = steady::time_point::max();
    // A flush asked for before its resume data, and whether it has ended. libtorrent keeps the blocks of a piece it's
    // in the middle of in its cache until the piece is whole, and resume data names only blocks written to its files.
    bool resume_flushed = false;
    // Its resume data asked for and not answered yet; once answered, the bytes (none when it had nothing new).
    bool resume_asked = false;
    std::vector<std::uint8_t> resume;
    // Why libtorrent refused the resume data it was started from (its files changed since), in its words: it checks
    // them again.
    std::string refused;
};

// What the session found of its network since its listening settings last changed.
struct Observed {
    std::set<std::uint16_t> listening;
    std::vector<ListenFailure> failures;
    bool forwarded = false;
    std::uint16_t forwarded_port = 0;
    bool forwarded_by_upnp = false;
    std::string forwarding_error;
    bool forwarding_error_by_upnp = false;
    bool connected_in_v4 = false;
    bool connected_in_v6 = false;
    std::string proxy_error;
};

// A file rename queued with libtorrent until its storage alert returns.
struct PendingRename {
    lt::info_hash_t hashes;
    lt::file_index_t index{};
    bool done = false;
    std::string error;
};

std::string normalized_slashes(std::string path) {
    std::replace(path.begin(), path.end(), '\\', '/');
    return path;
}

// A torrent's hash as its files' names have it: its v1 hash, else the first half of its v2 hash.
std::string hash_in_names(lt::info_hash_t const& hashes) {
    return hashes.has_v1() ? hex(hashes.v1) : hex(hashes.v2).substr(0, 40);
}

// The name a file left out goes by in libtorrent, which nothing on the disk has. libtorrent keeps the parts of pieces
// such a file shares with the files wanted in a file of its own (".<hash>.parts"), but only while the file left out
// isn't there: it would write them into one that is, the person's own, which may differ from the torrent's.
std::string set_aside_name(lt::info_hash_t const& hashes, lt::file_index_t index) {
    return "." + hash_in_names(hashes) + ".left-out/" + std::to_string(static_cast<int>(index));
}

// libtorrent's file of those parts, at the top of a download's folder.
std::string parts_name(lt::info_hash_t const& hashes) { return "." + hash_in_names(hashes) + ".parts"; }

// Gives each file left out its set-aside name, for a download starting anew. One going on from its resume data keeps the
// names it has there, since the parts it has are where those say.
void set_aside_left_out(lt::add_torrent_params& params) {
    lt::file_storage const& files = params.ti->layout();
    for (lt::file_index_t index : files.file_range()) {
        if (files.pad_file_at(index)) continue;
        if (params.file_priorities[static_cast<std::size_t>(static_cast<int>(index))] != lt::dont_download) continue;
        params.renamed_files[index] = set_aside_name(params.ti->info_hashes(), index);
    }
}

template <typename Strings>
void apply_file_paths(lt::add_torrent_params& params, Strings const& file_paths) {
    if (file_paths.empty() || !params.ti) return;
    lt::file_storage const& files = params.ti->layout();
    std::size_t place = 0;
    for (lt::file_index_t index : files.file_range()) {
        if (files.pad_file_at(index)) continue;
        if (place < file_paths.size()) {
            std::string const target = normalized_slashes(std::string(file_paths[place]));
            auto const named = params.renamed_files.find(index);
            bool const set_aside = named != params.renamed_files.end() &&
                                   normalized_slashes(named->second) == set_aside_name(params.ti->info_hashes(), index);
            if (!target.empty() && !set_aside) {
                if (target == path_of(files, index)) {
                    params.renamed_files.erase(index);
                } else {
                    params.renamed_files[index] = target;
                }
            }
        }
        ++place;
    }
}

// Whether an address is outside the home network: not the loopback address, nor a private, link-local or shared
// (carrier-grade NAT, VPNs such as Tailscale) range, IPv4 or IPv6.
bool from_outside(lt::address const& address) {
    if (address.is_v6()) {
        boost::asio::ip::address_v6 const v6 = address.to_v6();
        if (v6.is_v4_mapped()) return from_outside(boost::asio::ip::make_address_v4(boost::asio::ip::v4_mapped, v6));
        auto const bytes = v6.to_bytes();
        bool const unique_local = (bytes[0] & 0xfe) == 0xfc;
        return !(v6.is_loopback() || v6.is_link_local() || v6.is_site_local() || v6.is_unspecified() || unique_local);
    }
    std::uint32_t const v4 = address.to_v4().to_uint();
    auto const in = [v4](std::uint32_t network, int bits) {
        std::uint32_t const mask = bits == 0 ? 0 : ~std::uint32_t(0) << (32 - bits);
        return (v4 & mask) == network;
    };
    return !(in(0x7f000000, 8) || in(0x0a000000, 8) || in(0xac100000, 12) || in(0xc0a80000, 16) ||
             in(0xa9fe0000, 16) || in(0x64400000, 10) || in(0x00000000, 8));
}

lt::settings_pack settings_of(SessionSettings const& settings) {
    lt::settings_pack pack;
    pack.set_int(lt::settings_pack::alert_mask, lt::alert_category::status | lt::alert_category::error |
                                                    lt::alert_category::dht | lt::alert_category::tracker |
                                                    lt::alert_category::storage | lt::alert_category::port_mapping |
                                                    lt::alert_category::peer);
    pack.set_str(lt::settings_pack::listen_interfaces, std::string(settings.listen_interfaces));
    // With a proxy, everything goes through it: peers, trackers and the names they're reached by. libtorrent then
    // listens for nobody and maps no port; the DHT can't go through it, and local discovery would announce the
    // torrents on the home network around it, so both are off too.
    bool const proxied = !settings.proxy_host.empty();
    pack.set_int(lt::settings_pack::proxy_type, !proxied                       ? lt::settings_pack::none
                                                 : settings.proxy_user.empty() ? lt::settings_pack::socks5
                                                                               : lt::settings_pack::socks5_pw);
    pack.set_str(lt::settings_pack::proxy_hostname, std::string(settings.proxy_host));
    pack.set_int(lt::settings_pack::proxy_port, settings.proxy_port);
    pack.set_str(lt::settings_pack::proxy_username, std::string(settings.proxy_user));
    pack.set_str(lt::settings_pack::proxy_password, std::string(settings.proxy_password));
    pack.set_bool(lt::settings_pack::proxy_hostnames, true);
    pack.set_bool(lt::settings_pack::proxy_peer_connections, true);
    pack.set_bool(lt::settings_pack::proxy_tracker_connections, true);
    pack.set_bool(lt::settings_pack::enable_upnp, settings.port_forwarding && !proxied);
    pack.set_bool(lt::settings_pack::enable_natpmp, settings.port_forwarding && !proxied);
    pack.set_bool(lt::settings_pack::enable_lsd, settings.local_discovery && !proxied);
    pack.set_bool(lt::settings_pack::enable_dht, settings.dht && !proxied);
    // Nor does a peer connect in around it, by TCP or uTP on the session's own sockets.
    pack.set_bool(lt::settings_pack::enable_incoming_tcp, !proxied);
    pack.set_bool(lt::settings_pack::enable_incoming_utp, !proxied);
    if (settings.dht && !proxied) pack.set_str(lt::settings_pack::dht_bootstrap_nodes, BOOTSTRAP_NODES);
    pack.set_int(lt::settings_pack::download_rate_limit, rate_limit(settings.download_limit));
    pack.set_int(lt::settings_pack::upload_rate_limit, rate_limit(settings.upload_limit));
    // Required: the handshake and the whole stream encrypted (RC4), never plain. Allowed: encryption offered and
    // accepted, plain connections too.
    int policy = lt::settings_pack::pe_enabled;
    int level = lt::settings_pack::pe_both;
    if (settings.encryption == ENCRYPTION_REQUIRED) {
        policy = lt::settings_pack::pe_forced;
        level = lt::settings_pack::pe_rc4;
    } else if (settings.encryption == ENCRYPTION_REFUSED) {
        policy = lt::settings_pack::pe_disabled;
    }
    pack.set_int(lt::settings_pack::in_enc_policy, policy);
    pack.set_int(lt::settings_pack::out_enc_policy, policy);
    pack.set_int(lt::settings_pack::allowed_enc_level, level);
    return pack;
}

// A download's parameters as the core wants them, from its metadata or its resume data: its folder, run by the core
// (which decides how many download at once, so never queued or paused by libtorrent), in upload mode only when it's to
// seed (never left in it by an earlier run), each file wanted by its place among the files that aren't padding, and its
// trackers besides those it names (a magnet link's).
void prepare_download(lt::add_torrent_params& params, DownloadParams const& wanted, bool resumed) {
    params.save_path = std::string(wanted.save_path);
    params.flags &= ~lt::torrent_flags::auto_managed;
    params.flags &= ~lt::torrent_flags::paused;
    if (wanted.upload_only) {
        params.flags |= lt::torrent_flags::upload_mode;
    } else {
        params.flags &= ~lt::torrent_flags::upload_mode;
    }
    lt::file_storage const& files = params.ti->layout();
    params.file_priorities.assign(static_cast<std::size_t>(files.num_files()), lt::dont_download);
    std::size_t place = 0;
    for (lt::file_index_t index : files.file_range()) {
        if (files.pad_file_at(index)) continue;
        bool const take = place < wanted.wanted.size() && wanted.wanted[place];
        params.file_priorities[static_cast<std::size_t>(static_cast<int>(index))] =
            take ? lt::default_priority : lt::dont_download;
        ++place;
    }
    for (rust::String const& url : wanted.trackers) {
        std::string const tracker(url);
        if (std::find(params.trackers.begin(), params.trackers.end(), tracker) != params.trackers.end()) continue;
        params.trackers.push_back(tracker);
        if (!params.tracker_tiers.empty()) params.tracker_tiers.push_back(0);
    }
    apply_file_paths(params, wanted.file_paths);
    if (resumed) return;
    // One that only seeds looks for the parts where they were kept: in the parts' own file when it's there.
    std::error_code error;
    if (!wanted.upload_only ||
        std::filesystem::exists(
            std::filesystem::u8path(params.save_path) / std::filesystem::u8path(parts_name(params.ti->info_hashes())), error)) {
        set_aside_left_out(params);
    }
}

// Why resume data no longer fits a download's files, else empty: a file wanted that it has some of is gone, shorter
// than what it has of it, or longer than the file should be. libtorrent itself notices only a file that's gone, and
// would take one cut short as whole.
std::string files_changed(lt::add_torrent_params const& params) {
    lt::file_storage const& files = params.ti->layout();
    // How far into each file the resume data says it has its bytes.
    std::vector<std::int64_t> reaches(static_cast<std::size_t>(files.num_files()), 0);
    auto const claim = [&](lt::piece_index_t piece, std::int64_t offset, std::int64_t size) {
        for (lt::file_slice const& slice : files.map_block(piece, offset, size)) {
            auto const place = static_cast<std::size_t>(static_cast<int>(slice.file_index));
            reaches[place] = std::max(reaches[place], slice.offset + slice.size);
        }
    };
    for (lt::piece_index_t piece : files.piece_range()) {
        if (piece < params.have_pieces.end_index() && params.have_pieces.get_bit(piece)) {
            claim(piece, 0, files.piece_size(piece));
        }
    }
    int const block = lt::default_block_size;
    for (auto const& [piece, blocks] : params.unfinished_pieces) {
        if (piece >= files.end_piece()) continue;
        int const size = files.piece_size(piece);
        for (int index = 0; index < blocks.size(); ++index) {
            if (!blocks.get_bit(index) || index * block >= size) continue;
            claim(piece, std::int64_t(index) * block, std::min(block, size - index * block));
        }
    }
    std::filesystem::path const folder = std::filesystem::u8path(params.save_path);
    for (lt::file_index_t index : files.file_range()) {
        auto const place = static_cast<std::size_t>(static_cast<int>(index));
        bool const wanted = place < params.file_priorities.size() && params.file_priorities[place] != lt::dont_download;
        if (files.pad_file_at(index) || !wanted || reaches[place] == 0) continue;
        auto renamed = params.renamed_files.find(index);
        std::string const path = (renamed != params.renamed_files.end() && !renamed->second.empty())
                                     ? renamed->second
                                     : path_of(files, index);
        std::error_code error;
        auto const size = std::filesystem::file_size(folder / std::filesystem::u8path(path), error);
        if (error) return path + ": " + error.message();
        auto const bytes = static_cast<std::int64_t>(size);
        if (bytes < reaches[place] || bytes > files.file_size(index)) return path + ": another size than it had";
    }
    return std::string();
}

}  // namespace

// The session and what it runs. Its lock is held by every method; what waits for an alert lets it go meanwhile.
struct Session::State {
    std::mutex mutex;
    std::unique_ptr<lt::session> session;
    bool dht_ready = false;
    std::map<std::uint64_t, Read> reads;
    std::uint64_t next_read = 1;
    std::map<std::int64_t, Download> downloads;
    std::vector<PendingRename> renames;
    // The listening settings it runs with, and what it found of them.
    std::string listen_interfaces;
    bool port_forwarding = false;
    // The most connections of each download (libtorrent's `max_connections`), -1 for none.
    int peers_per_torrent = -1;
    // The proxy it runs with, as "host:port:user", ":0:" for none.
    std::string proxy;
    Observed observed;

    Download* download_of(lt::torrent_handle const& handle) {
        for (auto& [key, download] : downloads) {
            if (download.handle == handle) return &download;
        }
        return nullptr;
    }

    // Takes the session's alerts, for every read, download and deletion: the DHT bootstrapped, a torrent's metadata
    // arrived, a tracker answered, files were deleted, or something failed.
    void take_alerts() {
        if (!session) return;
        std::vector<lt::alert*> alerts;
        session->pop_alerts(&alerts);
        auto const now = steady::now();
        for (lt::alert* alert : alerts) {
            if (auto* listening = lt::alert_cast<lt::listen_succeeded_alert>(alert)) {
                if (listening->socket_type == lt::socket_type_t::tcp) {
                    observed.listening.insert(static_cast<std::uint16_t>(listening->port));
                }
            } else if (auto* unheard = lt::alert_cast<lt::listen_failed_alert>(alert)) {
                ListenFailure failure{};
                failure.port = static_cast<std::uint16_t>(std::max(unheard->port, 0));
                failure.taken = unheard->error == boost::system::errc::address_in_use;
                failure.error = rust::String(unheard->error.message());
                if (observed.failures.size() >= FAILURES_KEPT) observed.failures.erase(observed.failures.begin());
                observed.failures.push_back(std::move(failure));
            } else if (auto* mapped = lt::alert_cast<lt::portmap_alert>(alert)) {
                if (mapped->map_protocol == lt::portmap_protocol::tcp) {
                    observed.forwarded = true;
                    observed.forwarded_port = static_cast<std::uint16_t>(std::max(mapped->external_port, 0));
                    observed.forwarded_by_upnp = mapped->map_transport == lt::portmap_transport::upnp;
                }
            } else if (auto* unmapped = lt::alert_cast<lt::portmap_error_alert>(alert)) {
                // No router found on a network (each of the PC's networks is tried, VPNs' included), or none
                // answered in time, isn't a router's refusal.
                bool const no_answer = unmapped->error == lt::errors::no_router ||
                                       unmapped->error == boost::asio::error::timed_out;
                if (!no_answer) {
                    observed.forwarding_error = unmapped->error.message();
                    observed.forwarding_error_by_upnp = unmapped->map_transport == lt::portmap_transport::upnp;
                }
            } else if (auto* incoming = lt::alert_cast<lt::incoming_connection_alert>(alert)) {
                // Over TCP only: a uTP connection may come in through the hole the session's own UDP traffic (the
                // DHT's) punched in the router, so it doesn't show that the port can be reached.
                bool const tcp = incoming->socket_type == lt::socket_type_t::tcp ||
                                 incoming->socket_type == lt::socket_type_t::tcp_ssl;
                lt::address const address = incoming->endpoint.address();
                if (tcp && from_outside(address)) {
                    bool const v4 = address.is_v4() || address.to_v6().is_v4_mapped();
                    (v4 ? observed.connected_in_v4 : observed.connected_in_v6) = true;
                }
            } else if (auto* proxy = lt::alert_cast<lt::socks5_alert>(alert)) {
                observed.proxy_error = std::string(lt::operation_name(proxy->op)) + ": " + proxy->error.message();
            } else if (lt::alert_cast<lt::dht_bootstrap_alert>(alert)) {
                dht_ready = true;
                for (auto& [id, read] : reads) read.next_lookup = now;
                for (auto& [key, download] : downloads) download.next_lookup = now;
            } else if (auto* received = lt::alert_cast<lt::metadata_received_alert>(alert)) {
                for (auto& [id, read] : reads) {
                    if (read.done || !(read.handle == received->handle)) continue;
                    std::shared_ptr<const lt::torrent_info> info = read.handle.torrent_file();
                    if (!info) continue;
                    read.contents = describe(*info);
                    for (std::string const& tracker : read.trackers) read.contents.trackers.push_back(rust::String(tracker));
                    keep_metadata(*info, read.contents);
                    read.done = true;
                }
            } else if (auto* broken = lt::alert_cast<lt::torrent_error_alert>(alert)) {
                for (auto& [id, read] : reads) {
                    if (read.done || !(read.handle == broken->handle)) continue;
                    read.contents = failed(broken->error.message());
                    read.done = true;
                }
            } else if (auto* reply = lt::alert_cast<lt::tracker_reply_alert>(alert)) {
                if (Download* download = download_of(reply->handle)) {
                    Answer& answer = download->answers[reply->tracker_url()];
                    answer.kind = ANSWER_WORKING;
                    answer.from = reply->local_endpoint.address();
                    answer.message.clear();
                    answer.peers = static_cast<std::uint32_t>(std::max(reply->num_peers, 0));
                }
            } else if (auto* refused = lt::alert_cast<lt::tracker_error_alert>(alert)) {
                if (Download* download = download_of(refused->handle)) {
                    Answer& answer = download->answers[refused->tracker_url()];
                    std::string const reason = refused->failure_reason();
                    bool const answered = refused->error == lt::errors::tracker_failure;
                    // Asked from each of the PC's networks, and some can't reach it (IPv6 when it has none, a VPN's):
                    // that says nothing of what it answered on another.
                    if (!answered && (answer.kind == ANSWER_WORKING || answer.kind == ANSWER_REFUSED) &&
                        answer.from != refused->local_endpoint.address()) {
                        continue;
                    }
                    answer.from = refused->local_endpoint.address();
                    if (answered) {
                        answer.kind = ANSWER_REFUSED;
                        answer.message = reason.empty() ? refused->error.message() : reason;
                    } else {
                        answer.kind = ANSWER_UNREACHABLE;
                        answer.message = refused->error.message();
                    }
                    answer.peers = 0;
                }
            } else if (auto* flushed = lt::alert_cast<lt::cache_flushed_alert>(alert)) {
                if (Download* download = download_of(flushed->handle)) {
                    download->flushed = true;
                    download->resume_flushed = true;
                }
            } else if (auto* saved = lt::alert_cast<lt::save_resume_data_alert>(alert)) {
                if (Download* download = download_of(saved->handle); download && download->resume_asked) {
                    std::vector<char> const bytes = lt::write_resume_data_buf(saved->params);
                    download->resume.assign(bytes.begin(), bytes.end());
                    download->resume_asked = false;
                }
            } else if (auto* unsaved = lt::alert_cast<lt::save_resume_data_failed_alert>(alert)) {
                // Nothing new since its last, or it's being removed: no resume data this time.
                if (Download* download = download_of(unsaved->handle)) download->resume_asked = false;
            } else if (auto* rejected = lt::alert_cast<lt::fastresume_rejected_alert>(alert)) {
                if (Download* download = download_of(rejected->handle)) {
                    std::string why = rejected->error.message();
                    char const* file = rejected->file_path();
                    if (file != nullptr && *file != '\0') why += std::string(" (") + file + ")";
                    download->refused = why;
                }
            } else if (auto* renamed = lt::alert_cast<lt::file_renamed_alert>(alert)) {
                lt::info_hash_t const hashes = renamed->handle.info_hashes();
                for (PendingRename& pending : renames) {
                    if (pending.hashes == hashes && pending.index == renamed->index) pending.done = true;
                }
            } else if (auto* rename_failed = lt::alert_cast<lt::file_rename_failed_alert>(alert)) {
                lt::info_hash_t const hashes = rename_failed->handle.info_hashes();
                for (PendingRename& pending : renames) {
                    if (pending.hashes == hashes && pending.index == rename_failed->index) {
                        pending.done = true;
                        pending.error = rename_failed->error.message();
                    }
                }
            }
        }
    }

    // Looks the torrents waiting for peers up again through the DHT, once it's up: reads every few seconds,
    // downloads without a peer every minute.
    void look_up() {
        if (!session || !dht_ready) return;
        auto const now = steady::now();
        for (auto& [id, read] : reads) {
            if (read.done || now < read.next_lookup) continue;
            read.handle.force_dht_announce();
            read.next_lookup = now + READ_LOOKUP_EVERY;
        }
        for (auto& [key, download] : downloads) {
            if (now < download.next_lookup) continue;
            download.next_lookup = now + DOWNLOAD_LOOKUP_EVERY;
            lt::torrent_status const status = download.handle.status({});
            if (status.num_peers == 0 && !(status.flags & lt::torrent_flags::paused)) download.handle.force_dht_announce();
        }
    }

    std::string wait_for_rename(std::unique_lock<std::mutex>& lock,
                                lt::info_hash_t const& hashes,
                                lt::file_index_t index) {
        renames.push_back(PendingRename{hashes, index, false, std::string()});
        auto const deadline = steady::now() + RENAME_WAIT;
        while (true) {
            take_alerts();
            auto found = std::find_if(renames.begin(), renames.end(), [&](PendingRename const& pending) {
                return pending.hashes == hashes && pending.index == index;
            });
            if (found == renames.end()) return "the rename was lost";
            if (found->done) {
                std::string const error = found->error;
                renames.erase(found);
                return error;
            }
            if (steady::now() >= deadline || !session) {
                renames.erase(found);
                return "renaming the file timed out";
            }
            lock.unlock();
            std::this_thread::sleep_for(std::chrono::milliseconds(20));
            lock.lock();
        }
    }
};

Session::Session(SessionSettings const& settings) : state(std::make_unique<State>()) {
    state->session = std::make_unique<lt::session>(lt::session_params(settings_of(settings)));
    state->listen_interfaces = std::string(settings.listen_interfaces);
    state->port_forwarding = settings.port_forwarding;
    state->peers_per_torrent = max_connections(settings.peers_per_torrent);
    state->proxy = std::string(settings.proxy_host) + ":" + std::to_string(settings.proxy_port) + ":" +
                   std::string(settings.proxy_user);
    // libtorrent puts peers on the local network (the loopback address included) in a class of their own, which the
    // speed limits leave out; here every address is in the global class the limits hold for.
    if (settings.limit_local_peers) {
        lt::ip_filter every_address;
        std::uint32_t const global = 1u << static_cast<std::uint32_t>(lt::session::global_peer_class_id);
        every_address.add_rule(lt::make_address("0.0.0.0"), lt::make_address("255.255.255.255"), global);
        every_address.add_rule(lt::make_address("::"), lt::make_address("ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"),
                               global);
        state->session->set_peer_class_filter(every_address);
    }
}

Session::~Session() { close(); }

std::unique_ptr<Session> new_session(SessionSettings const& settings) { return std::make_unique<Session>(settings); }

void Session::close() const {
    std::unique_ptr<lt::session> ending;
    {
        std::unique_lock<std::mutex> lock(state->mutex);
        // What the downloads have in memory is written to their files first, a few seconds at most, so a download goes
        // on from all it had at the next start.
        if (state->session) {
            for (auto& [key, download] : state->downloads) {
                if (!download.handle.is_valid()) continue;
                download.flushed = false;
                download.handle.flush_cache();
            }
            auto const deadline = steady::now() + FLUSH_WAIT;
            while (steady::now() < deadline) {
                state->take_alerts();
                bool const written = std::all_of(state->downloads.begin(), state->downloads.end(), [](auto const& entry) {
                    return entry.second.flushed || !entry.second.handle.is_valid();
                });
                if (written) break;
                lock.unlock();
                std::this_thread::sleep_for(std::chrono::milliseconds(50));
                lock.lock();
            }
        }
        ending = std::move(state->session);
        state->reads.clear();
        state->downloads.clear();
    }
    // Outside the lock: ending the session waits a moment for its trackers to be told.
    ending.reset();
}

Started Session::start_read(rust::Str link, rust::Str work_folder) const {
    Started started{};
    try {
        lt::error_code error;
        lt::add_torrent_params params = lt::parse_magnet_uri(text_of(link), error);
        if (error) {
            started.not_a_magnet = true;
            started.error = error.message();
            return started;
        }
        params.save_path = text_of(work_folder);
        // Running on its own (not queued), taking nothing of its files and uploading nothing: only the metadata is
        // asked for.
        params.flags &= ~lt::torrent_flags::auto_managed;
        params.flags &= ~lt::torrent_flags::paused;
        params.flags |= lt::torrent_flags::upload_mode;
        params.flags |= lt::torrent_flags::default_dont_download;

        std::lock_guard<std::mutex> lock(state->mutex);
        if (!state->session) {
            started.error = "the session has ended";
            return started;
        }
        Read read;
        read.trackers = params.trackers;
        read.handle = state->session->add_torrent(std::move(params), error);
        if (error) {
            started.error = error.message();
            return started;
        }
        // Once the DHT is up, a torrent added later is looked up again at once too.
        if (state->dht_ready) read.next_lookup = steady::now();
        started.id = state->next_read++;
        state->reads.emplace(started.id, std::move(read));
        started.ok = true;
    } catch (std::exception const& problem) {
        started.error = problem.what();
    }
    return started;
}

Polled Session::poll_read(std::uint64_t id) const {
    Polled polled{};
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->reads.find(id);
        if (found == state->reads.end() || !state->session) {
            polled.done = true;
            polled.contents = failed("the read was ended");
            return polled;
        }
        state->take_alerts();
        state->look_up();
        Read& read = found->second;
        polled.done = read.done;
        if (read.done) polled.contents = read.contents;
    } catch (std::exception const& problem) {
        polled.done = true;
        polled.contents = failed(problem.what());
    }
    return polled;
}

void Session::end_read(std::uint64_t id) const {
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->reads.find(id);
        if (found == state->reads.end()) return;
        if (state->session && found->second.handle.is_valid()) state->session->remove_torrent(found->second.handle);
        state->reads.erase(found);
    } catch (std::exception const&) {
        // Nothing to tell: the read is over either way.
    }
}

rust::String Session::start_download(DownloadParams const& wanted) const {
    try {
        lt::error_code error;
        lt::span<char const> const metadata(reinterpret_cast<char const*>(wanted.metadata.data()),
                                            static_cast<std::ptrdiff_t>(wanted.metadata.size()));
        lt::add_torrent_params const loaded = lt::load_torrent_buffer(metadata, error, lt::load_torrent_limits{});
        if (error || !loaded.ti) return rust::String(error ? error.message() : "no torrent in its metadata");
        lt::add_torrent_params params = loaded;
        prepare_download(params, wanted, false);
        // From its resume data when it has some, and its files still fit it: the pieces it has and the blocks of those
        // it was in the middle of, so its files aren't checked again and nothing it had is fetched again. Otherwise
        // libtorrent checks its files.
        std::string refused;
        if (!wanted.resume_data.empty()) {
            lt::span<char const> const resume(reinterpret_cast<char const*>(wanted.resume_data.data()),
                                              static_cast<std::ptrdiff_t>(wanted.resume_data.size()));
            lt::add_torrent_params resumed = lt::read_resume_data(resume, error, lt::load_torrent_limits{});
            if (error) {
                refused = "its resume data couldn't be read: " + error.message();
                error.clear();
            } else {
                resumed.ti = loaded.ti;
                // Its trackers as kept, else as its metadata names them.
                if (resumed.trackers.empty()) {
                    resumed.trackers = loaded.trackers;
                    resumed.tracker_tiers = loaded.tracker_tiers;
                }
                prepare_download(resumed, wanted, true);
                refused = files_changed(resumed);
                if (refused.empty()) params = std::move(resumed);
            }
        }

        std::lock_guard<std::mutex> lock(state->mutex);
        if (!state->session) return rust::String("the session has ended");
        if (state->downloads.count(wanted.key) > 0) return rust::String();
        params.max_connections = state->peers_per_torrent;
        Download download;
        download.leaves_some_out = std::find(wanted.wanted.begin(), wanted.wanted.end(), false) != wanted.wanted.end();
        download.refused = refused;
        download.handle = state->session->add_torrent(std::move(params), error);
        if (error) return rust::String(error.message());
        if (state->dht_ready) download.next_lookup = steady::now() + DOWNLOAD_LOOKUP_EVERY;
        state->downloads.emplace(wanted.key, std::move(download));
        return rust::String();
    } catch (std::exception const& problem) {
        return rust::String(problem.what());
    }
}

void Session::pause_download(std::int64_t key) const {
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found != state->downloads.end()) found->second.handle.pause();
    } catch (std::exception const&) {
        // A torrent that's gone has nothing left to pause.
    }
}

void Session::resume_download(std::int64_t key) const {
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end()) return;
        // A torrent stopped on an error goes on once it's cleared.
        found->second.handle.clear_error();
        found->second.handle.resume();
    } catch (std::exception const&) {
        // A torrent that's gone has nothing left to resume.
    }
}

void Session::remove_download(std::int64_t key) const {
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end() || !state->session) return;
        lt::torrent_handle const handle = found->second.handle;
        state->downloads.erase(found);
        if (handle.is_valid()) state->session->remove_torrent(handle);
    } catch (std::exception const&) {
        // A torrent that's gone has nothing left to remove.
    }
}

rust::String Session::release_download(std::int64_t key) const {
    try {
        std::unique_lock<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end() || !state->session) return rust::String();
        lt::torrent_handle const handle = found->second.handle;
        bool released = true;
        if (handle.is_valid()) {
            // Paused, its peers are gone and no block comes in; the flush ends once every block it had is written and
            // its files are closed.
            handle.pause();
            found->second.flushed = false;
            handle.flush_cache();
            auto const deadline = steady::now() + RELEASE_WAIT;
            while (true) {
                state->take_alerts();
                // Looked for again each time, as the lock is let go meanwhile.
                found = state->downloads.find(key);
                if (found == state->downloads.end() || !state->session) return rust::String();
                if (found->second.flushed || !handle.is_valid()) break;
                if (steady::now() >= deadline) {
                    released = false;
                    break;
                }
                lock.unlock();
                std::this_thread::sleep_for(std::chrono::milliseconds(20));
                lock.lock();
            }
        }
        state->downloads.erase(found);
        if (handle.is_valid()) state->session->remove_torrent(handle);
        return rust::String(released ? "" : "its files weren't let go of in time");
    } catch (std::exception const& problem) {
        return rust::String(problem.what());
    }
}

rust::String Session::rename_download_files(std::int64_t key, rust::Slice<const rust::String> file_paths) const {
    struct RenameStep {
        lt::file_index_t index;
        std::string old_path;
        std::string new_path;
    };
    try {
        std::unique_lock<std::mutex> lock(state->mutex);
        if (!state->session) return rust::String("the session has ended");
        auto found = state->downloads.find(key);
        if (found == state->downloads.end() || !found->second.handle.is_valid()) {
            return rust::String("the torrent isn't active in the session");
        }
        lt::torrent_handle const handle = found->second.handle;
        std::shared_ptr<const lt::torrent_info> info = handle.torrent_file();
        if (!info) return rust::String("the torrent metadata isn't loaded yet");

        lt::file_storage const& files = info->layout();
        lt::renamed_files const current = handle.get_renamed_files();
        lt::info_hash_t const hashes = handle.info_hashes();
        std::vector<RenameStep> steps;
        std::size_t place = 0;
        for (lt::file_index_t index : files.file_range()) {
            if (files.pad_file_at(index)) continue;
            if (place < file_paths.size()) {
                std::string const target = normalized_slashes(std::string(file_paths[place]));
                std::string const existing = normalized_slashes(current.file_path(files, index));
                if (existing == set_aside_name(hashes, index)) {
                    ++place;
                    continue;
                }
                if (!target.empty() && target != existing) {
                    steps.push_back(RenameStep{index, existing, target});
                }
            }
            ++place;
        }
        if (steps.empty()) return rust::String();

        std::vector<RenameStep> completed;
        for (RenameStep const& step : steps) {
            handle.rename_file(step.index, step.new_path);
            std::string const error = state->wait_for_rename(lock, hashes, step.index);
            if (!error.empty()) {
                for (auto it = completed.rbegin(); it != completed.rend(); ++it) {
                    if (handle.is_valid()) {
                        handle.rename_file(it->index, it->old_path);
                        (void)state->wait_for_rename(lock, hashes, it->index);
                    }
                }
                return rust::String(error);
            }
            completed.push_back(step);
        }
        return rust::String();
    } catch (std::exception const& problem) {
        return rust::String(problem.what());
    }
}

rust::Vec<DownloadStatus> Session::download_statuses() const {
    rust::Vec<DownloadStatus> statuses;
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        if (!state->session) return statuses;
        state->take_alerts();
        state->look_up();
        for (auto& [key, download] : state->downloads) {
            if (!download.handle.is_valid()) continue;
            lt::torrent_status const status = download.handle.status(
                lt::torrent_handle::query_accurate_download_counters | lt::torrent_handle::query_pieces);
            DownloadStatus shown{};
            shown.key = key;
            if (status.errc) {
                shown.error = rust::String(status.errc.message());
                if (status.error_file >= lt::file_index_t{0}) {
                    if (std::shared_ptr<const lt::torrent_info> info = download.handle.torrent_file()) {
                        lt::file_storage const& files = info->layout();
                        if (status.error_file < files.end_file()) {
                            shown.error = rust::String(std::string(shown.error) + " (" +
                                                       path_of(files, status.error_file) + ")");
                        }
                    }
                }
            }
            shown.files_changed = rust::String(download.refused);
            if (status.flags & lt::torrent_flags::paused) {
                shown.phase = PHASE_PAUSED;
            } else if (status.state == lt::torrent_status::checking_resume_data) {
                // A moment: its resume data against its files, before it goes on without checking them.
                shown.phase = PHASE_STARTING;
            } else if (status.state == lt::torrent_status::checking_files) {
                shown.phase = PHASE_CHECKING;
                shown.checked = status.progress;
            } else if (status.is_finished) {
                // Complete once what it has is written to its files, not before.
                if (!download.flush_asked) {
                    download.flush_asked = true;
                    download.flushed = false;
                    download.handle.flush_cache();
                }
                shown.phase = download.flushed ? PHASE_COMPLETE : PHASE_DOWNLOADING;
            } else {
                download.flush_asked = false;
                shown.phase = PHASE_DOWNLOADING;
            }
            shown.done = static_cast<std::uint64_t>(std::max<std::int64_t>(status.total_wanted_done, 0));
            shown.wanted = static_cast<std::uint64_t>(std::max<std::int64_t>(status.total_wanted, 0));
            // libtorrent counts whole pieces, and a piece shared with a file not wanted counts whole: count the files
            // wanted instead, by their own bytes.
            if (download.leaves_some_out) {
                if (std::shared_ptr<const lt::torrent_info> info = download.handle.torrent_file()) {
                    lt::file_storage const& files = info->layout();
                    std::vector<lt::download_priority_t> const priorities = download.handle.get_file_priorities();
                    std::vector<std::int64_t> const bytes = download.handle.file_progress(lt::torrent_handle::piece_granularity);
                    shown.done = 0;
                    shown.wanted = 0;
                    for (lt::file_index_t index : files.file_range()) {
                        auto const place = static_cast<std::size_t>(static_cast<int>(index));
                        if (files.pad_file_at(index) || place >= priorities.size() || priorities[place] == lt::dont_download) continue;
                        shown.wanted += static_cast<std::uint64_t>(files.file_size(index));
                        if (place < bytes.size()) shown.done += static_cast<std::uint64_t>(std::max<std::int64_t>(bytes[place], 0));
                    }
                }
            }
            shown.download_rate = static_cast<std::uint64_t>(std::max(status.download_payload_rate, 0));
            shown.upload_rate = static_cast<std::uint64_t>(std::max(status.upload_payload_rate, 0));
            shown.downloaded = static_cast<std::uint64_t>(std::max<std::int64_t>(status.total_payload_download, 0));
            shown.uploaded = static_cast<std::uint64_t>(std::max<std::int64_t>(status.total_payload_upload, 0));
            shown.peers = static_cast<std::uint32_t>(std::max(status.num_peers, 0));
            shown.seeds = static_cast<std::uint32_t>(std::max(status.num_seeds, 0));
            // While it downloads, each piece: not wanted, had, missing, or missing and no peer connected has it. That
            // last only with peers connected: without any, none has any piece, which the core says otherwise.
            if (shown.phase == PHASE_DOWNLOADING) {
                std::vector<int> availability;
                if (status.num_peers > 0) download.handle.piece_availability(availability);
                std::vector<lt::download_priority_t> priorities;
                if (download.leaves_some_out) priorities = download.handle.get_piece_priorities();
                int const count = status.pieces.size();
                shown.pieces.reserve(static_cast<std::size_t>(std::max(count, 0)));
                for (int index = 0; index < count; ++index) {
                    auto const place = static_cast<std::size_t>(index);
                    std::uint8_t code = PIECE_MISSING;
                    if (place < priorities.size() && priorities[place] == lt::dont_download) {
                        code = PIECE_NOT_WANTED;
                    } else if (status.pieces.get_bit(lt::piece_index_t{index})) {
                        code = PIECE_HAD;
                    } else if (place < availability.size() && availability[place] == 0) {
                        code = PIECE_UNAVAILABLE;
                    }
                    shown.pieces.push_back(code);
                }
            }
            for (lt::announce_entry const& tracker : download.handle.trackers()) {
                TrackerState known{};
                known.url = rust::String(tracker.url);
                auto answer = download.answers.find(tracker.url);
                if (answer != download.answers.end()) {
                    known.answer = answer->second.kind;
                    known.message = rust::String(answer->second.message);
                    known.peers = answer->second.peers;
                } else {
                    known.answer = ANSWER_NOT_YET;
                }
                shown.trackers.push_back(std::move(known));
            }
            statuses.push_back(std::move(shown));
        }
    } catch (std::exception const&) {
        // What was gathered so far is all there is.
    }
    return statuses;
}

FileProgress Session::file_progress(std::int64_t key) const {
    FileProgress progress{};
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end() || !found->second.handle.is_valid()) return progress;
        std::shared_ptr<const lt::torrent_info> info = found->second.handle.torrent_file();
        if (!info) return progress;
        std::vector<std::int64_t> const bytes =
            found->second.handle.file_progress(lt::torrent_handle::piece_granularity);
        lt::file_storage const& files = info->layout();
        for (lt::file_index_t index : files.file_range()) {
            if (files.pad_file_at(index)) continue;
            auto const place = static_cast<std::size_t>(static_cast<int>(index));
            progress.bytes.push_back(place < bytes.size() ? static_cast<std::uint64_t>(std::max<std::int64_t>(bytes[place], 0))
                                                          : 0);
        }
        progress.found = true;
    } catch (std::exception const&) {
        progress.found = false;
    }
    return progress;
}

rust::Vec<PeerState> Session::download_peers(std::int64_t key) const {
    rust::Vec<PeerState> peers;
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end() || !found->second.handle.is_valid()) return peers;
        std::vector<lt::peer_info> connected;
        found->second.handle.get_peer_info(connected);
        for (lt::peer_info const& peer : connected) {
            PeerState shown{};
            std::ostringstream address;
            address << peer.remote_endpoint();
            shown.address = rust::String(address.str());
            shown.client = rust::String(peer.client);
            shown.download_rate = static_cast<std::uint64_t>(std::max(peer.payload_down_speed, 0));
            shown.upload_rate = static_cast<std::uint64_t>(std::max(peer.payload_up_speed, 0));
            shown.progress = peer.progress;
            peers.push_back(std::move(shown));
        }
    } catch (std::exception const&) {
        // The peers gathered so far are all there is.
    }
    return peers;
}

rust::Vec<ResumeData> Session::save_resume_data(rust::Slice<const std::int64_t> keys, bool changed_only) const {
    rust::Vec<ResumeData> answers;
    try {
        std::unique_lock<std::mutex> lock(state->mutex);
        if (!state->session) return answers;
        auto const deadline = steady::now() + RESUME_DATA_WAIT;
        // Takes the alerts until `done` says so, the time is up or the session ends, letting the lock go meanwhile.
        auto const wait_until = [&](auto const& done) {
            while (true) {
                state->take_alerts();
                if (done() || steady::now() >= deadline || !state->session) return;
                lock.unlock();
                std::this_thread::sleep_for(std::chrono::milliseconds(20));
                lock.lock();
            }
        };
        auto const each_asked = [&](std::vector<std::int64_t> const& asked, auto const& test) {
            return std::all_of(asked.begin(), asked.end(), [&](std::int64_t key) {
                auto found = state->downloads.find(key);
                return found == state->downloads.end() || test(found->second);
            });
        };
        std::vector<std::int64_t> asked;
        for (std::int64_t key : keys) {
            auto found = state->downloads.find(key);
            if (found == state->downloads.end() || !found->second.handle.is_valid()) continue;
            asked.push_back(key);
        }
        // The blocks of the pieces it's in the middle of are written to its files first: until they are, libtorrent
        // keeps them in its cache and leaves them out of the resume data, so they'd be fetched again.
        for (std::int64_t key : asked) {
            Download& download = state->downloads.at(key);
            download.resume_flushed = false;
            download.handle.flush_cache();
        }
        wait_until([&] { return each_asked(asked, [](Download const& download) { return download.resume_flushed; }); });
        lt::resume_data_flags_t flags = lt::torrent_handle::flush_disk_cache;
        if (changed_only) flags |= lt::torrent_handle::only_if_modified;
        for (std::int64_t key : asked) {
            auto found = state->downloads.find(key);
            if (found == state->downloads.end() || !found->second.handle.is_valid()) continue;
            found->second.resume_asked = true;
            found->second.resume.clear();
            found->second.handle.save_resume_data(flags);
        }
        wait_until([&] { return each_asked(asked, [](Download const& download) { return !download.resume_asked; }); });
        for (std::int64_t key : asked) {
            auto found = state->downloads.find(key);
            if (found == state->downloads.end()) continue;
            Download& download = found->second;
            download.resume_asked = false;
            if (download.resume.empty()) continue;
            ResumeData answer{};
            answer.key = key;
            answer.bytes.reserve(download.resume.size());
            for (std::uint8_t byte : download.resume) answer.bytes.push_back(byte);
            download.resume.clear();
            answers.push_back(std::move(answer));
        }
    } catch (std::exception const&) {
        // The answers gathered so far are all there are.
    }
    return answers;
}

void Session::apply_settings(SessionSettings const& settings) const {
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        if (!state->session) return;
        std::string const listen_interfaces(settings.listen_interfaces);
        std::string const proxy = std::string(settings.proxy_host) + ":" + std::to_string(settings.proxy_port) + ":" +
                                  std::string(settings.proxy_user);
        bool const listening_changed = listen_interfaces != state->listen_interfaces || proxy != state->proxy;
        bool const forwarding_changed = listening_changed || settings.port_forwarding != state->port_forwarding;
        // What came of the settings before is read first, and forgotten once they change: where it listens, and who
        // connected in, with the port; the router's answers with the port or port forwarding. libtorrent says nothing
        // again of sockets it keeps.
        state->take_alerts();
        if (listening_changed) {
            state->observed.listening.clear();
            state->observed.failures.clear();
            state->observed.connected_in_v4 = false;
            state->observed.connected_in_v6 = false;
        }
        bool const proxy_changed = proxy != state->proxy;
        if (proxy != state->proxy) state->observed.proxy_error.clear();
        state->proxy = proxy;
        if (forwarding_changed) {
            state->observed.forwarded = false;
            state->observed.forwarded_port = 0;
            state->observed.forwarding_error.clear();
        }
        // The DHT starts again from its first nodes, and lookups wait for it.
        if (!settings.dht) state->dht_ready = false;
        state->listen_interfaces = listen_interfaces;
        state->port_forwarding = settings.port_forwarding;
        int const peers = max_connections(settings.peers_per_torrent);
        if (peers != state->peers_per_torrent) {
            state->peers_per_torrent = peers;
            for (auto& [key, download] : state->downloads) {
                if (download.handle.is_valid()) download.handle.set_max_connections(peers);
            }
        }
        state->session->apply_settings(settings_of(settings));
        // libtorrent keeps the connections open when the proxy changes, so one set would leave them going around it.
        // Each download and read ends them and forgets its peers, which the way before may have failed to reach (a
        // proxy that couldn't be), then asks its trackers for them again, the new way.
        if (proxy_changed) {
            auto const anew = [](lt::torrent_handle& handle) {
                if (!handle.is_valid()) return;
                handle.clear_peers();
                handle.force_reannounce();
            };
            for (auto& [key, download] : state->downloads) anew(download.handle);
            for (auto& [id, read] : state->reads) anew(read.handle);
        }
    } catch (std::exception const&) {
        // A session that's ending keeps the settings it had.
    }
}

NetworkState Session::network() const {
    NetworkState network{};
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        if (!state->session) return network;
        state->take_alerts();
        network.running = true;
        Observed const& observed = state->observed;
        for (std::uint16_t port : observed.listening) network.listening.push_back(port);
        for (ListenFailure const& failure : observed.failures) {
            ListenFailure copy{};
            copy.port = failure.port;
            copy.taken = failure.taken;
            copy.error = failure.error;
            network.failures.push_back(std::move(copy));
        }
        if (!state->port_forwarding) {
            network.forwarding = FORWARDING_NOT_ASKED;
        } else if (observed.forwarded) {
            network.forwarding = FORWARDING_DONE;
            network.forwarded_port = observed.forwarded_port;
            network.by_upnp = observed.forwarded_by_upnp;
        } else if (!observed.forwarding_error.empty()) {
            network.forwarding = FORWARDING_FAILED;
            network.forwarding_error = rust::String(observed.forwarding_error);
            network.by_upnp = observed.forwarding_error_by_upnp;
        } else {
            network.forwarding = FORWARDING_NO_ANSWER;
        }
        network.connected_in_v4 = observed.connected_in_v4;
        network.connected_in_v6 = observed.connected_in_v6;
        network.proxy_error = rust::String(observed.proxy_error);
    } catch (std::exception const&) {
        // What was gathered so far is all there is.
    }
    return network;
}

std::uint16_t Session::listen_port() const {
    std::lock_guard<std::mutex> lock(state->mutex);
    if (!state->session || !state->session->is_listening()) return 0;
    return state->session->listen_port();
}

void Session::connect_peer(std::int64_t key, rust::Str address, std::uint16_t port) const {
    try {
        std::lock_guard<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end()) return;
        found->second.handle.connect_peer(lt::tcp::endpoint(lt::make_address(text_of(address)), port));
    } catch (std::exception const&) {
        // An address that can't be read is a peer that can't be reached.
    }
}

rust::String version() { return rust::String(lt::version()); }

Contents read_torrent_file(rust::Slice<const std::uint8_t> bytes) {
    try {
        lt::error_code error;
        lt::add_torrent_params params = lt::load_torrent_buffer(span_of(bytes), error, lt::load_torrent_limits{});
        if (error || !params.ti) return failed(error ? error.message() : "no torrent in it");
        Contents contents = describe(*params.ti);
        // A .torrent file's trackers are in the parameters it gives, not in its info section.
        for (std::string const& tracker : params.trackers) contents.trackers.push_back(rust::String(tracker));
        return contents;
    } catch (std::exception const& problem) {
        return failed(problem.what());
    }
}

Made make_torrent(rust::Str folder, std::uint8_t kind, std::uint32_t piece_size, bool private_torrent) {
    Made made{};
    try {
        lt::create_flags_t flags{};
        if (kind == 1) flags = lt::create_torrent::v1_only;
        if (kind == 2) flags = lt::create_torrent::v2_only;
        std::string const path = text_of(folder);
        lt::create_torrent torrent(lt::list_files(path, flags), static_cast<int>(piece_size), flags);
        torrent.set_priv(private_torrent);
        std::string parent = path;
        auto const cut = parent.find_last_of("\\/");
        parent = cut == std::string::npos ? std::string(".") : parent.substr(0, cut);
        lt::error_code error;
        lt::set_piece_hashes(torrent, parent, error);
        if (error) {
            made.error = rust::String(error.message());
            return made;
        }
        for (char byte : torrent.generate_buf()) made.torrent.push_back(static_cast<std::uint8_t>(byte));
        made.ok = true;
    } catch (std::exception const& problem) {
        made.error = rust::String(problem.what());
    }
    return made;
}

}  // namespace tsundoku_libtorrent
