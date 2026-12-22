//! Traduções da interface. Inglês é o padrão; a escolha fica salva no `localStorage`.
//!
//! Cada idioma é uma instância de [`Tr`]: se faltar um texto, o código nem compila.

use enxame_shared::{TERMS_EN_MD, TERMS_ES_MD, TERMS_MD};

const STORAGE_KEY: &str = "enxamecast.lang";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Pt,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Pt, Lang::Es];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Pt => "pt-BR",
            Lang::Es => "es",
        }
    }

    /// Nome do idioma escrito nele mesmo.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Pt => "Português",
            Lang::Es => "Español",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }

    pub fn tr(self) -> &'static Tr {
        match self {
            Lang::En => &EN,
            Lang::Pt => &PT,
            Lang::Es => &ES,
        }
    }

    pub fn terms_md(self) -> &'static str {
        match self {
            Lang::En => TERMS_EN_MD,
            Lang::Pt => TERMS_MD,
            Lang::Es => TERMS_ES_MD,
        }
    }

    /// Idioma salvo, ou inglês.
    pub fn load() -> Lang {
        storage()
            .and_then(|s| s.get_item(STORAGE_KEY).ok().flatten())
            .and_then(|c| Lang::from_code(&c))
            .unwrap_or_default()
    }

    pub fn save(self) {
        if let Some(s) = storage() {
            let _ = s.set_item(STORAGE_KEY, self.code());
        }
        self.apply_to_document();
    }

    /// Atualiza o atributo `lang` do `<html>` (leitores de tela, hifenização).
    pub fn apply_to_document(self) {
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = el.set_attribute("lang", self.code());
        }
    }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Todos os textos da interface num idioma.
pub struct Tr {
    // Geral
    pub unexpected_error: &'static str,
    pub copy_failed: &'static str,
    pub loading: &'static str,
    pub save: &'static str,
    pub cancel: &'static str,
    pub create: &'static str,
    pub play_in_vlc: &'static str,
    pub videos: fn(usize) -> String,
    pub size_sep_total: fn(&str, &str) -> String,

    // Barra lateral
    pub nav_home: &'static str,
    pub nav_settings: &'static str,
    pub libraries: &'static str,
    pub new_library: &'static str,
    pub library_name: &'static str,
    pub no_libraries: &'static str,
    pub import_library: &'static str,
    pub imported: fn(&str, &str, usize) -> String,

    // Início
    pub home_title: &'static str,
    pub home_lead: &'static str,
    pub open: &'static str,
    pub searching: &'static str,
    pub searching_hint: &'static str,
    pub no_videos_toast: &'static str,
    pub recent: &'static str,
    pub recent_empty: &'static str,
    pub forget_recent: &'static str,

    // Torrent
    pub no_videos: &'static str,
    pub other_files: fn(usize) -> String,
    pub subtitles: fn(usize) -> String,

    // Adicionar à biblioteca
    pub add_to_library: &'static str,
    pub added_to: fn(&str) -> String,
    pub already_in: fn(&str) -> String,

    // Biblioteca
    pub name: &'static str,
    pub description: &'static str,
    pub description_optional: &'static str,
    pub rename: &'static str,
    pub export_library: &'static str,
    pub delete: &'static str,
    pub confirm_delete: &'static str,
    pub library_empty: &'static str,
    pub library_saved_to: fn(&str) -> String,
    pub edit: &'static str,
    pub remove_from_library: &'static str,
    pub title: &'static str,
    pub notes: &'static str,
    pub export_dialog_title: &'static str,
    pub import_dialog_title: &'static str,
    pub library_filter: &'static str,

    // Tocando agora
    pub opening_in_vlc: &'static str,
    pub state_in_vlc: fn(&str) -> String,
    pub state_in_vlc_at: fn(&str, &str, &str) -> String,
    pub state_playing: &'static str,
    pub state_paused: &'static str,
    pub state_stopped: &'static str,
    pub state_loading: &'static str,
    pub download: &'static str,
    pub peers: &'static str,
    pub seeds: &'static str,
    pub health_unknown: &'static str,
    pub health_idle: &'static str,
    pub health_none: &'static str,
    pub health_weak: &'static str,
    pub health_fair: &'static str,
    pub health_good: &'static str,
    pub health_title: &'static str,
    pub buffer: &'static str,
    pub of: fn(&str, &str) -> String,
    pub ready_ahead: &'static str,
    pub upload: &'static str,
    pub upload_off: &'static str,
    pub copy_link: &'static str,
    pub link_copied: &'static str,
    pub close_vlc: &'static str,

