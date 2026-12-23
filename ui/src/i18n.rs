//! Interface translations. English is the default; the choice is saved in `localStorage`.
//!
//! Each language is an instance of [`Tr`]: if a text is missing, the code does not even compile.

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

    /// The language's name written in itself.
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

    /// Saved language, or English.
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

    /// Updates the `lang` attribute of `<html>` (screen readers, hyphenation).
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

/// All the interface texts in one language.
pub struct Tr {
    // General
    pub unexpected_error: &'static str,
    pub loading: &'static str,
    pub save: &'static str,
    pub cancel: &'static str,
    pub create: &'static str,
    pub videos: fn(usize) -> String,

    // Sidebar
    pub nav_home: &'static str,
    pub nav_settings: &'static str,
    pub libraries: &'static str,
    pub new_library: &'static str,
    pub library_name: &'static str,
    pub no_libraries: &'static str,
    pub import_library: &'static str,
    pub export_all: &'static str,
    pub export_all_dialog_title: &'static str,
    pub libraries_saved_to: fn(&str) -> String,
    pub imported: fn(&str, &str, usize) -> String,

    // Home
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

    // Add to library
    pub add_to_library: &'static str,
    pub added_to: fn(&str) -> String,
    pub already_in: fn(&str) -> String,

    // Library
    pub name: &'static str,
    pub description: &'static str,
    pub description_optional: &'static str,
    pub export_library: &'static str,
    pub delete: &'static str,
    pub confirm_delete: &'static str,
    pub library_empty: &'static str,
    pub library_saved_to: fn(&str) -> String,
    pub remove_from_library: &'static str,
    pub title: &'static str,
    pub notes: &'static str,
    pub export_dialog_title: &'static str,
    pub import_dialog_title: &'static str,
    pub library_filter: &'static str,
    pub library_cover: &'static str,
    pub set_cover: &'static str,
    pub remove_cover: &'static str,
    pub categories: &'static str,
    pub all_categories: &'static str,
    pub new_category: &'static str,
    pub add: &'static str,
    pub no_categories: &'static str,
    pub no_items_in_category: &'static str,
    pub category_color: &'static str,
    pub close: &'static str,
    pub edit_library: &'static str,
    pub delete_library: &'static str,
    pub delete_library_hint: &'static str,
    pub edit_video: &'static str,
    pub change_poster: &'static str,
    pub play_title: fn(&str) -> String,
    pub edit_title: fn(&str) -> String,
    pub section_playback: &'static str,
    pub section_sharing: &'static str,

    // Now playing
    pub seeds: &'static str,
    pub health_unknown: &'static str,
    pub health_idle: &'static str,
    pub health_none: &'static str,
    pub health_weak: &'static str,
    pub health_fair: &'static str,
    pub health_good: &'static str,
    pub health_title: &'static str,

    // Settings
    pub settings_saved: &'static str,
    pub language: &'static str,
    pub buffer_label: fn(u64) -> String,
    pub buffer_hint: &'static str,
    pub share_label: &'static str,
    pub share_hint: &'static str,
    pub upload_limit: &'static str,
    pub upload_limit_choice: fn(u32) -> String,
    pub upload_unlimited: &'static str,
    pub sharing_on_toast: &'static str,
    pub sharing_off_toast: &'static str,
    pub terms_of_use: &'static str,
    pub about: fn(&str, &str, &str) -> String,

    // Metadata and built-in player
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
    pub next_video: &'static str,
    pub volume: &'static str,
    pub speed: &'static str,
    pub audio_and_subs: &'static str,
    pub watching: &'static str,
    pub sharing_status: fn(&str, &str) -> String,
    pub sharing_on_title: &'static str,
    pub sharing_off_title: &'static str,
    pub sharing_off: &'static str,

    // Terms
    pub terms_title: &'static str,
    pub terms_lead: &'static str,
    pub quit: &'static str,
    pub accept: &'static str,
}

