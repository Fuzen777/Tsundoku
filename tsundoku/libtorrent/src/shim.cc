#include "tsundoku-libtorrent/src/shim.h"
#include "tsundoku-libtorrent/src/lib.rs.h"

#include <algorithm>
#include <chrono>
#include <climits>
#include <exception>
#include <map>
#include <memory>
#include <mutex>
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
#include <libtorrent/load_torrent.hpp>
#include <libtorrent/magnet_uri.hpp>
#include <libtorrent/peer_info.hpp>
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

namespace tsundoku_libtorrent {

namespace {

using steady = std::chrono::steady_clock;

// How often a magnet link's peers are looked up again through the DHT until its metadata arrives. Its first lookup goes
// out when it's added, before the DHT has bootstrapped, so it finds nobody, and libtorrent's own next one would only
// come dht_announce_interval later (15 minutes).
constexpr auto READ_LOOKUP_EVERY = std::chrono::seconds(10);

// How often a download without peers is looked up again through the DHT, for the same reason.
constexpr auto DOWNLOAD_LOOKUP_EVERY = std::chrono::seconds(60);

// How long removing a download with its files waits for them to be deleted.
constexpr auto DELETE_WAIT = std::chrono::seconds(30);

// How long closing the session waits for what the downloads have in memory to be written to their files.
constexpr auto FLUSH_WAIT = std::chrono::seconds(5);

// The DHT's first nodes.
constexpr char const* BOOTSTRAP_NODES =
    "dht.libtorrent.org:25401,router.bittorrent.com:6881,dht.transmissionbt.com:6881";

// Phases and tracker answers as lib.rs reads them.
constexpr std::uint8_t PHASE_CHECKING = 0;
constexpr std::uint8_t PHASE_DOWNLOADING = 1;
constexpr std::uint8_t PHASE_COMPLETE = 2;
constexpr std::uint8_t PHASE_PAUSED = 3;
constexpr std::uint8_t ANSWER_NOT_YET = 0;
constexpr std::uint8_t ANSWER_WORKING = 1;
constexpr std::uint8_t ANSWER_REFUSED = 2;
constexpr std::uint8_t ANSWER_UNREACHABLE = 3;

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
};

// Files being deleted, until libtorrent says they are.
struct Deletion {
    lt::info_hash_t hashes;
    bool done = false;
    std::string error;
};

lt::settings_pack settings_of(SessionSettings const& settings) {
    lt::settings_pack pack;
    pack.set_int(lt::settings_pack::alert_mask, lt::alert_category::status | lt::alert_category::error |
                                                    lt::alert_category::dht | lt::alert_category::tracker |
                                                    lt::alert_category::storage);
    pack.set_str(lt::settings_pack::listen_interfaces, std::string(settings.listen_interfaces));
    pack.set_bool(lt::settings_pack::enable_upnp, settings.port_forwarding);
    pack.set_bool(lt::settings_pack::enable_natpmp, settings.port_forwarding);
    pack.set_bool(lt::settings_pack::enable_lsd, settings.local_discovery);
    pack.set_bool(lt::settings_pack::enable_dht, settings.dht);
    if (settings.dht) pack.set_str(lt::settings_pack::dht_bootstrap_nodes, BOOTSTRAP_NODES);
    pack.set_int(lt::settings_pack::download_rate_limit, rate_limit(settings.download_limit));
    pack.set_int(lt::settings_pack::upload_rate_limit, rate_limit(settings.upload_limit));
    int const policy = settings.require_encryption ? lt::settings_pack::pe_forced : lt::settings_pack::pe_enabled;
    pack.set_int(lt::settings_pack::in_enc_policy, policy);
    pack.set_int(lt::settings_pack::out_enc_policy, policy);
    return pack;
}

}  // namespace