    // Configurações
    pub settings_saved: &'static str,
    pub language: &'static str,
    pub buffer_label: fn(u64) -> String,
    pub buffer_hint: &'static str,
    pub vlc_path: &'static str,
    pub vlc_path_placeholder: &'static str,
    pub vlc_found: fn(&str) -> String,
    pub vlc_not_found: &'static str,
    pub share_label: &'static str,
    pub share_hint: &'static str,
    pub upload_limit: &'static str,
    pub upload_limit_choice: fn(u32) -> String,
    pub upload_unlimited: &'static str,
    pub sharing_on_toast: &'static str,
    pub sharing_off_toast: &'static str,
    pub terms_of_use: &'static str,
    pub about: fn(&str, &str, &str) -> String,

    // Metadados e player embutido
    pub edit_info: &'static str,
    pub meta_title: &'static str,
    pub meta_overview: &'static str,
    pub poster: &'static str,
    pub backdrop: &'static str,
    pub choose_image: &'static str,
    pub remove_image: &'static str,
    pub images_filter: &'static str,
    pub converting_image: &'static str,
    pub image_hint: &'static str,
    pub info_saved: &'static str,
    pub play_here: &'static str,
    pub back: &'static str,
    pub preparing_video: &'static str,
    pub mode_direct: &'static str,
    pub mode_remux: &'static str,
    pub mode_transcode: &'static str,
    pub audio_track: &'static str,
    pub subtitle_track: &'static str,
    pub subtitles_off: &'static str,
    pub fullscreen: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    pub rewind_10: &'static str,
    pub forward_10: &'static str,
    pub volume: &'static str,
    pub speed: &'static str,
    pub audio_and_subs: &'static str,
    pub watching: &'static str,
    pub sharing_status: fn(&str, &str) -> String,
    pub sharing_on_title: &'static str,
    pub sharing_off_title: &'static str,
    pub sharing_off: &'static str,

    // Termos
    pub terms_title: &'static str,
    pub terms_lead: &'static str,
    pub quit: &'static str,
    pub accept: &'static str,
}