pub static EN: Tr = Tr {
    unexpected_error: "Unexpected error in the app.",
    loading: "Loading…",
    save: "Save",
    cancel: "Cancel",
    create: "Create",
    videos: |n| if n == 1 { "1 video".into() } else { format!("{n} videos") },

    nav_home: "Home",
    nav_settings: "Settings",
    libraries: "Libraries",
    new_library: "New library",
    library_name: "Library name",
    no_libraries: "No libraries yet.",
    import_library: "Import library…",
    export_all: "Export libraries…",
    export_all_dialog_title: "Export all libraries",
    libraries_saved_to: |p| format!("Libraries saved to {p}"),
    imported: |name, videos, skipped| {
        let skipped = if skipped > 0 { format!(" ({skipped} skipped)") } else { String::new() };
        format!("Imported \"{name}\": {videos}{skipped}")
    },

    home_title: "What are we watching?",
    home_lead: "Paste a magnet link. The video plays right here while it arrives from the swarm, and only a slice stays in memory.",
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
    export_library: "Export",
    delete: "Delete",
    confirm_delete: "Confirm delete",
    library_empty: "Empty library. Open a magnet link and use “+ Library” on a video.",
    library_saved_to: |p| format!("Library saved to {p}"),
    remove_from_library: "Remove from library",
    title: "Title",
    notes: "Notes",
    export_dialog_title: "Export library",
    import_dialog_title: "Import library",
    library_filter: "Enxamecast library",
    library_cover: "Library cover",
    set_cover: "Cover…",
    remove_cover: "Remove cover",
    categories: "Categories",
    all_categories: "All",
    new_category: "New category",
    add: "Add",
    no_categories: "No categories yet. Create one when editing a video in a library.",
    no_items_in_category: "No video in this library has this category.",
    category_color: "Color",
    close: "Close",
    edit_library: "Edit library",
    delete_library: "Delete library",
    delete_library_hint: "Deleting removes this library and its list. The videos stay in the swarm and in your other libraries.",
    edit_video: "Edit video",
    change_poster: "Change poster and synopsis",
    play_title: |t| format!("Play {t}"),
    edit_title: |t| format!("Edit {t}"),
    section_playback: "Playback",
    section_sharing: "Sharing",

    seeds: "Seeds",
    health_unknown: "Searching",
    health_idle: "Idle",
    health_none: "No seeds",
    health_weak: "Weak",
    health_fair: "Fair",
    health_good: "Good",
    health_title: "Seed health, based on the seeds connected now (people with the complete torrent). More seeds, less chance of the video stalling.",

    settings_saved: "Settings saved.",
    language: "Language",
    buffer_label: |mb| format!("In-memory buffer: {mb} MB"),
    buffer_hint: "How much of the video is kept in RAM. More buffer lets you seek back without downloading again. Nothing is written to disk.",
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
    converting_image: "Converting image…",
    image_hint: "Poster up to 400×600 and background up to 1280×720, saved as JPEG.",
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
    next_video: "Next video",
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
    unexpected_error: "Erro inesperado no app.",
    loading: "Carregando…",
    save: "Salvar",
    cancel: "Cancelar",
    create: "Criar",
    videos: |n| if n == 1 { "1 vídeo".into() } else { format!("{n} vídeos") },

    nav_home: "Início",
    nav_settings: "Configurações",
    libraries: "Bibliotecas",
    new_library: "Nova biblioteca",
    library_name: "Nome da biblioteca",
    no_libraries: "Nenhuma biblioteca ainda.",
    import_library: "Importar biblioteca…",
    export_all: "Exportar bibliotecas…",
    export_all_dialog_title: "Exportar todas as bibliotecas",
    libraries_saved_to: |p| format!("Bibliotecas salvas em {p}"),
    imported: |name, videos, skipped| {
        let skipped = if skipped > 0 { format!(" ({skipped} ignorados)") } else { String::new() };
        format!("Importei \"{name}\": {videos}{skipped}")
    },

    home_title: "O que vamos assistir?",
    home_lead: "Cole um link magnet. O vídeo toca aqui mesmo enquanto chega do enxame, e só um pedaço fica na memória.",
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
    export_library: "Exportar",
    delete: "Excluir",
    confirm_delete: "Confirmar exclusão",
    library_empty: "Biblioteca vazia. Abra um link magnet e use “+ Biblioteca” num vídeo.",
    library_saved_to: |p| format!("Biblioteca salva em {p}"),
    remove_from_library: "Tirar da biblioteca",
    title: "Título",
    notes: "Notas",
    export_dialog_title: "Exportar biblioteca",
    import_dialog_title: "Importar biblioteca",
    library_filter: "Biblioteca do Enxamecast",
    library_cover: "Capa da biblioteca",
    set_cover: "Capa…",
    remove_cover: "Tirar capa",
    categories: "Categorias",
    all_categories: "Todas",
    new_category: "Nova categoria",
    add: "Adicionar",
    no_categories: "Nenhuma categoria ainda. Crie uma ao editar um vídeo numa biblioteca.",
    no_items_in_category: "Nenhum vídeo desta biblioteca tem essa categoria.",
    category_color: "Cor",
    close: "Fechar",
    edit_library: "Editar biblioteca",
    delete_library: "Apagar biblioteca",
    delete_library_hint: "Apagar tira esta biblioteca e a lista dela. Os vídeos continuam no enxame e nas suas outras bibliotecas.",
    edit_video: "Editar vídeo",
    change_poster: "Trocar capa e sinopse",
    play_title: |t| format!("Tocar {t}"),
    edit_title: |t| format!("Editar {t}"),
    section_playback: "Reprodução",
    section_sharing: "Compartilhamento",

    seeds: "Seeds",
    health_unknown: "Procurando",
    health_idle: "Em espera",
    health_none: "Sem seeds",
    health_weak: "Fraca",
    health_fair: "Razoável",
    health_good: "Boa",
    health_title: "Saúde do seed, pelos seeds conectados agora (quem tem o torrent completo). Quanto mais seeds, menor a chance de o vídeo travar.",

    settings_saved: "Configurações salvas.",
    language: "Idioma",
    buffer_label: |mb| format!("Buffer na memória: {mb} MB"),
    buffer_hint: "Quanto do vídeo fica guardado na RAM. Mais buffer deixa voltar no vídeo sem baixar de novo. Nada é gravado no disco.",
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
    converting_image: "Convertendo imagem…",
    image_hint: "Pôster até 400×600 e fundo até 1280×720, salvos em JPEG.",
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
    next_video: "Próximo vídeo",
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
    unexpected_error: "Error inesperado en la app.",
    loading: "Cargando…",
    save: "Guardar",
    cancel: "Cancelar",
    create: "Crear",
    videos: |n| if n == 1 { "1 video".into() } else { format!("{n} videos") },

    nav_home: "Inicio",
    nav_settings: "Configuración",
    libraries: "Bibliotecas",
    new_library: "Nueva biblioteca",
    library_name: "Nombre de la biblioteca",
    no_libraries: "Todavía no hay bibliotecas.",
    import_library: "Importar biblioteca…",
    export_all: "Exportar bibliotecas…",
    export_all_dialog_title: "Exportar todas las bibliotecas",
    libraries_saved_to: |p| format!("Bibliotecas guardadas en {p}"),
    imported: |name, videos, skipped| {
        let skipped = if skipped > 0 { format!(" ({skipped} omitidos)") } else { String::new() };
        format!("Importé \"{name}\": {videos}{skipped}")
    },

    home_title: "¿Qué vamos a ver?",
    home_lead: "Pega un enlace magnet. El video se reproduce aquí mismo mientras llega del enjambre, y solo un fragmento queda en memoria.",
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
    export_library: "Exportar",
    delete: "Eliminar",
    confirm_delete: "Confirmar eliminación",
    library_empty: "Biblioteca vacía. Abre un enlace magnet y usa “+ Biblioteca” en un video.",
    library_saved_to: |p| format!("Biblioteca guardada en {p}"),
    remove_from_library: "Quitar de la biblioteca",
    title: "Título",
    notes: "Notas",
    export_dialog_title: "Exportar biblioteca",
    import_dialog_title: "Importar biblioteca",
    library_filter: "Biblioteca de Enxamecast",
    library_cover: "Portada de la biblioteca",
    set_cover: "Portada…",
    remove_cover: "Quitar portada",
    categories: "Categorías",
    all_categories: "Todas",
    new_category: "Nueva categoría",
    add: "Añadir",
    no_categories: "Todavía no hay categorías. Crea una al editar un video en una biblioteca.",
    no_items_in_category: "Ningún video de esta biblioteca tiene esa categoría.",
    category_color: "Color",
    close: "Cerrar",
    edit_library: "Editar biblioteca",
    delete_library: "Borrar biblioteca",
    delete_library_hint: "Borrar quita esta biblioteca y su lista. Los videos siguen en el enjambre y en tus otras bibliotecas.",
    edit_video: "Editar video",
    change_poster: "Cambiar portada y sinopsis",
    play_title: |t| format!("Reproducir {t}"),
    edit_title: |t| format!("Editar {t}"),
    section_playback: "Reproducción",
    section_sharing: "Compartir",

    seeds: "Seeds",
    health_unknown: "Buscando",
    health_idle: "En espera",
    health_none: "Sin seeds",
    health_weak: "Débil",
    health_fair: "Regular",
    health_good: "Buena",
    health_title: "Salud del seed, según los seeds conectados ahora (quienes tienen el torrent completo). Cuantos más seeds, menos probable es que el video se detenga.",

    settings_saved: "Configuración guardada.",
    language: "Idioma",
    buffer_label: |mb| format!("Búfer en memoria: {mb} MB"),
    buffer_hint: "Cuánto del video se guarda en la RAM. Más búfer permite retroceder sin volver a descargar. Nada se escribe en el disco.",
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
    converting_image: "Convirtiendo imagen…",
    image_hint: "Póster hasta 400×600 y fondo hasta 1280×720, guardados en JPEG.",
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
    next_video: "Siguiente video",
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
