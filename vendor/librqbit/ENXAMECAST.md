# Patched copy of librqbit 9.1.0

Copy of the [librqbit](https://crates.io/crates/librqbit) 9.1.0 crate (rqbit, Apache-2.0 license, https://github.com/ikatson/rqbit), used by the `[patch.crates-io]` section of the root `Cargo.toml`.

Three changes. All modified sections are marked with `ENXAMECAST:`.

## Pausing uploads

A switch to pause sending data (upload) while the session is running, used by the "Share with the swarm while I watch" option.

- `Session::set_upload_paused` / `Session::is_upload_paused` (`src/session.rs`): the switch is an `AtomicBool` in the session, shared with all torrents (`ManagedTorrentOptions::upload_paused` in `src/torrent_state/mod.rs`).
- While paused, the client sends neither the bitfield nor `HAVE` messages, so other peers do not know it has pieces.
- Piece requests that arrive anyway are ignored without dropping the connection, because that peer may be sending data to us. Whatever was already in the send queue is discarded (`src/torrent_state/live/mod.rs`).
- The original `disable-upload` option is unchanged. The difference is that the dynamic pause does not discard new peers when the torrent has no files selected: Enxamecast never selects files, and without this the peers found before the player opens the stream would be lost.

The upload speed limit needed no change: it uses `Session::ratelimits.set_upload_bps`, which already exists in 9.1.

## Keeping peers while the look-ahead is full

librqbit dropped any peer that sent nothing for 10 seconds. When everything ahead of the player is already downloaded, that is the normal behavior of a seeder, so all of them were dropped, with a reconnection delay that grew up to 1 hour, and the video stalled until it was reopened.

- The read timeout now drops a peer only if it owes us requested data, if it is choking us, or after 3 minutes of total silence (`PeerConnectionHandler::peer_silence`, `src/peer_connection.rs`).
- Peers that already worked are retried after at most 30 seconds (`USEFUL_PEER_MAX_BACKOFF`, `src/torrent_state/live/mod.rs`).

## Opening a stream while peers are being disconnected

When there is nothing left to download, librqbit disconnects the seeders. A stream opened at that moment could lose them forever. Now the peer only changes state when its connection really ends (`disconnect_all_peers_that_have_full_torrent`), and goes back to the queue if a stream needs it (`on_peer_died`); the stream is registered before looking for idle peers (`src/torrent_state/streaming.rs`).

To update librqbit, reapply these changes to the new version, or delete this folder if the new version has its own way to pause uploads.
