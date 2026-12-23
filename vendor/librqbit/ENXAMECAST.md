# Patched copy of librqbit 9.1.0

Copy of the [librqbit](https://crates.io/crates/librqbit) 9.1.0 crate (rqbit, Apache-2.0 license, https://github.com/ikatson/rqbit), used by the `[patch.crates-io]` section of the root `Cargo.toml`.

Only change: a switch to pause sending data (upload) while the session is running, used by the "Share with the swarm while I watch" option. All modified sections are marked with `ENXAMECAST:`.

- `Session::set_upload_paused` / `Session::is_upload_paused` (`src/session.rs`): the switch is an `AtomicBool` in the session, shared with all torrents (`ManagedTorrentOptions::upload_paused` in `src/torrent_state/mod.rs`).
- While paused, the client sends neither the bitfield nor `HAVE` messages, so other peers do not know it has pieces.
- Piece requests that arrive anyway are ignored without dropping the connection, because that peer may be sending data to us. Whatever was already in the send queue is discarded (`src/torrent_state/live/mod.rs`).
- The original `disable-upload` option is unchanged. The difference is that the dynamic pause does not discard new peers when the torrent has no files selected: Enxamecast never selects files, and without this the peers found before the player opens the stream would be lost.

The upload speed limit needed no change: it uses `Session::ratelimits.set_upload_bps`, which already exists in 9.1.

To update librqbit, reapply these changes to the new version, or delete this folder if the new version has its own way to pause uploads.
