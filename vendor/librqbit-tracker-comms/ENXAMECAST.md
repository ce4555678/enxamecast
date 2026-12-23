# Patched copy of librqbit-tracker-comms 9.1.0

Copy of the [librqbit-tracker-comms](https://crates.io/crates/librqbit-tracker-comms) 9.1.0 crate (rqbit, Apache-2.0 license, https://github.com/ikatson/rqbit), used by the `[patch.crates-io]` section of the root `Cargo.toml`.

Only change: in `src/tracker_comms_udp.rs`, the UDP tracker client tries to open the socket on `[::]:0` and, if the system has no IPv6, opens it on `0.0.0.0:0`. Without this, Enxamecast would not open on computers with IPv6 disabled. This folder can be deleted once librqbit ships this fix.