pub static EN: Tr = Tr {
    copy_failed: "Could not copy.",
    unexpected_error: "Unexpected error in the app.",
    loading: "Loading…",
    save: "Save",
    cancel: "Cancel",
    create: "Create",
    play_in_vlc: "Play in VLC",
    videos: |n| if n == 1 { "1 video".into() } else { format!("{n} videos") },
    size_sep_total: |a, b| format!("{a} · {b} total"),

    nav_home: "Home",
    nav_settings: "Settings",
    libraries: "Libraries",
    new_library: "New library",
    library_name: "Library name",
    no_libraries: "No libraries yet.",
    import_library: "Import library…",
    imported: |name, videos, skipped| {
        let skipped = if skipped > 0 { format!(" ({skipped} skipped)") } else { String::new() };
        format!("Imported \"{name}\": {videos}{skipped}")
    },

    home_title: "What are we watching?",
    home_lead: "Paste a magnet link. The video plays in VLC while it arrives from the swarm, and only a slice stays in memory.",
    open: "Open",
    searching: "Searching…",
    searching_hint: "Looking for peers with this torrent. The first time can take up to 2 minutes.",
    no_videos_toast: "This torrent has no videos, but its file list is open.",
    recent: "Recently opened",
    recent_empty: "Torrents you open show up here.",
    forget_recent: "Remove from recent",

    no_videos: "No videos in this torrent.",
    other_files: |n| format!("Other files ({n})"),
    subtitles: |n| if n == 1 { "1 subtitle".into() } else { format!("{n} subtitles") },

    add_to_library: "+ Library",
    added_to: |l| format!("Added to \"{l}\"."),
    already_in: |l| format!("This video is already in \"{l}\"."),

    name: "Name",
    description: "Description",
    description_optional: "Description (optional)",
    rename: "Rename",
    export_library: "Export",
    delete: "Delete",
    confirm_delete: "Confirm delete",
    library_empty: "Empty library. Open a magnet link and use “+ Library” on a video.",
    library_saved_to: |p| format!("Library saved to {p}"),
    edit: "Edit",
    remove_from_library: "Remove from library",
    title: "Title",
    notes: "Notes",
    export_dialog_title: "Export library",
    import_dialog_title: "Import library",
    library_filter: "Enxamecast library",

    opening_in_vlc: "Opening in VLC…",
    state_in_vlc: |s| format!("{s} in VLC"),
    state_in_vlc_at: |s, pos, len| format!("{s} in VLC · {pos} of {len}"),
    state_playing: "Playing",
    state_paused: "Paused",
    state_stopped: "Stopped",
    state_loading: "Loading",
    download: "Download",
    peers: "Peers",
    seeds: "Seeds",
    health_unknown: "Searching",
    health_idle: "Idle",
    health_none: "No seeds",
    health_weak: "Weak",
    health_fair: "Fair",
    health_good: "Good",
    health_title: "Seed health, based on the seeds connected now (people with the complete torrent). More seeds, less chance of the video stalling.",
    buffer: "Buffer",
    of: |a, b| format!("{a} of {b}"),
    ready_ahead: "Ready ahead",
    upload: "Upload",
    upload_off: "off",
    copy_link: "Copy link",
    link_copied: "Link copied. It works while Enxamecast is open.",
    close_vlc: "Close VLC",

    settings_saved: "Settings saved.",
    language: "Language",
    buffer_label: |mb| format!("In-memory buffer: {mb} MB"),
    buffer_hint: "How much of the video is kept in RAM. More buffer lets you seek back without downloading again. Nothing is written to disk.",
    vlc_path: "VLC path",
    vlc_path_placeholder: "Leave empty to find it automatically",
    vlc_found: |p| format!("VLC found: {p}"),
    vlc_not_found: "VLC not found. Install it from videolan.org or enter its path.",
    share_label: "Share with the swarm while I watch",
    share_hint: "While a video plays, the pieces already in memory are also sent to other people watching the same torrent. It stops when the video closes. Turned off, the app only downloads.",
    upload_limit: "Upload limit",
    upload_limit_choice: |kbps| format!("Up to {} Mbps", kbps / 1000),
    upload_unlimited: "No limit",
    sharing_on_toast: "Sharing with the swarm while you watch.",
    sharing_off_toast: "Sharing paused: only downloading.",
    terms_of_use: "Terms of use",
    about: |name, version, db| format!("{name} {version} · database at {db}"),
    edit_info: "Edit info",
    meta_title: "Title",
    meta_overview: "Description",
    poster: "Poster",
    backdrop: "Background image",
    choose_image: "Choose image…",
    remove_image: "Remove",
    images_filter: "Images",
    converting_image: "Converting to AVIF…",
    image_hint: "Poster up to 400×600 and background up to 1280×720, saved as AVIF (quality 70).",
    info_saved: "Info saved.",
    play_here: "Play here",
    back: "Back",
    preparing_video: "Reading the video codecs from the swarm…",
    mode_direct: "Direct",
    mode_remux: "Remux (FFmpeg)",
    mode_transcode: "Transcode (FFmpeg)",
    audio_track: "Audio",
    subtitle_track: "Subtitles",
    subtitles_off: "Off",
    fullscreen: "Fullscreen",
    play: "Play",
    pause: "Pause",
    rewind_10: "Back 10 seconds",
    forward_10: "Forward 10 seconds",
    volume: "Volume",
    speed: "Playback speed",
    audio_and_subs: "Audio & subtitles",
    watching: "You're watching",
    sharing_status: |speed, total| format!("↑ {speed} · {total} shared"),
    sharing_on_title: "You are helping the swarm with the pieces in memory. Click to stop sharing.",
    sharing_off_title: "Sharing is off: only downloading. Click to share with the swarm while you watch.",
    sharing_off: "↑ Sharing off",

    terms_title: "Before you start",
    terms_lead: "Read the Enxamecast terms of use.",
    quit: "Quit",
    accept: "I have read and accept",
};

