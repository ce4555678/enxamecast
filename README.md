# Enxamecast

Programa para Windows e Linux que abre um link magnet, mostra os vídeos do torrent e toca o vídeo escolhido na própria janela enquanto ele chega do enxame. Os pedaços do vídeo ficam só na memória, como o buffer de um player na internet, e nada é gravado no disco. Você também monta bibliotecas de vídeos em SQLite e pode exportar e importar essas bibliotecas para trocar com outras pessoas.

> **Termos de uso.** O Enxamecast é uma ferramenta neutra: não inclui, não hospeda e não indica nenhum conteúdo. Abra só o que você tem o direito de assistir. O texto completo está em [TERMOS.md](TERMOS.md) e aparece na primeira vez que o programa abre. Não é um parecer jurídico.

## Como funciona

```
link magnet ──► librqbit (BitTorrent) ──► buffer na RAM (limite configurável)
                     ▲                          │
                     │ pede só os pedaços       ▼
                     └──────────────── servidor HTTP local (127.0.0.1 + token)
                                                │  com suporte a Range
                                                ▼
                                  player do app (<video>),
                                  direto ou pelo FFmpeg
```

1. **Abrir o magnet.** O app busca só os metadados (a lista de arquivos) e guarda no SQLite, junto com o `.torrent` em cache. Da próxima vez abre na hora.
2. **Tocar.** O torrent entra no librqbit sem nenhum arquivo selecionado. Quem decide o que baixar é a leitura do player (ou do FFmpeg, que lê pelo mesmo servidor): o servidor local pede ao librqbit o trecho necessário, e o librqbit prioriza os pedaços daquele ponto (32 MB à frente).
3. **Buffer só na memória.** O armazenamento do torrent é um mapa de pedaços na RAM (`crates/enxame-core/src/engine/memory.rs`). Quando passa do limite (256 MB por padrão, ajustável de 64 MB a 4 GB nas Configurações), os pedaços que já ficaram para trás saem, começando pelos usados há mais tempo. O trecho em volta da posição de leitura nunca é descartado.
4. **Voltar no vídeo.** Se o player volta para um trecho que já saiu da memória, a leitura falha e o motor reabre o torrent com um buffer novo e baixa aquele trecho de novo. Para quem assiste, é uma pausa de alguns segundos, igual a um player online buscando de novo.
5. **Fechar.** Ao sair do player, o torrent fica aberto por 90 segundos (caso você toque de novo) e depois é fechado, liberando a memória. Ao fechar o app, tudo é liberado.

MP4 com H.264 e AAC toca direto. Nos outros casos o FFmpeg troca só o container (H.264 em MKV, por exemplo) ou recodifica para H.264 em até 1080p (HEVC, VP9, AV1...), o que gasta processador.

O app guarda a posição a cada 5 segundos, e na próxima vez o vídeo continua de onde parou.

Em torrents com vários vídeos, quando um acaba o próximo começa sozinho, na ordem da lista ("Episódio 2" vem antes de "Episódio 10"). O botão **Próximo vídeo** ou a tecla `N` pula na hora.

### O que muda por não gravar no disco

- Voltar para um ponto que já saiu do buffer baixa aquele trecho de novo. Aumente o buffer se você costuma voltar muito.
- O Enxamecast só envia a outras pessoas os pedaços que estão na memória naquele momento. Ele contribui menos com o enxame do que um cliente que guarda o arquivo inteiro.
- O librqbit pede uma pasta de trabalho, mas ela fica vazia (o teste automático confere isso).

## Tecnologias

Tudo em Rust:

