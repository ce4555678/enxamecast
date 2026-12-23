# Enxamecast

A program for Windows and Linux that opens a magnet link, shows the videos in the torrent and plays the one you choose in its own window while it arrives from the swarm. The pieces of the video stay in memory only, like the buffer of an online player, and nothing is written to disk. You can also build video libraries in SQLite, and export and import them to trade with other people.

> **Terms of use.** Enxamecast is a neutral tool: it does not include, host or recommend any content. Only open what you have the right to watch. The full text is in [TERMS.md](TERMS.md) (also in [Portuguese](TERMOS.md), the reference text, and [Spanish](TERMINOS.md)) and appears the first time the program opens. It is not legal advice.

## How it works

```
magnet link ──► librqbit (BitTorrent) ──► RAM buffer (configurable limit)
                     ▲                          │
                     │ requests only the        ▼
                     │ pieces it needs
                     └──────────────── local HTTP server (127.0.0.1 + token)
                                                │  with Range support
                                                ▼
                                  the app's player (<video>),
                                  directly or through FFmpeg
```

1. **Opening the magnet.** The app fetches only the metadata (the file list) and stores it in SQLite, along with the cached `.torrent`. Next time it opens instantly.
2. **Playing.** The torrent enters librqbit with no files selected. What gets downloaded is decided by what the player reads (or FFmpeg, which reads through the same server): the local server asks librqbit for the range it needs, and librqbit prioritizes the pieces at that point (32 MB ahead).
3. **Memory-only buffer.** The torrent's storage is a map of pieces in RAM (`crates/enxame-core/src/engine/memory.rs`). When it goes over the limit (256 MB by default, adjustable from 64 MB to 4 GB in Settings), pieces already left behind are evicted, starting with the least recently used. The range around the read position is never discarded.
4. **Seeking back.** If the player goes back to a range that has already left memory, the read fails and the engine reopens the torrent with a new buffer and downloads that range again. For the viewer, it is a pause of a few seconds, just like an online player buffering again.
5. **Closing.** When you leave the player, the torrent stays open for 90 seconds (in case you play it again) and is then closed, freeing the memory. Closing the app frees everything.

MP4 with H.264 and AAC plays directly. In other cases FFmpeg either changes only the container (H.264 in MKV, for example) or re-encodes to H.264 at up to 1080p (HEVC, VP9, AV1...), which uses CPU.

The app saves the position every 5 seconds, and next time the video resumes where it stopped.

In torrents with several videos, when one ends the next starts by itself, in list order ("Episode 2" comes before "Episode 10"). The **Next video** button or the `N` key skips right away.

### What changes by not writing to disk

- Going back to a point that has already left the buffer downloads that range again. Increase the buffer if you often seek back a lot.
- Enxamecast only sends other people the pieces that are in memory at that moment. It contributes less to the swarm than a client that keeps the whole file.
- librqbit asks for a working folder, but it stays empty (the automated test checks this).

## Technologies

Everything in Rust:

| Part | Library |
|---|---|
| App window | [Tauri 2](https://tauri.app) |
| Interface | [Leptos 0.8](https://leptos.dev) compiled to WebAssembly with [Trunk](https://trunkrs.dev) |
| BitTorrent and streaming | [librqbit 9.1](https://github.com/ikatson/rqbit) with custom in-memory storage |
| Video server | [axum](https://github.com/tokio-rs/axum) |
| Database | [rusqlite](https://github.com/rusqlite/rusqlite) (bundled SQLite) |
| Player | the webview's `<video>`, with [FFmpeg](https://ffmpeg.org) for remuxing, transcoding and subtitles |

## Structure

```
crates/enxame-shared/   types used by the backend and the interface, app name (APP_NAME)
crates/enxame-core/     engine: magnet, database, libraries, in-memory torrent, server, FFmpeg
  src/engine/memory.rs    the limited RAM buffer
  src/engine/server.rs    local HTTP server with Range
  src/library_io.rs       library export and import
  tests/streaming.rs      end-to-end test with a local seeder
  examples/tocar.rs       tests a magnet from the terminal, without the interface
  examples/semear.rs      shares a folder as a torrent, for testing
src-tauri/              Tauri app (commands called by the interface)
ui/                     Leptos interface (views, components, styles.css)
TERMS.md                terms of use (the app shows this same text; TERMOS.md and
                        TERMINOS.md are the Portuguese and Spanish versions)
```

The app name lives in a single constant, `APP_NAME` in `crates/enxame-shared/src/lib.rs`, plus the `productName` in `src-tauri/tauri.conf.json`.

## Running it

### 1. Prerequisites

- Rust through [rustup](https://rustup.rs) and the WebAssembly target:
  ```
  rustup target add wasm32-unknown-unknown
  ```
- Trunk and the Tauri CLI:
  ```
  cargo install trunk --locked
  cargo install tauri-cli --version "^2" --locked
  ```
- FFmpeg installed, with `ffmpeg` and `ffprobe` ([ffmpeg.org](https://ffmpeg.org)). Without it no video plays. The app uses the copy that came in the installer, if there is one, and otherwise looks in the PATH and in the usual places (on Windows, also in `Program Files\ffmpeg\bin`).
- On Linux, the `gstreamer1.0-libav` plugin, which WebKitGTK uses to decode H.264 and AAC.
- System dependencies for Tauri, following the [official guide](https://tauri.app/start/prerequisites/):
  - **Windows:** WebView2 (already included in Windows 10 and 11) and the Visual Studio C++ tools.
  - **Linux (Debian/Ubuntu):**
    ```
    sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev build-essential pkg-config libssl-dev
    ```

### 2. Development

In the project folder:

```
cargo tauri dev
```

This starts the interface with Trunk (port 1420) and opens the app window, reloading when you change the code.

### 3. Installer

```
cargo tauri build
```

The installer ends up in `target/release/bundle/`: `.exe` (NSIS) and `.msi` on Windows, `.deb`, `.rpm` and `.AppImage` on Linux. Each system builds only its own installers, so the Windows one has to be built on Windows.

Built like this, the installers do not carry FFmpeg. To include it in the Windows installers and the `.AppImage`, as the GitHub workflow does, download it first and pass the matching configuration (`python` and `ffmpeg-windows.conf.json` on Windows):

```
python3 scripts/ffmpeg.py
cargo tauri build --config src-tauri/ffmpeg-linux.conf.json
```

The script downloads a fixed version from [BtbN/FFmpeg-Builds](https://github.com/BtbN/FFmpeg-Builds) and checks its SHA-256. The `.deb` and the `.rpm` never carry it: they use the distribution's FFmpeg.

#### Installing on Linux (Ubuntu, Pop!_OS, Mint, Debian)

The `.deb` is built on Ubuntu 22.04, so it works on Ubuntu 22.04 or newer and derivatives (Pop!_OS 22.04 and 24.04, Linux Mint 21 and 22, Debian 12 and 13). It needs glibc 2.34 or newer.

```
sudo apt install ./Enxamecast_0.1.3_amd64.deb
```

apt also installs WebKitGTK, FFmpeg and the `gstreamer1.0-libav` plugin. Enxamecast then appears in the applications menu. To remove it: `sudo apt remove enxamecast`.

The `.AppImage` runs without installing (`chmod +x Enxamecast_0.1.3_amd64.AppImage` and open it) and carries its own FFmpeg. It still uses the system's GStreamer plugin for H.264 and AAC (`gstreamer1.0-libav`, or `gstreamer1-plugin-libav` on Fedora).

#### Windows installer

There are two ways:

- **On a computer with Windows 10 or 11:** install the prerequisites above (Rust, the WebAssembly target, Trunk, the Tauri CLI and the Visual Studio C++ tools), plus Python, and in the project folder run `python scripts/ffmpeg.py` and `cargo tauri build --config src-tauri/ffmpeg-windows.conf.json`. The installers end up in `target\release\bundle\nsis\` and `target\release\bundle\msi\`.
- **Through GitHub, without Windows:** push the project to a GitHub repository, open the **Actions** tab, choose **Instaladores** and click **Run workflow**. The workflow (`.github/workflows/instaladores.yml`) builds on GitHub's Windows and Linux servers and leaves the installers for download at the end of the run, under **Artifacts**.

The installers are not digitally signed, so Windows shows the SmartScreen warning the first time ("Windows protected your PC" → **More info** → **Run anyway**). Signing requires buying a code signing certificate.

#### Releasing a version

1. Update the version in `Cargo.toml` (`[workspace.package]`) and in `src-tauri/tauri.conf.json`; the two must match. If the dependencies changed, run `python3 scripts/licencas.py`.
2. Commit, create the tag and push:
   ```
   git tag -a v0.1.3 -m "Enxamecast 0.1.3"
   git push origin main v0.1.3
   ```
3. The workflow checks the version, builds on Windows and Linux and creates a draft under **Releases** with the installers. Test the files and click **Publish release**.

## Tests

```
cargo test -p enxame-shared -p enxame-core
```

There are 55 tests, including an end-to-end one (`tests/streaming.rs`) that needs no internet: it starts a local seeder, plays a 12 MB "video" with a buffer of only 3 MB and checks that:

- the content received through the local server is identical to the original;
- memory stayed close to the limit;
- going back to the beginning (already discarded) reopens the torrent and delivers the right bytes;
- jumps to the end of the file work (FFmpeg does this to read the MP4 and MKV index);
- an address with the wrong token delivers nothing;
- nothing from the video was written to disk.

### Testing with a real free movie

The Blender Foundation's open movies (Creative Commons license) have official torrents published on [webtorrent.io](https://webtorrent.io/free-torrents):

```
# Sintel
cargo run -p enxame-core --example tocar -- "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel&tr=http%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=wss%3A%2F%2Ftracker.webtorrent.dev"

# Big Buck Bunny
cargo run -p enxame-core --example tocar -- "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny&tr=http%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=wss%3A%2F%2Ftracker.webtorrent.dev"
```

The example lists the files, requests the first 8 MB of the video from the local server the way the player does (HTTP with `Range`) and shows the time to first byte, the speed and whether the start of the file really is a video. After the magnet you can choose the file by its number in the list and how many MB to read: for Sintel, `-- "magnet:..." 5 40` reads 40 MB of `Sintel.mp4`. These swarms depend on who is sharing at the moment.

Result on December 21, 2026, in a Linux container in the cloud (Upstash Box), reading through the local server: Sintel found the metadata in under 1 s, delivered the first byte of the video in 0.7 to 2.9 s, read 40 MB at 10.3 MB/s with 6 peers and wrote nothing from the video to disk.

The magnets above also carry an `http://` tracker. Networks that block UDP (some corporate networks and cloud containers) take down the DHT and the `udp://` trackers, and a magnet with only those gets no peers. The `wss://` one is for browser players, and librqbit ignores it.

### Testing without depending on other people

Share a folder of yours as a torrent and point the app at that local "seeder":

```
cargo run -p enxame-core --example semear -- /path/to/folder 51413
# copy the magnet it prints and, in another terminal:
ENXAMECAST_EXTRA_PEERS=127.0.0.1:51413 cargo tauri dev
```

`ENXAMECAST_EXTRA_PEERS` exists only for testing.

### Computer or container without IPv6

librqbit 9.1 could not open its tracker client where IPv6 is disabled. The project uses a patched copy of that part of librqbit (`vendor/librqbit-tracker-comms`), which falls back to IPv4 only in that case, so the app and the tests work the same with or without IPv6.

## Libraries

Each library is a list of videos (torrent + file), with a title and notes. From the library screen:

- **Export:** creates an `.enxamecast` file with that library, its torrents, the cached `.torrent` files and each video's title, description and images. Inside, it is an ordinary SQLite database.
- **Export libraries…** (sidebar) saves all libraries to a single file.
- **Import library…** (sidebar) opens an `.enxamecast` file. If you have already filled in a video's information, it is kept and only the empty fields are completed. If a library with the same name already exists, the imported one gets "(imported)" added to its name.

Imported files come from other people, so the app handles them carefully: the file is opened read-only and each row is validated (info hash, magnet, text lengths, image format and size, `.torrent` checked against the hash) before entering your database.

Covers and background images are stored as JPEG. The first versions used AVIF, which WebKitGTK on some distributions cannot display; those images are converted by FFmpeg when the app opens or imports a file.

The app's database is in the system's data folder (`enxamecast.sqlite`); the path is shown at the bottom of Settings.

## Limitations and next steps

- Image-based subtitles (PGS and VobSub) do not appear in the player, only text ones (SRT, ASS, WebVTT...).
- The Windows version builds from the same code but has not been tested yet.

## License

Enxamecast is free software, under the [MIT license](LICENSE).

The Windows installers and the `.AppImage` include FFmpeg, a separate program under the GPL version 3. Its license and the source code addresses go with it, in the `ffmpeg` folder.

The `vendor/librqbit` and `vendor/librqbit-tracker-comms` folders are patched copies of parts of [rqbit](https://github.com/ikatson/rqbit) and remain under the Apache-2.0 license (the text is in each folder).

The dependency licenses are in [LICENCAS-DE-TERCEIROS.txt](LICENCAS-DE-TERCEIROS.txt), which ships with the installers. The file is generated by `python3 scripts/licencas.py`: run it again whenever `Cargo.lock` changes (the installer workflow stops if it is out of date).