pub static PT: Tr = Tr {
    copy_failed: "Não consegui copiar.",
    unexpected_error: "Erro inesperado no app.",
    loading: "Carregando…",
    save: "Salvar",
    cancel: "Cancelar",
    create: "Criar",
    play_in_vlc: "Tocar no VLC",
    videos: |n| if n == 1 { "1 vídeo".into() } else { format!("{n} vídeos") },
    size_sep_total: |a, b| format!("{a} · {b} no total"),

    nav_home: "Início",
    nav_settings: "Configurações",
    libraries: "Bibliotecas",
    new_library: "Nova biblioteca",
    library_name: "Nome da biblioteca",
    no_libraries: "Nenhuma biblioteca ainda.",
    import_library: "Importar biblioteca…",
    imported: |name, videos, skipped| {
        let skipped = if skipped > 0 { format!(" ({skipped} ignorados)") } else { String::new() };
        format!("Importei \"{name}\": {videos}{skipped}")
    },

    home_title: "O que vamos assistir?",
    home_lead: "Cole um link magnet. O vídeo toca no VLC enquanto chega do enxame, e só um pedaço fica na memória.",
    open: "Abrir",
    searching: "Buscando…",
    searching_hint: "Procurando quem tem esse torrent. Pode levar até 2 minutos na primeira vez.",
    no_videos_toast: "Esse torrent não tem vídeos, mas a lista de arquivos está aberta.",
    recent: "Abertos recentemente",
    recent_empty: "Os torrents que você abrir aparecem aqui.",
    forget_recent: "Tirar dos recentes",

    no_videos: "Nenhum vídeo neste torrent.",
    other_files: |n| format!("Outros arquivos ({n})"),
    subtitles: |n| if n == 1 { "1 legenda".into() } else { format!("{n} legendas") },

    add_to_library: "+ Biblioteca",
    added_to: |l| format!("Adicionado a \"{l}\"."),
    already_in: |l| format!("Esse vídeo já está em \"{l}\"."),

    name: "Nome",
    description: "Descrição",
    description_optional: "Descrição (opcional)",
    rename: "Renomear",
    export_library: "Exportar",
    delete: "Excluir",
    confirm_delete: "Confirmar exclusão",
    library_empty: "Biblioteca vazia. Abra um link magnet e use “+ Biblioteca” num vídeo.",
    library_saved_to: |p| format!("Biblioteca salva em {p}"),
    edit: "Editar",
    remove_from_library: "Tirar da biblioteca",
    title: "Título",
    notes: "Notas",
    export_dialog_title: "Exportar biblioteca",
    import_dialog_title: "Importar biblioteca",
    library_filter: "Biblioteca do Enxamecast",

    opening_in_vlc: "Abrindo no VLC…",
    state_in_vlc: |s| format!("{s} no VLC"),
    state_in_vlc_at: |s, pos, len| format!("{s} no VLC · {pos} de {len}"),
    state_playing: "Tocando",
    state_paused: "Pausado",
    state_stopped: "Parado",
    state_loading: "Carregando",
    download: "Download",
    peers: "Peers",
    seeds: "Seeds",
    health_unknown: "Procurando",
    health_idle: "Em espera",
    health_none: "Sem seeds",
    health_weak: "Fraca",
    health_fair: "Razoável",
    health_good: "Boa",
    health_title: "Saúde do seed, pelos seeds conectados agora (quem tem o torrent completo). Quanto mais seeds, menor a chance de o vídeo travar.",
    buffer: "Buffer",
    of: |a, b| format!("{a} de {b}"),
    ready_ahead: "Pronto à frente",
    upload: "Upload",
    upload_off: "desligado",
    copy_link: "Copiar link",
    link_copied: "Link copiado. Ele funciona enquanto o Enxamecast estiver aberto.",
    close_vlc: "Fechar VLC",

    settings_saved: "Configurações salvas.",
    language: "Idioma",
    buffer_label: |mb| format!("Buffer na memória: {mb} MB"),
    buffer_hint: "Quanto do vídeo fica guardado na RAM. Mais buffer deixa voltar no vídeo sem baixar de novo. Nada é gravado no disco.",
    vlc_path: "Caminho do VLC",
    vlc_path_placeholder: "Deixe vazio para procurar sozinho",
    vlc_found: |p| format!("VLC encontrado: {p}"),
    vlc_not_found: "VLC não encontrado. Instale pelo site videolan.org ou informe o caminho.",
    share_label: "Compartilhar com a rede enquanto assisto",
    share_hint: "Enquanto o vídeo toca, os trechos que já estão na memória também vão para outras pessoas assistindo o mesmo torrent. Para quando o vídeo fecha. Desligado, o app só baixa.",
    upload_limit: "Limite de upload",
    upload_limit_choice: |kbps| format!("Até {} Mbps", kbps / 1000),
    upload_unlimited: "Sem limite",
    sharing_on_toast: "Compartilhando com a rede enquanto você assiste.",
    sharing_off_toast: "Compartilhamento pausado: só baixando.",
    terms_of_use: "Termos de uso",
    about: |name, version, db| format!("{name} {version} · banco em {db}"),
    edit_info: "Editar informações",
    meta_title: "Título",
    meta_overview: "Descrição",
    poster: "Pôster",
    backdrop: "Imagem de fundo",
    choose_image: "Escolher imagem…",
    remove_image: "Remover",
    images_filter: "Imagens",
    converting_image: "Convertendo para AVIF…",
    image_hint: "Pôster até 400×600 e fundo até 1280×720, salvos em AVIF (qualidade 70).",
    info_saved: "Informações salvas.",
    play_here: "Tocar aqui",
    back: "Voltar",
    preparing_video: "Lendo os codecs do vídeo no enxame…",
    mode_direct: "Direto",
    mode_remux: "Remux (FFmpeg)",
    mode_transcode: "Transcode (FFmpeg)",
    audio_track: "Áudio",
    subtitle_track: "Legenda",
    subtitles_off: "Desligada",
    fullscreen: "Tela cheia",
    play: "Tocar",
    pause: "Pausar",
    rewind_10: "Voltar 10 segundos",
    forward_10: "Avançar 10 segundos",
    volume: "Volume",
    speed: "Velocidade",
    audio_and_subs: "Áudio e legendas",
    watching: "Você está assistindo",
    sharing_status: |speed, total| format!("↑ {speed} · {total} compartilhados"),
    sharing_on_title: "Você está ajudando a rede com os trechos que estão na memória. Clique para parar de compartilhar.",
    sharing_off_title: "Compartilhamento desligado: só baixando. Clique para compartilhar com a rede enquanto assiste.",
    sharing_off: "↑ Compartilhamento desligado",

    terms_title: "Antes de começar",
    terms_lead: "Leia os termos de uso do Enxamecast.",
    quit: "Sair",
    accept: "Li e aceito",
};

