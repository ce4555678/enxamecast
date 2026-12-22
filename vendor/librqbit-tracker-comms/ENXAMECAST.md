# Cópia ajustada do librqbit-tracker-comms 9.1.0

Cópia do crate [librqbit-tracker-comms](https://crates.io/crates/librqbit-tracker-comms) 9.1.0 (rqbit, licença Apache-2.0, https://github.com/ikatson/rqbit), usada pelo `[patch.crates-io]` do `Cargo.toml` da raiz.

Única mudança: em `src/tracker_comms_udp.rs`, o cliente UDP de trackers tenta abrir o socket em `[::]:0` e, se o sistema não tiver IPv6, abre em `0.0.0.0:0`. Sem isso o Enxamecast não abria em computadores com o IPv6 desligado. Dá para apagar esta pasta quando o librqbit trouxer essa correção.