| Parte | Biblioteca |
|---|---|
| Janela do app | [Tauri 2](https://tauri.app) |
| Interface | [Leptos 0.8](https://leptos.dev) compilado para WebAssembly com [Trunk](https://trunkrs.dev) |
| BitTorrent e streaming | [librqbit 9.1](https://github.com/ikatson/rqbit) com armazenamento próprio em memória |
| Servidor do vídeo | [axum](https://github.com/tokio-rs/axum) |
| Banco | [rusqlite](https://github.com/rusqlite/rusqlite) (SQLite embutido) |
| Player | `<video>` do webview, com [FFmpeg](https://ffmpeg.org) para remux, transcode e legendas |

## Estrutura

```
crates/enxame-shared/   tipos usados pelo backend e pela interface, nome do app (APP_NAME)
crates/enxame-core/     motor: magnet, banco, bibliotecas, torrent em memória, servidor, FFmpeg
  src/engine/memory.rs    o buffer limitado na RAM
  src/engine/server.rs    servidor HTTP local com Range
  src/library_io.rs       exportar e importar bibliotecas
  tests/streaming.rs      teste de ponta a ponta com um seeder local
  examples/tocar.rs       testa um magnet pelo terminal, sem interface
  examples/semear.rs      compartilha uma pasta como torrent, para testes
src-tauri/              app Tauri (comandos chamados pela interface)
ui/                     interface Leptos (views, componentes, styles.css)
TERMOS.md               termos de uso (o app mostra este mesmo texto)
```

O nome do app está numa constante só, `APP_NAME` em `crates/enxame-shared/src/lib.rs`, além do `productName` em `src-tauri/tauri.conf.json`.

## Como rodar

### 1. Pré-requisitos

- Rust pelo [rustup](https://rustup.rs) e o alvo WebAssembly:
  ```
  rustup target add wasm32-unknown-unknown
  ```
- Trunk e a CLI do Tauri:
  ```
  cargo install trunk --locked
  cargo install tauri-cli --version "^2" --locked
  ```
- FFmpeg instalado, com `ffmpeg` e `ffprobe` ([ffmpeg.org](https://ffmpeg.org)). Sem ele nenhum vídeo toca. O app procura no PATH e nos lugares comuns (no Windows, também em `Arquivos de Programas\ffmpeg\bin`).
- No Linux, o plugin `gstreamer1.0-libav`, que o WebKitGTK usa para decodificar H.264 e AAC.
- Dependências do sistema para o Tauri, conforme o [guia oficial](https://tauri.app/start/prerequisites/):
  - **Windows:** WebView2 (já vem no Windows 10 e 11) e as ferramentas de C++ do Visual Studio.
  - **Linux (Debian/Ubuntu):**
    ```
    sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libsoup-3.0-dev build-essential pkg-config libssl-dev
    ```

### 2. Desenvolvimento

Na pasta do projeto:

```
cargo tauri dev
```

Isso sobe a interface com o Trunk (porta 1420) e abre a janela do app, recarregando quando você muda o código.

### 3. Instalador

```
cargo tauri build
```

O instalador sai em `target/release/bundle/`: `.exe` (NSIS) e `.msi` no Windows, `.deb`, `.rpm` e `.AppImage` no Linux. Cada sistema gera só os seus instaladores, então o de Windows precisa ser gerado num Windows.

#### Instalar no Linux (Ubuntu, Pop!_OS, Mint, Debian)

O `.deb` é compilado num Ubuntu 22.04, então serve para o Ubuntu 22.04 ou mais novo e derivados (Pop!_OS 22.04 e 24.04, Linux Mint 21 e 22, Debian 12 e 13). Precisa da glibc 2.34 ou mais nova.

```
sudo apt install ./Enxamecast_0.1.0_amd64.deb
```

O apt instala junto o WebKitGTK, o FFmpeg e o plugin `gstreamer1.0-libav`. Depois o Enxamecast aparece no menu de aplicativos. Para remover: `sudo apt remove enxamecast`.

O `.AppImage` roda sem instalar (`chmod +x Enxamecast_0.1.0_amd64.AppImage` e abrir), mas o FFmpeg precisa estar instalado à parte.

#### Instalador de Windows

Há dois jeitos:

- **Num computador com Windows 10 ou 11:** instale os pré-requisitos acima (Rust, alvo WebAssembly, Trunk, CLI do Tauri, FFmpeg e as ferramentas de C++ do Visual Studio) e rode `cargo tauri build` na pasta do projeto. Os instaladores saem em `target\release\bundle\nsis\` e `target\release\bundle\msi\`.
- **Pelo GitHub, sem ter Windows:** suba o projeto para um repositório no GitHub, abra a aba **Actions**, escolha **Instaladores** e clique em **Run workflow**. O workflow (`.github/workflows/instaladores.yml`) compila no Windows e no Linux dos servidores do GitHub e deixa os instaladores para baixar no fim da execução, em **Artifacts**.

Os instaladores não são assinados digitalmente, então o Windows mostra o aviso do SmartScreen na primeira vez ("O Windows protegeu o computador" → **Mais informações** → **Executar assim mesmo**). Assinar exige comprar um certificado de assinatura de código.

#### Lançar uma versão

1. Atualize a versão em `Cargo.toml` (`[workspace.package]`) e em `src-tauri/tauri.conf.json`; as duas precisam ser iguais.
2. Faça o commit, crie a tag e envie:
   ```
   git tag -a v0.1.0 -m "Enxamecast 0.1.0"
   git push origin main v0.1.0
   ```
3. O workflow confere a versão, compila no Windows e no Linux e cria um rascunho em **Releases** com os instaladores. Teste os arquivos e clique em **Publish release**.

## Testes

```
cargo test -p enxame-shared -p enxame-core
```

São 48 testes, incluindo um de ponta a ponta (`tests/streaming.rs`) que não precisa de internet: ele sobe um seeder local, toca um "vídeo" de 12 MB com um buffer de só 3 MB e confere que:

- o conteúdo recebido pelo servidor local é idêntico ao original;
- a memória ficou perto do limite;
- voltar para o começo (já descartado) reabre o torrent e entrega os bytes certos;
- pulos para o fim do arquivo funcionam (o FFmpeg faz isso para ler o índice de MP4 e MKV);
- um endereço com token errado não entrega nada;
- nada do vídeo foi gravado no disco.

### Testar com um filme livre de verdade

Os filmes abertos da Blender Foundation (licença Creative Commons) têm torrents oficiais publicados no [webtorrent.io](https://webtorrent.io/free-torrents):

```
# Sintel
cargo run -p enxame-core --example tocar -- "magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10&dn=Sintel&tr=http%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=wss%3A%2F%2Ftracker.webtorrent.dev"

# Big Buck Bunny
cargo run -p enxame-core --example tocar -- "magnet:?xt=urn:btih:dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c&dn=Big+Buck+Bunny&tr=http%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce&tr=wss%3A%2F%2Ftracker.webtorrent.dev"
```

O exemplo mostra os arquivos, pede os primeiros 8 MB do vídeo ao servidor local do jeito que o player pede (HTTP com `Range`) e mostra o tempo até o primeiro byte, a velocidade e se o começo do arquivo é mesmo um vídeo. Depois do magnet dá para escolher o arquivo pelo número da lista e quantos MB ler: no Sintel, `-- "magnet:..." 5 40` lê 40 MB do `Sintel.mp4`. Esses enxames dependem de quem estiver compartilhando no momento.

Resultado em 21/12/2026, num container Linux na nuvem (Upstash Box), lendo pelo servidor local: o Sintel achou os metadados em menos de 1 s, entregou o primeiro byte do vídeo em 0,7 a 2,9 s, leu 40 MB a 10,3 MB/s com 6 peers e não gravou nada do vídeo no disco.

Os magnets acima levam também um tracker `http://`. Redes que bloqueiam UDP (algumas redes de empresa e containers na nuvem) derrubam a DHT e os trackers `udp://`, e um magnet só com eles fica sem peers. O `wss://` é dos players de navegador e o librqbit ignora.

### Testar sem depender de outras pessoas

Compartilhe uma pasta sua como torrent e aponte o app para esse "seeder" local:

```
cargo run -p enxame-core --example semear -- /caminho/da/pasta 51413
# copie o magnet que aparece e, em outro terminal:
ENXAMECAST_EXTRA_PEERS=127.0.0.1:51413 cargo tauri dev
```

`ENXAMECAST_EXTRA_PEERS` existe só para testes.

### Computador ou container sem IPv6

O librqbit 9.1 não abria o cliente de trackers onde o IPv6 está desligado. O projeto usa uma cópia ajustada desse pedaço do librqbit (`vendor/librqbit-tracker-comms`), que nesse caso usa só IPv4, então o app e os testes funcionam igual com ou sem IPv6.

## Bibliotecas

Cada biblioteca é uma lista de vídeos (torrent + arquivo), com título e notas. Pela tela da biblioteca:

- **Exportar:** gera um arquivo `.enxamecast` com aquela biblioteca, os torrents dela, os `.torrent` em cache e o título, a descrição e as imagens de cada vídeo. Por dentro é um banco SQLite comum.
- **Exportar bibliotecas…** (barra lateral) grava todas as bibliotecas num arquivo só.
- **Importar biblioteca…** (barra lateral) abre um arquivo `.enxamecast`. Se você já preencheu as informações de um vídeo, elas são mantidas e só os campos vazios são completados. Se já existir uma biblioteca com o mesmo nome, a importada ganha "(importada)" no nome.

Arquivos importados vêm de outras pessoas, então o app os trata com cuidado: ele é aberto só para leitura e cada linha é validada (info hash, magnet, tamanho dos textos, formato e tamanho das imagens, `.torrent` conferido contra o hash) antes de entrar no seu banco.

As capas e imagens de fundo ficam em JPEG. As primeiras versões usavam AVIF, que o WebKitGTK de algumas distribuições não mostra; essas imagens são convertidas pelo FFmpeg quando o app abre ou importa um arquivo.

O banco do app fica na pasta de dados do sistema (`enxamecast.sqlite`); o caminho aparece no fim das Configurações.

## Limitações e próximos passos

- O FFmpeg não vem dentro dos instaladores do Windows nem do `.AppImage`: precisa ser instalado à parte.
- Legendas de imagem (PGS e VobSub) não aparecem no player, só as de texto (SRT, ASS, WebVTT...).
- O Windows compila pelo mesmo código, mas ainda não foi testado.

## Licença

O Enxamecast é software livre, sob a [licença MIT](LICENSE).

As pastas `vendor/librqbit` e `vendor/librqbit-tracker-comms` são cópias ajustadas de partes do [rqbit](https://github.com/ikatson/rqbit) e continuam sob a licença Apache-2.0 (o texto está em cada pasta).