pub static ES: Tr = Tr {
    copy_failed: "No se pudo copiar.",
    unexpected_error: "Error inesperado en la app.",
    loading: "Cargando…",
    save: "Guardar",
    cancel: "Cancelar",
    create: "Crear",
    play_in_vlc: "Reproducir en VLC",
    videos: |n| if n == 1 { "1 video".into() } else { format!("{n} videos") },
    size_sep_total: |a, b| format!("{a} · {b} en total"),

    nav_home: "Inicio",
    nav_settings: "Configuración",
    libraries: "Bibliotecas",
    new_library: "Nueva biblioteca",
    library_name: "Nombre de la biblioteca",
    no_libraries: "Todavía no hay bibliotecas.",
    import_library: "Importar biblioteca…",
    imported: |name, videos, skipped| {
        let skipped = if skipped > 0 { format!(" ({skipped} omitidos)") } else { String::new() };
        format!("Importé \"{name}\": {videos}{skipped}")
    },

    home_title: "¿Qué vamos a ver?",
    home_lead: "Pega un enlace magnet. El video se reproduce en VLC mientras llega del enjambre, y solo un fragmento queda en memoria.",
    open: "Abrir",
    searching: "Buscando…",
    searching_hint: "Buscando quién tiene este torrent. La primera vez puede tardar hasta 2 minutos.",
    no_videos_toast: "Este torrent no tiene videos, pero la lista de archivos está abierta.",
    recent: "Abiertos recientemente",
    recent_empty: "Los torrents que abras aparecen aquí.",
    forget_recent: "Quitar de recientes",

    no_videos: "No hay videos en este torrent.",
    other_files: |n| format!("Otros archivos ({n})"),
    subtitles: |n| if n == 1 { "1 subtítulo".into() } else { format!("{n} subtítulos") },

    add_to_library: "+ Biblioteca",
    added_to: |l| format!("Agregado a \"{l}\"."),
    already_in: |l| format!("Este video ya está en \"{l}\"."),

    name: "Nombre",
    description: "Descripción",
    description_optional: "Descripción (opcional)",
    rename: "Renombrar",
    export_library: "Exportar",
    delete: "Eliminar",
    confirm_delete: "Confirmar eliminación",
    library_empty: "Biblioteca vacía. Abre un enlace magnet y usa “+ Biblioteca” en un video.",
    library_saved_to: |p| format!("Biblioteca guardada en {p}"),
    edit: "Editar",
    remove_from_library: "Quitar de la biblioteca",
    title: "Título",
    notes: "Notas",
    export_dialog_title: "Exportar biblioteca",
    import_dialog_title: "Importar biblioteca",
    library_filter: "Biblioteca de Enxamecast",

    opening_in_vlc: "Abriendo en VLC…",
    state_in_vlc: |s| format!("{s} en VLC"),
    state_in_vlc_at: |s, pos, len| format!("{s} en VLC · {pos} de {len}"),
    state_playing: "Reproduciendo",
    state_paused: "En pausa",
    state_stopped: "Detenido",
    state_loading: "Cargando",
    download: "Descarga",
    peers: "Pares",
    seeds: "Seeds",
    health_unknown: "Buscando",
    health_idle: "En espera",
    health_none: "Sin seeds",
    health_weak: "Débil",
    health_fair: "Regular",
    health_good: "Buena",
    health_title: "Salud del seed, según los seeds conectados ahora (quienes tienen el torrent completo). Cuantos más seeds, menos probable es que el video se detenga.",
    buffer: "Búfer",
    of: |a, b| format!("{a} de {b}"),
    ready_ahead: "Listo por delante",
    upload: "Subida",
    upload_off: "apagada",
    copy_link: "Copiar enlace",
    link_copied: "Enlace copiado. Funciona mientras Enxamecast esté abierto.",
    close_vlc: "Cerrar VLC",

    settings_saved: "Configuración guardada.",
    language: "Idioma",
    buffer_label: |mb| format!("Búfer en memoria: {mb} MB"),
    buffer_hint: "Cuánto del video se guarda en la RAM. Más búfer permite retroceder sin volver a descargar. Nada se escribe en el disco.",
    vlc_path: "Ruta de VLC",
    vlc_path_placeholder: "Déjalo vacío para buscarlo automáticamente",
    vlc_found: |p| format!("VLC encontrado: {p}"),
    vlc_not_found: "VLC no encontrado. Instálalo desde videolan.org o indica la ruta.",
    share_label: "Compartir con la red mientras miro",
    share_hint: "Mientras el video se reproduce, los fragmentos que ya están en memoria también se envían a otras personas que miran el mismo torrent. Se detiene al cerrar el video. Apagado, la app solo descarga.",
    upload_limit: "Límite de subida",
    upload_limit_choice: |kbps| format!("Hasta {} Mbps", kbps / 1000),
    upload_unlimited: "Sin límite",
    sharing_on_toast: "Compartiendo con la red mientras miras.",
    sharing_off_toast: "Compartir en pausa: solo descargando.",
    terms_of_use: "Términos de uso",
    about: |name, version, db| format!("{name} {version} · base de datos en {db}"),
    edit_info: "Editar información",
    meta_title: "Título",
    meta_overview: "Descripción",
    poster: "Póster",
    backdrop: "Imagen de fondo",
    choose_image: "Elegir imagen…",
    remove_image: "Quitar",
    images_filter: "Imágenes",
    converting_image: "Convirtiendo a AVIF…",
    image_hint: "Póster hasta 400×600 y fondo hasta 1280×720, guardados en AVIF (calidad 70).",
    info_saved: "Información guardada.",
    play_here: "Reproducir aquí",
    back: "Volver",
    preparing_video: "Leyendo los códecs del video en el enjambre…",
    mode_direct: "Directo",
    mode_remux: "Remux (FFmpeg)",
    mode_transcode: "Transcode (FFmpeg)",
    audio_track: "Audio",
    subtitle_track: "Subtítulos",
    subtitles_off: "Desactivados",
    fullscreen: "Pantalla completa",
    play: "Reproducir",
    pause: "Pausar",
    rewind_10: "Retroceder 10 segundos",
    forward_10: "Avanzar 10 segundos",
    volume: "Volumen",
    speed: "Velocidad",
    audio_and_subs: "Audio y subtítulos",
    watching: "Estás viendo",
    sharing_status: |speed, total| format!("↑ {speed} · {total} compartidos"),
    sharing_on_title: "Estás ayudando a la red con los fragmentos en memoria. Haz clic para dejar de compartir.",
    sharing_off_title: "Compartir está apagado: solo descargando. Haz clic para compartir con la red mientras miras.",
    sharing_off: "↑ Compartir apagado",

    terms_title: "Antes de empezar",
    terms_lead: "Lee los términos de uso de Enxamecast.",
    quit: "Salir",
    accept: "Leí y acepto",
};
