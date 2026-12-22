# Cópia ajustada do librqbit 9.1.0

Cópia do crate [librqbit](https://crates.io/crates/librqbit) 9.1.0 (rqbit, licença Apache-2.0, https://github.com/ikatson/rqbit), usada pelo `[patch.crates-io]` do `Cargo.toml` da raiz.

Única mudança: uma chave para pausar o envio de dados (upload) com a sessão rodando, usada pela opção "Compartilhar com a rede enquanto assisto". Todos os trechos alterados estão marcados com `ENXAMECAST:`.

- `Session::set_upload_paused` / `Session::is_upload_paused` (`src/session.rs`): a chave fica num `AtomicBool` da sessão, compartilhado com todos os torrents (`ManagedTorrentOptions::upload_paused` em `src/torrent_state/mod.rs`).
- Pausado, o cliente não manda o bitfield nem mensagens `HAVE`, então os outros peers não sabem que ele tem peças.
- Pedidos de peças que chegarem mesmo assim são ignorados, sem derrubar a conexão, porque esse peer pode estar mandando dados para nós. O que já estava na fila de envio é descartado (`src/torrent_state/live/mod.rs`).
- A opção `disable-upload` original continua igual. A diferença é que a pausa dinâmica não descarta peers novos quando o torrent não tem arquivos selecionados: o Enxamecast nunca seleciona arquivos, e sem isso os peers encontrados antes de o player abrir o stream seriam perdidos.

O limite de velocidade de upload não precisou de mudança: ele usa `Session::ratelimits.set_upload_bps`, que já existe no 9.1.

Para atualizar o librqbit, refaça essas mudanças na versão nova ou apague esta pasta se a versão nova tiver uma forma própria de pausar o upload.