// The session and what it runs. Its lock is held by every method; `wait_for_deletion` lets it go while it waits.
struct Session::State {
    std::mutex mutex;
    std::unique_ptr<lt::session> session;
    bool dht_ready = false;
    std::map<std::uint64_t, Read> reads;
    std::uint64_t next_read = 1;
    std::map<std::int64_t, Download> downloads;
    std::vector<Deletion> deletions;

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
            if (lt::alert_cast<lt::dht_bootstrap_alert>(alert)) {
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
                    answer.message.clear();
                    answer.peers = static_cast<std::uint32_t>(std::max(reply->num_peers, 0));
                }
            } else if (auto* refused = lt::alert_cast<lt::tracker_error_alert>(alert)) {
                if (Download* download = download_of(refused->handle)) {
                    Answer& answer = download->answers[refused->tracker_url()];
                    std::string const reason = refused->failure_reason();
                    if (refused->error == lt::errors::tracker_failure) {
                        answer.kind = ANSWER_REFUSED;
                        answer.message = reason.empty() ? refused->error.message() : reason;
                    } else {
                        answer.kind = ANSWER_UNREACHABLE;
                        answer.message = refused->error.message();
                    }
                    answer.peers = 0;
                }
            } else if (auto* flushed = lt::alert_cast<lt::cache_flushed_alert>(alert)) {
                if (Download* download = download_of(flushed->handle)) download->flushed = true;
            } else if (auto* deleted = lt::alert_cast<lt::torrent_deleted_alert>(alert)) {
                for (Deletion& deletion : deletions) {
                    if (deletion.hashes == deleted->info_hashes) deletion.done = true;
                }
            } else if (auto* undeleted = lt::alert_cast<lt::torrent_delete_failed_alert>(alert)) {
                for (Deletion& deletion : deletions) {
                    if (!(deletion.hashes == undeleted->info_hashes)) continue;
                    deletion.done = true;
                    // A folder that holds other files besides the torrent's stays, as it should.
                    if (undeleted->error != boost::system::errc::directory_not_empty) {
                        deletion.error = undeleted->error.message();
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

    // Waits, letting the lock go meanwhile, until libtorrent has deleted the files of a torrent just removed with
    // them: why some couldn't be, else empty.
    std::string wait_for_deletion(std::unique_lock<std::mutex>& lock, lt::info_hash_t const& hashes) {
        deletions.push_back(Deletion{hashes, false, std::string()});
        auto const deadline = steady::now() + DELETE_WAIT;
        while (true) {
            take_alerts();
            auto found = std::find_if(deletions.begin(), deletions.end(),
                                      [&](Deletion const& deletion) { return deletion.hashes == hashes; });
            if (found == deletions.end()) return "the deletion was lost";
            if (found->done) {
                std::string const error = found->error;
                deletions.erase(found);
                return error;
            }
            if (steady::now() >= deadline || !session) {
                deletions.erase(found);
                return "its files weren't deleted in time";
            }
            lock.unlock();
            std::this_thread::sleep_for(std::chrono::milliseconds(50));
            lock.lock();
        }
    }
};

Session::Session(SessionSettings const& settings) : state(std::make_unique<State>()) {
    state->session = std::make_unique<lt::session>(lt::session_params(settings_of(settings)));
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
        lt::add_torrent_params params = lt::load_torrent_buffer(metadata, error, lt::load_torrent_limits{});
        if (error || !params.ti) return rust::String(error ? error.message() : "no torrent in its metadata");
        params.save_path = std::string(wanted.save_path);
        // Run by the core, which decides how many download at once, so never queued or paused by libtorrent.
        params.flags &= ~lt::torrent_flags::auto_managed;
        params.flags &= ~lt::torrent_flags::paused;
        // Each file wanted, by its place among the files that aren't padding.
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
        // A magnet link's trackers, which its metadata doesn't name.
        for (rust::String const& url : wanted.trackers) {
            std::string const tracker(url);
            if (std::find(params.trackers.begin(), params.trackers.end(), tracker) != params.trackers.end()) continue;
            params.trackers.push_back(tracker);
            if (!params.tracker_tiers.empty()) params.tracker_tiers.push_back(0);
        }

        std::lock_guard<std::mutex> lock(state->mutex);
        if (!state->session) return rust::String("the session has ended");
        if (state->downloads.count(wanted.key) > 0) return rust::String();
        Download download;
        download.leaves_some_out = std::find(wanted.wanted.begin(), wanted.wanted.end(), false) != wanted.wanted.end();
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

rust::String Session::remove_download(std::int64_t key, bool delete_files) const {
    try {
        std::unique_lock<std::mutex> lock(state->mutex);
        auto found = state->downloads.find(key);
        if (found == state->downloads.end() || !state->session) return rust::String();
        lt::torrent_handle const handle = found->second.handle;
        state->downloads.erase(found);
        if (!handle.is_valid()) return rust::String();
        lt::info_hash_t const hashes = handle.info_hashes();
        if (!delete_files) {
            state->session->remove_torrent(handle);
            return rust::String();
        }
        state->session->remove_torrent(handle, lt::session_handle::delete_files);
        return rust::String(state->wait_for_deletion(lock, hashes));
    } catch (std::exception const& problem) {
        return rust::String(problem.what());
    }
}

rust::String Session::delete_download_files(rust::Slice<const std::uint8_t> metadata, rust::Str save_path) const {
    try {
        lt::error_code error;
        lt::add_torrent_params params = lt::load_torrent_buffer(span_of(metadata), error, lt::load_torrent_limits{});
        if (error || !params.ti) return rust::String(error ? error.message() : "no torrent in its metadata");
        params.save_path = text_of(save_path);
        // Added only to be removed with its files: paused, taking nothing, so it never checks or touches them.
        params.flags &= ~lt::torrent_flags::auto_managed;
        params.flags |= lt::torrent_flags::paused;
        params.flags |= lt::torrent_flags::upload_mode;
        params.flags |= lt::torrent_flags::default_dont_download;
        params.trackers.clear();
        params.tracker_tiers.clear();

        std::unique_lock<std::mutex> lock(state->mutex);
        if (!state->session) return rust::String("the session has ended");
        lt::torrent_handle const handle = state->session->add_torrent(std::move(params), error);
        if (error) return rust::String(error.message());
        lt::info_hash_t const hashes = handle.info_hashes();
        state->session->remove_torrent(handle, lt::session_handle::delete_files);
        return rust::String(state->wait_for_deletion(lock, hashes));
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
            lt::torrent_status const status =
                download.handle.status(lt::torrent_handle::query_accurate_download_counters);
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
            if (status.flags & lt::torrent_flags::paused) {
                shown.phase = PHASE_PAUSED;
            } else if (status.state == lt::torrent_status::checking_files ||
                       status.state == lt::torrent_status::checking_resume_data) {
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
