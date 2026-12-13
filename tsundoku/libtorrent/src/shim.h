// The C++ side of the bridge: libtorrent's session, its reads and its downloads, declared for cxx (see src/lib.rs).
#pragma once
#include <cstdint>
#include <memory>

#include "rust/cxx.h"

namespace tsundoku_libtorrent {

struct Contents;
struct Started;
struct Polled;
struct SessionSettings;
struct DownloadParams;
struct DownloadStatus;
struct FileProgress;
struct PeerState;
struct Made;
struct ResumeData;
struct NetworkState;

// libtorrent's own version, as it names itself ("2.1.3.0").
rust::String version();

// What a .torrent file's bytes hold, without the network.
Contents read_torrent_file(rust::Slice<const std::uint8_t> bytes);

// A .torrent file of a folder's files, made and hashed by libtorrent: `kind` 1 for v1 only, 2 for v2 only, anything
// else for a hybrid; private when asked, so the DHT and local discovery never hear of it. For tests, which need torrents
// whose pieces match real files.
Made make_torrent(rust::Str folder, std::uint8_t kind, std::uint32_t piece_size, bool private_torrent);

// One libtorrent session, which reads and downloads share. Every method takes the session's lock, so it's used from
// any thread. `close` ends it; anything asked of it afterwards fails or does nothing.
class Session {
public:
    explicit Session(SessionSettings const& settings);
    ~Session();
    Session(Session const&) = delete;
    Session& operator=(Session const&) = delete;

    // A magnet link's read: its torrent is added so that nothing of its files is downloaded and nothing is uploaded,
    // until a peer sends its metadata. `poll_read` says whether it came, and `end_read` removes the torrent.
    Started start_read(rust::Str link, rust::Str work_folder) const;
    Polled poll_read(std::uint64_t id) const;
    void end_read(std::uint64_t id) const;

    // Downloads, each known by the caller's key. Starting a key the session has already changes nothing.
    rust::String start_download(DownloadParams const& params) const;
    void pause_download(std::int64_t key) const;
    void resume_download(std::int64_t key) const;
    // Removes a download, deleting its files with `delete_files` and waiting until they are: why some couldn't be,
    // else empty.
    rust::String remove_download(std::int64_t key, bool delete_files) const;
    // Renames one or more files of an active download in place (paths in the torrent's non-pad file order): why it
    // couldn't be, else empty.
    rust::String rename_download_files(std::int64_t key, rust::Slice<const rust::String> file_paths) const;
    // Deletes what a torrent downloaded into `save_path`, for one the session hasn't: why it couldn't, else empty.
    rust::String delete_download_files(rust::Slice<const std::uint8_t> metadata,
                                       rust::Str save_path,
                                       rust::Slice<const rust::String> file_paths) const;
    rust::Vec<DownloadStatus> download_statuses() const;
    FileProgress file_progress(std::int64_t key) const;
    // The peers a download is connected to now.
    rust::Vec<PeerState> download_peers(std::int64_t key) const;
    // Asks each download for its resume data and waits for the answers, letting the lock go meanwhile: one for each
    // that answered; with `changed_only`, none for one that hasn't changed since its last.
    rust::Vec<ResumeData> save_resume_data(rust::Slice<const std::int64_t> keys, bool changed_only) const;
    // Runs with these settings from now on, its downloads going on (all but `limit_local_peers`, fixed at the start).
    void apply_settings(SessionSettings const& settings) const;
    // What it knows of its network since its listening settings last changed: where it listens, the router's answer to
    // forwarding the port, whether a peer from outside connected in.
    NetworkState network() const;

    // The port it listens on, 0 when it doesn't.
    std::uint16_t listen_port() const;
    // Connects a download to a peer at an address, as if a tracker had named it: for tests on this PC.
    void connect_peer(std::int64_t key, rust::Str address, std::uint16_t port) const;
    // Ends the session: the trackers are told, waiting a moment for them.
    void close() const;

private:
    struct State;
    std::unique_ptr<State> state;
};

std::unique_ptr<Session> new_session(SessionSettings const& settings);

}  // namespace tsundoku_libtorrent
