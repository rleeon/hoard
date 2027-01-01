//! What the notification says, and in which language.
//!
//! The daemon cannot use the frontend's i18n (it is Svelte JSON loaded in the
//! webview), so the sentences it sends live here, in the same eight languages the
//! app has. There are few of them. If one day there are many, the answer is sharing
//! the `.json` at compile time, not two catalogues that drift.
//!
//! The language comes from the preference the user picked in Settings
//! (`prefs.language`, which until now only the frontend read) and, when they have
//! not touched it, from the environment (`LC_ALL`/`LC_MESSAGES`/`LANG`) and then the
//! OS. Windows sets none of those variables, so without the last step a Windows
//! machine with no choice saved got English. A background service that notifies in
//! a different language from the window reads like a different program. The tray
//! menu goes by the same rule.

use hoard_agent::places::short_path;
use hoard_core::ipc::events::TooLargeKind;

use super::Kind;

/// Un aviso ya escrito, listo para el transporte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub title: String,
    pub body: String,
}

/// Los idiomas de la app (`ui/src/lib/i18n/locales`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Es,
    De,
    Fr,
    It,
    Ja,
    Pt,
    Zh,
}

impl Lang {
    /// The user's language: what they picked in the app first, and failing that,
    /// what the environment says. Anything we do not recognise falls back to
    /// English, which is the source language.
    pub fn for_user(pref: Option<&str>) -> Self {
        pref.and_then(Self::parse)
            .or_else(Self::from_env)
            .or_else(|| sys_locale::get_locale().as_deref().and_then(Self::parse))
            .unwrap_or(Lang::En)
    }

    /// `"es"`, `"es-ES"`, `"es_ES.UTF-8"` → [`Lang::Es`].
    fn parse(tag: &str) -> Option<Self> {
        let head = tag
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match head.as_str() {
            "en" => Some(Lang::En),
            "es" => Some(Lang::Es),
            "de" => Some(Lang::De),
            "fr" => Some(Lang::Fr),
            "it" => Some(Lang::It),
            "ja" => Some(Lang::Ja),
            "pt" => Some(Lang::Pt),
            "zh" => Some(Lang::Zh),
            _ => None,
        }
    }

    fn from_env() -> Option<Self> {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|key| std::env::var(key).ok())
            .filter(|value| !value.is_empty())
            .find_map(|value| Self::parse(&value))
    }

    fn strings(self) -> Strings {
        match self {
            Lang::En => EN,
            Lang::Es => ES,
            Lang::De => DE,
            Lang::Fr => FR,
            Lang::It => IT,
            Lang::Ja => JA,
            Lang::Pt => PT,
            Lang::Zh => ZH,
        }
    }
}

/// A sentence for one of something, and the one for several.
type Counted = [&'static str; 2];

/// One language's sentences. The slots (`{name}`, `{version}`...) are filled in by
/// [`fill`]; a test checks that no language drops one along the way.
#[derive(Debug, Clone, Copy)]
struct Strings {
    saved_title: &'static str,
    /// `{name}`, `{version}`, `{size}`
    saved_body: &'static str,
    restored_title: &'static str,
    /// `{name}`, `{version}`, `{size}`
    restored_body: &'static str,
    failed_title: &'static str,
    failed_retrying_title: &'static str,
    /// `{name}`, `{error}`
    failed_body: &'static str,
    too_large_title: &'static str,
    /// `{name}`, `{size}`, `{limit}`
    too_large_body: &'static str,
    /// No numbers: a self-hosted 413 carries neither limit nor size. `{name}`
    too_large_body_generic: &'static str,
    /// A 413 from the user's own server: the cap is the operator's
    /// (`storage.max_snapshot_size_mb`), not a plan's, so the sentence must not
    /// mention plans, and must not print a size. Self-hosted aborts mid-stream
    /// and reports how far it got, never the save's size. `{name}`, `{limit}`
    too_large_server_title: &'static str,
    too_large_server_body: &'static str,
    /// The same, for when the server **did** say the size: the content-addressed
    /// path declares the whole version before moving a byte, so there the number is
    /// exact and not a floor. `{name}`, `{size}`, `{limit}`
    too_large_server_body_sized: &'static str,
    /// A 413 nobody at Hoard wrote: a reverse proxy or tunnel in front of the
    /// server refused the body. Nothing in Hoard's settings changes it. `{name}`
    too_large_proxy_title: &'static str,
    too_large_proxy_body: &'static str,
    stuck_title: &'static str,
    /// `{name}`, `{count}`
    stuck_body: &'static str,
    /// There is a new version and this machine **cannot** install it on its own:
    /// somebody has to approve the privilege dialog. It is the only update
    /// notification that gets sent, and that is why: on the routes that apply
    /// themselves there is nothing to ask anybody, so notifying would be noise.
    update_ready_title: &'static str,
    /// `{version}`
    update_ready_body: &'static str,
    /// "Back up everything now" from the tray, which no longer opens the window.
    backup_all_title: &'static str,
    /// `{count}`
    backup_all_body: Counted,
    quota_full_title: &'static str,
    /// `{name}`
    quota_full_body: &'static str,
    trimmed_title: &'static str,
    /// `{name}`, `{count}`
    trimmed_body: Counted,
    unreadable_title: &'static str,
    /// `{name}`, `{count}`
    unreadable_body: Counted,
    /// Not one file could be read, so there is no copy at all.
    unreadable_none_title: &'static str,
    /// `{name}`, `{count}`
    unreadable_none_body: Counted,
    blocked_title: &'static str,
    /// `{name}`, `{count}`
    blocked_body: &'static str,
    wrong_folder_title: &'static str,
    /// `{name}`
    wrong_folder_body: &'static str,
    conflicts_title: &'static str,
    /// `{name}`, `{count}`
    conflicts_body: Counted,
    game_started_title: &'static str,
    game_stopped_title: &'static str,
    /// Each of these three has a `_title` for the notification, which names the
    /// game, a `_row` for the list, which has it in another column, and a `_many`
    /// for several at once. The body does for the two. `{name}`, `{count}`, `{path}`
    ai_tracked_title: &'static str,
    ai_tracked_row: &'static str,
    ai_tracked_many: &'static str,
    ai_tracked_body: &'static str,
    ai_untracked_title: &'static str,
    ai_untracked_row: &'static str,
    ai_untracked_many: &'static str,
    ai_untracked_body: &'static str,
    folder_title: &'static str,
    folder_row: &'static str,
    folder_many: &'static str,
    folder_body: &'static str,
    /// What a failed backup says in place of the engine's own text.
    error_unreachable: &'static str,
    error_timeout: &'static str,
    error_signed_out: &'static str,
    error_disk_full: &'static str,
    error_permission: &'static str,
    error_storage: &'static str,
    error_busy: &'static str,
    error_rate: &'static str,
    error_server: &'static str,
    error_level: &'static str,
    error_other: &'static str,
}

const EN: Strings = Strings {
    saved_title: "Backup saved",
    saved_body: "{name} · v{version} ({size})",
    restored_title: "Save downloaded from the cloud",
    restored_body: "{name} · v{version} ({size})",
    failed_title: "Backup failed",
    failed_retrying_title: "Backup failed (retrying)",
    failed_body: "{name}: {error}",
    too_large_title: "That save is over your plan",
    too_large_body: "{name}: {size} is over your {limit} per-save limit.",
    too_large_body_generic: "{name} is over your per-save limit.",
    too_large_server_title: "That save is over your server's limit",
    too_large_server_body: "{name}: over the {limit} per-save limit on your own server.",
    too_large_server_body_sized: "{name}: {size} is over the {limit} per-save limit on your own server.",
    too_large_proxy_title: "Something refused that upload",
    too_large_proxy_body: "{name} was refused as too large, not by Hoard but by something in front of your server.",
    stuck_title: "Cloud restore is failing",
    stuck_body: "{name}, failures in a row: {count}. Hoard keeps retrying, less and less often.",
    update_ready_title: "An update is waiting",
    update_ready_body: "Hoard {version} is downloaded. Open Hoard to install it; your system will ask for permission.",
    backup_all_title: "Backing up everything",
    backup_all_body: ["Checking 1 game. If it changed, it gets a new version.", "Checking {count} games. The ones that changed get a new version."],
    quota_full_title: "Your storage is full",
    quota_full_body: "{name} wasn't uploaded. Free some space to keep backing up.",
    trimmed_title: "Partial backup",
    trimmed_body: ["{name}: 1 older file didn't fit in your plan and was left out.", "{name}: {count} older files didn't fit in your plan and were left out."],
    unreadable_title: "Some files couldn't be read",
    unreadable_body: ["{name}: 1 file was left out of this backup.", "{name}: {count} files were left out of this backup."],
    unreadable_none_title: "Nothing was backed up",
    unreadable_none_body: ["{name}: Hoard couldn't read its only file.", "{name}: Hoard couldn't read any of its {count} files."],
    blocked_title: "A backup needs your attention",
    blocked_body: "{name}: Hoard stopped retrying after {count} conflicts. Open Hoard to fix it.",
    wrong_folder_title: "Nothing to back up",
    wrong_folder_body: "{name}: the save folder is empty and may be the wrong one.",
    conflicts_title: "Conflicting files kept aside",
    conflicts_body: ["{name}: 1 local file was moved aside before applying the cloud version.", "{name}: {count} local files were moved aside before applying the cloud version."],
    game_started_title: "Game started",
    game_stopped_title: "Game closed",
    ai_tracked_title: "Ariadne started tracking {name}",
    ai_tracked_row: "Ariadne started tracking it",
    ai_tracked_many: "Ariadne started tracking {count} games",
    ai_tracked_body: "It found saves in {path}.",
    ai_untracked_title: "Ariadne stopped tracking {name}",
    ai_untracked_row: "Ariadne stopped tracking it",
    ai_untracked_many: "Ariadne stopped tracking {count} games",
    ai_untracked_body: "That folder no longer looks like saves to it. The versions you have are kept.",
    folder_title: "The folder of {name} is gone",
    folder_row: "Its folder is gone",
    folder_many: "{count} games lost their folder",
    folder_body: "It was here: {path}. No new backups until it comes back or you choose another one.",
    error_unreachable: "can't reach the server",
    error_timeout: "the server took too long to answer",
    error_signed_out: "signed out, open Hoard to sign in again",
    error_disk_full: "the disk is full",
    error_permission: "no permission for a file or its folder",
    error_storage: "can't reach the storage that holds your saves",
    error_busy: "the game was still using the save",
    error_rate: "too many requests in a row, Hoard will try again later",
    error_server: "the server had a problem",
    error_level: "the cloud version is of another folder of the game",
    error_other: "something unexpected went wrong, the details are in the log",
};

const ES: Strings = Strings {
    saved_title: "Copia guardada",
    saved_body: "{name} · v{version} ({size})",
    restored_title: "Partida descargada de la nube",
    restored_body: "{name} · v{version} ({size})",
    failed_title: "La copia falló",
    failed_retrying_title: "La copia falló (reintentando)",
    failed_body: "{name}: {error}",
    too_large_title: "La partida supera tu plan",
    too_large_body: "{name}: {size} supera tu límite de {limit} por partida.",
    too_large_body_generic: "{name} supera tu límite por partida.",
    too_large_server_title: "La partida supera el límite de tu servidor",
    too_large_server_body: "{name}: supera el límite de {limit} por partida de tu propio servidor.",
    too_large_server_body_sized:
        "{name}: {size} supera el límite de {limit} por partida de tu propio servidor.",
    too_large_proxy_title: "Algo rechazó esa subida",
    too_large_proxy_body:
        "{name} se rechazó por grande, y no fue Hoard: fue algo que hay delante de tu servidor.",
    stuck_title: "La restauración desde la nube está fallando",
    stuck_body:
        "{name}, fallos seguidos: {count}. Hoard sigue reintentando, cada vez con menos frecuencia.",
    update_ready_title: "Hay una actualización esperando",
    update_ready_body:
        "Hoard {version} está descargada. Abre Hoard para instalarla; tu sistema te pedirá permiso.",
    backup_all_title: "Copiando todo",
    backup_all_body: [
        "Revisando 1 juego. Si ha cambiado, tendrá una versión nueva.",
        "Revisando {count} juegos. Los que hayan cambiado tendrán una versión nueva.",
    ],
    quota_full_title: "Tu almacenamiento está lleno",
    quota_full_body: "{name} no se ha subido. Libera espacio para seguir haciendo copias.",
    trimmed_title: "Copia parcial",
    trimmed_body: [
        "{name}: 1 archivo antiguo no cabe en tu plan y se ha quedado fuera.",
        "{name}: {count} archivos antiguos no caben en tu plan y se han quedado fuera.",
    ],
    unreadable_title: "Algunos archivos no se pudieron leer",
    unreadable_body: [
        "{name}: 1 archivo se ha quedado fuera de esta copia.",
        "{name}: {count} archivos se han quedado fuera de esta copia.",
    ],
    unreadable_none_title: "No se ha copiado nada",
    unreadable_none_body: [
        "{name}: Hoard no ha podido leer su único archivo.",
        "{name}: Hoard no ha podido leer ninguno de sus {count} archivos.",
    ],
    blocked_title: "Una copia necesita tu atención",
    blocked_body:
        "{name}: Hoard dejó de reintentar tras {count} conflictos. Abre Hoard para resolverlo.",
    wrong_folder_title: "Nada que copiar",
    wrong_folder_body: "{name}: la carpeta de partidas está vacía y puede que no sea la correcta.",
    conflicts_title: "Archivos en conflicto guardados aparte",
    conflicts_body: [
        "{name}: 1 archivo local se apartó antes de aplicar la versión de la nube.",
        "{name}: {count} archivos locales se apartaron antes de aplicar la versión de la nube.",
    ],
    game_started_title: "Juego iniciado",
    game_stopped_title: "Juego cerrado",
    ai_tracked_title: "Ariadne empezó a seguir {name}",
    ai_tracked_row: "Ariadne empezó a seguirlo",
    ai_tracked_many: "Ariadne empezó a seguir {count} juegos",
    ai_tracked_body: "Encontró partidas en {path}.",
    ai_untracked_title: "Ariadne dejó de seguir {name}",
    ai_untracked_row: "Ariadne dejó de seguirlo",
    ai_untracked_many: "Ariadne dejó de seguir {count} juegos",
    ai_untracked_body:
        "Le pareció que esa carpeta no tiene partidas. Las versiones que tienes se conservan.",
    folder_title: "La carpeta de {name} ya no está",
    folder_row: "Su carpeta ya no está",
    folder_many: "{count} juegos se han quedado sin carpeta",
    folder_body: "Estaba aquí: {path}. No habrá copias nuevas hasta que vuelva o elijas otra.",
    error_unreachable: "no se puede conectar con el servidor",
    error_timeout: "el servidor tardó demasiado en responder",
    error_signed_out: "sesión cerrada, abre Hoard para volver a entrar",
    error_disk_full: "el disco está lleno",
    error_permission: "falta permiso en un archivo o en su carpeta",
    error_storage: "no se puede conectar con el almacén de las partidas",
    error_busy: "el juego aún estaba usando la partida",
    error_rate: "demasiadas peticiones seguidas, Hoard lo intentará más tarde",
    error_server: "el servidor ha tenido un problema",
    error_level: "la versión de la nube es de otra carpeta del juego",
    error_other: "ha fallado algo inesperado, el detalle está en el registro",
};

const DE: Strings = Strings {
    saved_title: "Sicherung gespeichert",
    saved_body: "{name} · v{version} ({size})",
    restored_title: "Spielstand aus der Cloud geladen",
    restored_body: "{name} · v{version} ({size})",
    failed_title: "Sicherung fehlgeschlagen",
    failed_retrying_title: "Sicherung fehlgeschlagen (neuer Versuch)",
    failed_body: "{name}: {error}",
    too_large_title: "Der Spielstand sprengt deinen Tarif",
    too_large_body: "{name}: {size} überschreitet das Limit von {limit} pro Spielstand.",
    too_large_body_generic: "{name} überschreitet dein Limit pro Spielstand.",
    too_large_server_title: "Der Spielstand sprengt das Limit deines Servers",
    too_large_server_body: "{name}: über dem Limit von {limit} pro Spielstand auf deinem eigenen Server.",
    too_large_server_body_sized: "{name}: {size} ist über dem Limit von {limit} pro Spielstand auf deinem eigenen Server.",
    too_large_proxy_title: "Etwas hat den Upload abgelehnt",
    too_large_proxy_body: "{name} wurde als zu groß abgelehnt, nicht von Hoard, sondern von etwas vor deinem Server.",
    stuck_title: "Die Wiederherstellung aus der Cloud schlägt fehl",
    stuck_body: "{name}, Fehler in Folge: {count}. Hoard versucht es weiter, immer seltener.",
    update_ready_title: "Ein Update wartet",
    update_ready_body: "Hoard {version} ist heruntergeladen. Öffne Hoard, um es zu installieren; dein System fragt nach der Berechtigung.",
    backup_all_title: "Alles wird gesichert",
    backup_all_body: ["1 Spiel wird geprüft. Hat es sich geändert, bekommt es eine neue Version.", "{count} Spiele werden geprüft. Geänderte bekommen eine neue Version."],
    quota_full_title: "Dein Speicher ist voll",
    quota_full_body: "{name} wurde nicht hochgeladen. Gib Speicher frei, um weiter zu sichern.",
    trimmed_title: "Teilweise Sicherung",
    trimmed_body: ["{name}: 1 ältere Datei passt nicht in deinen Tarif und wurde ausgelassen.", "{name}: {count} ältere Dateien passen nicht in deinen Tarif und wurden ausgelassen."],
    unreadable_title: "Einige Dateien konnten nicht gelesen werden",
    unreadable_body: ["{name}: 1 Datei fehlt in dieser Sicherung.", "{name}: {count} Dateien fehlen in dieser Sicherung."],
    unreadable_none_title: "Nichts gesichert",
    unreadable_none_body: ["{name}: Hoard konnte die einzige Datei nicht lesen.", "{name}: Hoard konnte keine der {count} Dateien lesen."],
    blocked_title: "Eine Sicherung braucht deine Aufmerksamkeit",
    blocked_body: "{name}: Hoard hat nach {count} Konflikten aufgehört, es weiter zu versuchen. Öffne Hoard, um das zu beheben.",
    wrong_folder_title: "Nichts zu sichern",
    wrong_folder_body: "{name}: Der Spielstand-Ordner ist leer und vielleicht der falsche.",
    conflicts_title: "Konfliktdateien beiseitegelegt",
    conflicts_body: ["{name}: 1 lokale Datei wurde vor dem Anwenden der Cloud-Version beiseitegelegt.", "{name}: {count} lokale Dateien wurden vor dem Anwenden der Cloud-Version beiseitegelegt."],
    game_started_title: "Spiel gestartet",
    game_stopped_title: "Spiel beendet",
    ai_tracked_title: "Ariadne verfolgt jetzt {name}",
    ai_tracked_row: "Ariadne verfolgt es jetzt",
    ai_tracked_many: "Ariadne verfolgt jetzt {count} Spiele",
    ai_tracked_body: "Sie hat Spielstände in {path} gefunden.",
    ai_untracked_title: "Ariadne verfolgt {name} nicht mehr",
    ai_untracked_row: "Ariadne verfolgt es nicht mehr",
    ai_untracked_many: "Ariadne verfolgt {count} Spiele nicht mehr",
    ai_untracked_body: "Der Ordner sieht für sie nicht mehr nach Spielständen aus. Deine Versionen bleiben erhalten.",
    folder_title: "Der Ordner von {name} ist weg",
    folder_row: "Der Ordner ist weg",
    folder_many: "{count} Spiele haben ihren Ordner verloren",
    folder_body: "Er war hier: {path}. Neue Sicherungen gibt es erst, wenn er zurück ist oder du einen anderen wählst.",
    error_unreachable: "Server nicht erreichbar",
    error_timeout: "der Server hat zu lange gebraucht",
    error_signed_out: "abgemeldet, öffne Hoard, um dich wieder anzumelden",
    error_disk_full: "die Festplatte ist voll",
    error_permission: "keine Berechtigung für eine Datei oder ihren Ordner",
    error_storage: "der Speicher deiner Spielstände ist nicht erreichbar",
    error_busy: "das Spiel benutzte den Spielstand noch",
    error_rate: "zu viele Anfragen hintereinander, Hoard versucht es später wieder",
    error_server: "beim Server ist ein Problem aufgetreten",
    error_level: "die Cloud-Version stammt aus einem anderen Ordner des Spiels",
    error_other: "etwas Unerwartetes ist schiefgelaufen, Details stehen im Protokoll",
};

const FR: Strings = Strings {
    saved_title: "Sauvegarde enregistrée",
    saved_body: "{name} · v{version} ({size})",
    restored_title: "Sauvegarde téléchargée depuis le cloud",
    restored_body: "{name} · v{version} ({size})",
    failed_title: "Échec de la sauvegarde",
    failed_retrying_title: "Échec de la sauvegarde (nouvelle tentative)",
    failed_body: "{name} : {error}",
    too_large_title: "Cette sauvegarde dépasse votre offre",
    too_large_body: "{name} : {size} dépasse votre limite de {limit} par sauvegarde.",
    too_large_body_generic: "{name} dépasse votre limite par sauvegarde.",
    too_large_server_title: "Cette sauvegarde dépasse la limite de votre serveur",
    too_large_server_body: "{name} : au-delà de la limite de {limit} par sauvegarde de votre propre serveur.",
    too_large_server_body_sized: "{name} : {size}, au-delà de la limite de {limit} par sauvegarde de votre propre serveur.",
    too_large_proxy_title: "Quelque chose a refusé cet envoi",
    too_large_proxy_body: "{name} a été refusé car trop volumineux, non par Hoard, mais par quelque chose devant votre serveur.",
    stuck_title: "La restauration depuis le cloud échoue",
    stuck_body: "{name}, échecs consécutifs : {count}. Hoard réessaie, de moins en moins souvent.",
    update_ready_title: "Une mise à jour attend",
    update_ready_body: "Hoard {version} est téléchargé. Ouvrez Hoard pour l'installer ; votre système demandera l'autorisation.",
    backup_all_title: "Sauvegarde de tout",
    backup_all_body: ["1 jeu à vérifier. S'il a changé, il aura une nouvelle version.", "{count} jeux à vérifier. Ceux qui ont changé auront une nouvelle version."],
    quota_full_title: "Votre stockage est plein",
    quota_full_body: "{name} n'a pas été envoyé. Libérez de l'espace pour continuer les sauvegardes.",
    trimmed_title: "Sauvegarde partielle",
    trimmed_body: ["{name} : 1 fichier ancien ne tient pas dans votre offre et a été laissé de côté.", "{name} : {count} fichiers anciens ne tiennent pas dans votre offre et ont été laissés de côté."],
    unreadable_title: "Certains fichiers n'ont pas pu être lus",
    unreadable_body: ["{name} : 1 fichier manque dans cette sauvegarde.", "{name} : {count} fichiers manquent dans cette sauvegarde."],
    unreadable_none_title: "Rien n'a été sauvegardé",
    unreadable_none_body: ["{name} : Hoard n'a pas pu lire son seul fichier.", "{name} : Hoard n'a pu lire aucun de ses {count} fichiers."],
    blocked_title: "Une sauvegarde demande votre attention",
    blocked_body: "{name} : Hoard a cessé de réessayer après {count} conflits. Ouvrez Hoard pour le résoudre.",
    wrong_folder_title: "Rien à sauvegarder",
    wrong_folder_body: "{name} : le dossier de sauvegardes est vide et n'est peut-être pas le bon.",
    conflicts_title: "Fichiers en conflit mis de côté",
    conflicts_body: ["{name} : 1 fichier local a été mis de côté avant d'appliquer la version du cloud.", "{name} : {count} fichiers locaux ont été mis de côté avant d'appliquer la version du cloud."],
    game_started_title: "Jeu lancé",
    game_stopped_title: "Jeu fermé",
    ai_tracked_title: "Ariadne suit maintenant {name}",
    ai_tracked_row: "Ariadne le suit maintenant",
    ai_tracked_many: "Ariadne suit maintenant {count} jeux",
    ai_tracked_body: "Elle a trouvé des sauvegardes dans {path}.",
    ai_untracked_title: "Ariadne ne suit plus {name}",
    ai_untracked_row: "Ariadne ne le suit plus",
    ai_untracked_many: "Ariadne ne suit plus {count} jeux",
    ai_untracked_body: "Ce dossier ne lui semble plus contenir de sauvegardes. Vos versions sont conservées.",
    folder_title: "Le dossier de {name} a disparu",
    folder_row: "Son dossier a disparu",
    folder_many: "{count} jeux n'ont plus leur dossier",
    folder_body: "Il était ici : {path}. Pas de nouvelle sauvegarde avant qu'il revienne ou que vous en choisissiez un autre.",
    error_unreachable: "impossible de joindre le serveur",
    error_timeout: "le serveur a mis trop de temps à répondre",
    error_signed_out: "session fermée, ouvrez Hoard pour vous reconnecter",
    error_disk_full: "le disque est plein",
    error_permission: "pas d'autorisation pour un fichier ou son dossier",
    error_storage: "impossible de joindre le stockage de vos sauvegardes",
    error_busy: "le jeu utilisait encore la sauvegarde",
    error_rate: "trop de requêtes à la suite, Hoard réessaiera plus tard",
    error_server: "le serveur a rencontré un problème",
    error_level: "la version du cloud vient d'un autre dossier du jeu",
    error_other: "une erreur inattendue s'est produite, le détail est dans le journal",
};

const IT: Strings = Strings {
    saved_title: "Backup salvato",
    saved_body: "{name} · v{version} ({size})",
    restored_title: "Salvataggio scaricato dal cloud",
    restored_body: "{name} · v{version} ({size})",
    failed_title: "Backup non riuscito",
    failed_retrying_title: "Backup non riuscito (nuovo tentativo)",
    failed_body: "{name}: {error}",
    too_large_title: "Questo salvataggio supera il tuo piano",
    too_large_body: "{name}: {size} supera il tuo limite di {limit} per salvataggio.",
    too_large_body_generic: "{name} supera il tuo limite per salvataggio.",
    too_large_server_title: "Questo salvataggio supera il limite del tuo server",
    too_large_server_body: "{name}: oltre il limite di {limit} per salvataggio del tuo server.",
    too_large_server_body_sized: "{name}: {size}, oltre il limite di {limit} per salvataggio del tuo server.",
    too_large_proxy_title: "Qualcosa ha rifiutato il caricamento",
    too_large_proxy_body: "{name} è stato rifiutato perché troppo grande, non da Hoard ma da qualcosa davanti al tuo server.",
    stuck_title: "Il ripristino dal cloud non riesce",
    stuck_body: "{name}, errori di fila: {count}. Hoard continua a riprovare, sempre più di rado.",
    update_ready_title: "C'è un aggiornamento in attesa",
    update_ready_body: "Hoard {version} è scaricato. Apri Hoard per installarlo: il sistema ti chiederà il permesso.",
    backup_all_title: "Backup di tutto",
    backup_all_body: ["Controllo di 1 gioco. Se è cambiato, avrà una nuova versione.", "Controllo di {count} giochi. Quelli cambiati avranno una nuova versione."],
    quota_full_title: "Il tuo spazio è pieno",
    quota_full_body: "{name} non è stato caricato. Libera spazio per continuare con i backup.",
    trimmed_title: "Backup parziale",
    trimmed_body: ["{name}: 1 file più vecchio non rientra nel tuo piano ed è stato escluso.", "{name}: {count} file più vecchi non rientrano nel tuo piano e sono stati esclusi."],
    unreadable_title: "Alcuni file non si possono leggere",
    unreadable_body: ["{name}: 1 file è rimasto fuori da questo backup.", "{name}: {count} file sono rimasti fuori da questo backup."],
    unreadable_none_title: "Nessun backup fatto",
    unreadable_none_body: ["{name}: Hoard non è riuscito a leggere il suo unico file.", "{name}: Hoard non è riuscito a leggere nessuno dei suoi {count} file."],
    blocked_title: "Un backup richiede la tua attenzione",
    blocked_body: "{name}: Hoard ha smesso di riprovare dopo {count} conflitti. Apri Hoard per risolverlo.",
    wrong_folder_title: "Niente di cui fare il backup",
    wrong_folder_body: "{name}: la cartella dei salvataggi è vuota e forse non è quella giusta.",
    conflicts_title: "File in conflitto messi da parte",
    conflicts_body: ["{name}: 1 file locale è stato messo da parte prima di applicare la versione del cloud.", "{name}: {count} file locali sono stati messi da parte prima di applicare la versione del cloud."],
    game_started_title: "Gioco avviato",
    game_stopped_title: "Gioco chiuso",
    ai_tracked_title: "Ariadne ora monitora {name}",
    ai_tracked_row: "Ariadne ora lo monitora",
    ai_tracked_many: "Ariadne ora monitora {count} giochi",
    ai_tracked_body: "Ha trovato salvataggi in {path}.",
    ai_untracked_title: "Ariadne non monitora più {name}",
    ai_untracked_row: "Ariadne non lo monitora più",
    ai_untracked_many: "Ariadne non monitora più {count} giochi",
    ai_untracked_body: "Quella cartella non le sembra più contenere salvataggi. Le versioni che hai restano.",
    folder_title: "La cartella di {name} non c'è più",
    folder_row: "La sua cartella non c'è più",
    folder_many: "{count} giochi sono rimasti senza cartella",
    folder_body: "Era qui: {path}. Niente nuovi backup finché non torna o non ne scegli un'altra.",
    error_unreachable: "impossibile raggiungere il server",
    error_timeout: "il server ha impiegato troppo a rispondere",
    error_signed_out: "sessione scaduta, apri Hoard per accedere di nuovo",
    error_disk_full: "il disco è pieno",
    error_permission: "manca il permesso per un file o per la sua cartella",
    error_storage: "impossibile raggiungere l'archivio dei tuoi salvataggi",
    error_busy: "il gioco stava ancora usando il salvataggio",
    error_rate: "troppe richieste di seguito, Hoard riproverà più tardi",
    error_server: "il server ha avuto un problema",
    error_level: "la versione del cloud è di un'altra cartella del gioco",
    error_other: "qualcosa è andato storto, i dettagli sono nel registro",
};

const JA: Strings = Strings {
    saved_title: "バックアップを保存しました",
    saved_body: "{name} · v{version}（{size}）",
    restored_title: "クラウドからセーブをダウンロードしました",
    restored_body: "{name} · v{version}（{size}）",
    failed_title: "バックアップに失敗しました",
    failed_retrying_title: "バックアップに失敗しました（再試行中）",
    failed_body: "{name}：{error}",
    too_large_title: "このセーブはプランの上限を超えています",
    too_large_body: "{name}：{size} は 1 セーブあたりの上限 {limit} を超えています。",
    too_large_body_generic: "{name} は 1 セーブあたりの上限を超えています。",
    too_large_server_title: "このセーブはサーバーの上限を超えています",
    too_large_server_body: "{name}：自分のサーバーの 1 セーブあたりの上限 {limit} を超えています。",
    too_large_server_body_sized: "{name}：{size} は自分のサーバーの 1 セーブあたりの上限 {limit} を超えています。",
    too_large_proxy_title: "アップロードが拒否されました",
    too_large_proxy_body: "{name} はサイズ超過で拒否されました。Hoard ではなく、サーバーの手前にある何かが拒否しています。",
    stuck_title: "クラウドからの復元に失敗しています",
    stuck_body: "{name}、連続失敗：{count} 回。Hoard は間隔を空けながら再試行を続けます。",
    update_ready_title: "アップデートが待機中です",
    update_ready_body: "Hoard {version} をダウンロード済みです。Hoard を開いてインストールしてください。システムが許可を求めます。",
    backup_all_title: "すべてをバックアップ中",
    backup_all_body: ["1 本のゲームを確認しています。変更があれば新しいバージョンが作られます。", "{count} 本のゲームを確認しています。変更のあったゲームには新しいバージョンが作られます。"],
    quota_full_title: "ストレージがいっぱいです",
    quota_full_body: "{name} はアップロードされませんでした。バックアップを続けるには空き容量を確保してください。",
    trimmed_title: "一部のみバックアップしました",
    trimmed_body: ["{name}：古いファイル {count} 個はプランの上限に収まらず、除外されました。", "{name}：古いファイル {count} 個はプランの上限に収まらず、除外されました。"],
    unreadable_title: "読み取れないファイルがあります",
    unreadable_body: ["{name}：{count} 個のファイルはこのバックアップに含まれていません。", "{name}：{count} 個のファイルはこのバックアップに含まれていません。"],
    unreadable_none_title: "バックアップされませんでした",
    unreadable_none_body: ["{name}：{count} 個のファイルをどれも読み取れませんでした。", "{name}：{count} 個のファイルをどれも読み取れませんでした。"],
    blocked_title: "バックアップの確認が必要です",
    blocked_body: "{name}：競合が {count} 回続いたため再試行を停止しました。Hoard を開いて解決してください。",
    wrong_folder_title: "バックアップするものがありません",
    wrong_folder_body: "{name}：セーブフォルダーが空です。フォルダーが間違っている可能性があります。",
    conflicts_title: "競合したファイルを別に保管しました",
    conflicts_body: ["{name}：クラウドのバージョンを適用する前に、ローカルのファイル {count} 個を別に保管しました。", "{name}：クラウドのバージョンを適用する前に、ローカルのファイル {count} 個を別に保管しました。"],
    game_started_title: "ゲームが起動しました",
    game_stopped_title: "ゲームが終了しました",
    ai_tracked_title: "Ariadne が {name} の監視を始めました",
    ai_tracked_row: "Ariadne が監視を始めました",
    ai_tracked_many: "Ariadne が {count} 本のゲームの監視を始めました",
    ai_tracked_body: "{path} でセーブを見つけました。",
    ai_untracked_title: "Ariadne が {name} の監視をやめました",
    ai_untracked_row: "Ariadne が監視をやめました",
    ai_untracked_many: "Ariadne が {count} 本のゲームの監視をやめました",
    ai_untracked_body: "このフォルダーにセーブはないと判断しました。これまでのバージョンは残ります。",
    folder_title: "{name} のフォルダーがなくなりました",
    folder_row: "フォルダーがなくなりました",
    folder_many: "{count} 本のゲームのフォルダーがなくなりました",
    folder_body: "元の場所: {path}。戻るか別のフォルダーを選ぶまで、新しいバックアップは作られません。",
    error_unreachable: "サーバーに接続できません",
    error_timeout: "サーバーの応答に時間がかかりすぎました",
    error_signed_out: "サインアウトしています。Hoard を開いてもう一度サインインしてください",
    error_disk_full: "ディスクがいっぱいです",
    error_permission: "ファイルかフォルダーへのアクセスが拒否されました",
    error_storage: "セーブデータの保管先に接続できません",
    error_busy: "ゲームがまだセーブデータを使用していました",
    error_rate: "リクエストが続きすぎました。Hoard があとでもう一度試します",
    error_server: "サーバーで問題が発生しました",
    error_level: "クラウドのバージョンはこのゲームの別のフォルダーのものです",
    error_other: "予期しない問題が発生しました。詳しくはログに記録されています",
};

const PT: Strings = Strings {
    saved_title: "Backup salvo",
    saved_body: "{name} · v{version} ({size})",
    restored_title: "Save baixado da nuvem",
    restored_body: "{name} · v{version} ({size})",
    failed_title: "O backup falhou",
    failed_retrying_title: "O backup falhou (tentando de novo)",
    failed_body: "{name}: {error}",
    too_large_title: "Este save passa do limite do seu plano",
    too_large_body: "{name}: {size} passa do seu limite de {limit} por save.",
    too_large_body_generic: "{name} passa do seu limite por save.",
    too_large_server_title: "Este save passa do limite do seu servidor",
    too_large_server_body: "{name}: acima do limite de {limit} por save do seu próprio servidor.",
    too_large_server_body_sized: "{name}: {size}, acima do limite de {limit} por save do seu próprio servidor.",
    too_large_proxy_title: "Algo recusou este envio",
    too_large_proxy_body: "{name} foi recusado por ser grande demais, não pelo Hoard, mas por algo na frente do seu servidor.",
    stuck_title: "A restauração a partir da nuvem está falhando",
    stuck_body: "{name}, falhas seguidas: {count}. O Hoard continua tentando, cada vez com menos frequência.",
    update_ready_title: "Há uma atualização esperando",
    update_ready_body: "O Hoard {version} já foi baixado. Abra o Hoard para instalar; o sistema vai pedir permissão.",
    backup_all_title: "Fazendo backup de tudo",
    backup_all_body: ["Verificando 1 jogo. Se mudou, ganha uma versão nova.", "Verificando {count} jogos. Os que mudaram ganham uma versão nova."],
    quota_full_title: "Seu armazenamento está cheio",
    quota_full_body: "{name} não foi enviado. Libere espaço para continuar fazendo backups.",
    trimmed_title: "Backup parcial",
    trimmed_body: ["{name}: 1 arquivo antigo não cabe no seu plano e ficou de fora.", "{name}: {count} arquivos antigos não cabem no seu plano e ficaram de fora."],
    unreadable_title: "Alguns arquivos não puderam ser lidos",
    unreadable_body: ["{name}: 1 arquivo ficou de fora deste backup.", "{name}: {count} arquivos ficaram de fora deste backup."],
    unreadable_none_title: "Nenhum backup foi feito",
    unreadable_none_body: ["{name}: o Hoard não conseguiu ler o único arquivo.", "{name}: o Hoard não conseguiu ler nenhum dos {count} arquivos."],
    blocked_title: "Um backup precisa da sua atenção",
    blocked_body: "{name}: o Hoard parou de tentar depois de {count} conflitos. Abra o Hoard para resolver.",
    wrong_folder_title: "Nada para fazer backup",
    wrong_folder_body: "{name}: a pasta de saves está vazia e pode não ser a certa.",
    conflicts_title: "Arquivos em conflito guardados à parte",
    conflicts_body: ["{name}: 1 arquivo local foi separado antes de aplicar a versão da nuvem.", "{name}: {count} arquivos locais foram separados antes de aplicar a versão da nuvem."],
    game_started_title: "Jogo iniciado",
    game_stopped_title: "Jogo fechado",
    ai_tracked_title: "A Ariadne começou a monitorar {name}",
    ai_tracked_row: "A Ariadne começou a monitorar este jogo",
    ai_tracked_many: "A Ariadne começou a monitorar {count} jogos",
    ai_tracked_body: "Ela encontrou saves em {path}.",
    ai_untracked_title: "A Ariadne parou de monitorar {name}",
    ai_untracked_row: "A Ariadne parou de monitorar este jogo",
    ai_untracked_many: "A Ariadne parou de monitorar {count} jogos",
    ai_untracked_body: "Essa pasta não parece mais ter saves. As versões que você tem continuam guardadas.",
    folder_title: "A pasta de {name} sumiu",
    folder_row: "A pasta deste jogo sumiu",
    folder_many: "{count} jogos ficaram sem pasta",
    folder_body: "Ela ficava aqui: {path}. Sem novos backups até ela voltar ou você escolher outra.",
    error_unreachable: "não foi possível conectar ao servidor",
    error_timeout: "o servidor demorou demais para responder",
    error_signed_out: "sessão encerrada, abra o Hoard para entrar de novo",
    error_disk_full: "o disco está cheio",
    error_permission: "falta permissão em um arquivo ou na pasta dele",
    error_storage: "não foi possível conectar ao armazenamento dos seus saves",
    error_busy: "o jogo ainda estava usando o save",
    error_rate: "muitas solicitações seguidas, o Hoard vai tentar de novo mais tarde",
    error_server: "o servidor teve um problema",
    error_level: "a versão da nuvem é de outra pasta do jogo",
    error_other: "algo inesperado deu errado, os detalhes estão no registro",
};

const ZH: Strings = Strings {
    saved_title: "备份已保存",
    saved_body: "{name} · v{version}（{size}）",
    restored_title: "已从云端下载存档",
    restored_body: "{name} · v{version}（{size}）",
    failed_title: "备份失败",
    failed_retrying_title: "备份失败（正在重试）",
    failed_body: "{name}：{error}",
    too_large_title: "该存档超出你的套餐",
    too_large_body: "{name}：{size} 超过每个存档 {limit} 的上限。",
    too_large_body_generic: "{name} 超过每个存档的上限。",
    too_large_server_title: "该存档超出你的服务器上限",
    too_large_server_body: "{name}：超过你自己服务器每个存档 {limit} 的上限。",
    too_large_server_body_sized: "{name}：{size} 超过你自己服务器每个存档 {limit} 的上限。",
    too_large_proxy_title: "有东西拒绝了这次上传",
    too_large_proxy_body: "{name} 因过大被拒绝，拒绝的不是 Hoard，而是你服务器前面的某个环节。",
    stuck_title: "云端恢复持续失败",
    stuck_body: "{name}，连续失败：{count} 次。Hoard 会继续重试，频率逐渐降低。",
    update_ready_title: "有一个更新在等待",
    update_ready_body: "Hoard {version} 已下载。打开 Hoard 即可安装，系统会请求权限。",
    backup_all_title: "正在备份全部",
    backup_all_body: [
        "正在检查 1 个游戏。如有改动，会生成新版本。",
        "正在检查 {count} 个游戏。有改动的游戏会生成新版本。",
    ],
    quota_full_title: "你的存储空间已满",
    quota_full_body: "{name} 未上传。请释放空间以继续备份。",
    trimmed_title: "部分备份",
    trimmed_body: [
        "{name}：{count} 个较旧的文件超出套餐上限，未包含在内。",
        "{name}：{count} 个较旧的文件超出套餐上限，未包含在内。",
    ],
    unreadable_title: "部分文件无法读取",
    unreadable_body: [
        "{name}：{count} 个文件未包含在此次备份中。",
        "{name}：{count} 个文件未包含在此次备份中。",
    ],
    unreadable_none_title: "未备份任何内容",
    unreadable_none_body: [
        "{name}：{count} 个文件都无法读取。",
        "{name}：{count} 个文件都无法读取。",
    ],
    blocked_title: "有备份需要你处理",
    blocked_body: "{name}：连续 {count} 次冲突后，Hoard 已停止重试。请打开 Hoard 解决。",
    wrong_folder_title: "没有可备份的内容",
    wrong_folder_body: "{name}：存档文件夹为空，可能选错了文件夹。",
    conflicts_title: "冲突文件已另存",
    conflicts_body: [
        "{name}：应用云端版本前，已将 {count} 个本地文件另外保存。",
        "{name}：应用云端版本前，已将 {count} 个本地文件另外保存。",
    ],
    game_started_title: "游戏已启动",
    game_stopped_title: "游戏已关闭",
    ai_tracked_title: "Ariadne 开始跟踪 {name}",
    ai_tracked_row: "Ariadne 开始跟踪这个游戏",
    ai_tracked_many: "Ariadne 开始跟踪 {count} 个游戏",
    ai_tracked_body: "在 {path} 中找到了存档。",
    ai_untracked_title: "Ariadne 停止跟踪 {name}",
    ai_untracked_row: "Ariadne 停止跟踪这个游戏",
    ai_untracked_many: "Ariadne 停止跟踪 {count} 个游戏",
    ai_untracked_body: "它认为这个文件夹里没有存档。你已有的版本会保留。",
    folder_title: "{name} 的文件夹不见了",
    folder_row: "它的文件夹不见了",
    folder_many: "{count} 个游戏的文件夹不见了",
    folder_body: "原位置：{path}。在它恢复或你选择其他文件夹之前，不会有新的备份。",
    error_unreachable: "无法连接服务器",
    error_timeout: "服务器响应时间过长",
    error_signed_out: "已退出登录，请打开 Hoard 重新登录",
    error_disk_full: "磁盘已满",
    error_permission: "没有文件或其文件夹的访问权限",
    error_storage: "无法连接存放存档的存储服务",
    error_busy: "游戏仍在使用存档",
    error_rate: "连续请求过多，Hoard 稍后会再试",
    error_server: "服务器出现问题",
    error_level: "云端版本来自该游戏的另一个文件夹",
    error_other: "发生意外问题，详情见日志",
};

/// Escribe el aviso.
pub fn render(kind: &Kind, name: &str, lang: Lang) -> Note {
    let s = lang.strings();
    match kind {
        Kind::BackupSaved { version, bytes } => Note {
            title: s.saved_title.to_string(),
            body: fill(
                s.saved_body,
                &[
                    ("name", name),
                    ("version", &version.to_string()),
                    ("size", &bytes_human(*bytes, lang)),
                ],
            ),
        },
        Kind::RestoreDone { version, bytes } => Note {
            title: s.restored_title.to_string(),
            body: fill(
                s.restored_body,
                &[
                    ("name", name),
                    ("version", &version.to_string()),
                    ("size", &bytes_human(*bytes, lang)),
                ],
            ),
        },
        Kind::BackupFailed { error, retrying } => Note {
            title: if *retrying {
                s.failed_retrying_title.to_string()
            } else {
                s.failed_title.to_string()
            },
            body: fill(
                s.failed_body,
                &[("name", name), ("error", plain_error(error, &s))],
            ),
        },
        // Three different things answer 413 and only one of them is a plan, so
        // the sentence follows `kind`, the same split the window makes. It used
        // to key off `limit_bytes == 0`, back when a self-hosted 413 carried no
        // numbers at all; 1.1.3 gave it `limit_bytes`, which silently turned
        // every self-hosted rejection into the Cloud sentence with a `0 B` size
        // (`actual_bytes` is Cloud-only). A self-hoster on their own server was
        // told their save was "over your plan's 1.0 GB per-save limit" when the
        // real answer was `storage.max_snapshot_size_mb` in their config.toml.
        Kind::BackupTooLarge {
            kind,
            limit_bytes,
            actual_bytes,
        } => match kind {
            TooLargeKind::ServerLimit if *limit_bytes > 0 => Note {
                title: s.too_large_server_title.to_string(),
                // The size only goes in when the server actually knew it: the
                // content-addressed path declares the whole version up front. A
                // mid-stream abort only knows how far it got, and printing that
                // as the save's size is a number that looks precise and lies.
                body: if *actual_bytes > 0 {
                    fill(
                        s.too_large_server_body_sized,
                        &[
                            ("name", name),
                            ("size", &bytes_human(*actual_bytes, lang)),
                            ("limit", &bytes_human(*limit_bytes, lang)),
                        ],
                    )
                } else {
                    fill(
                        s.too_large_server_body,
                        &[("name", name), ("limit", &bytes_human(*limit_bytes, lang))],
                    )
                },
            },
            TooLargeKind::Proxy => Note {
                title: s.too_large_proxy_title.to_string(),
                body: fill(s.too_large_proxy_body, &[("name", name)]),
            },
            _ => Note {
                title: s.too_large_title.to_string(),
                body: if *limit_bytes == 0 || *actual_bytes == 0 {
                    fill(s.too_large_body_generic, &[("name", name)])
                } else {
                    fill(
                        s.too_large_body,
                        &[
                            ("name", name),
                            ("size", &bytes_human(*actual_bytes, lang)),
                            ("limit", &bytes_human(*limit_bytes, lang)),
                        ],
                    )
                },
            },
        },
        Kind::RestoreStuck { failures } => Note {
            title: s.stuck_title.to_string(),
            body: fill(
                s.stuck_body,
                &[("name", name), ("count", &failures.to_string())],
            ),
        },
        Kind::QuotaFull => Note {
            title: s.quota_full_title.to_string(),
            body: fill(s.quota_full_body, &[("name", name)]),
        },
        Kind::BackupTrimmed { omitted } => Note {
            title: s.trimmed_title.to_string(),
            body: fill(
                s.trimmed_body[usize::from(*omitted != 1)],
                &[("name", name), ("count", &omitted.to_string())],
            ),
        },
        Kind::FilesUnreadable { count, uploaded } => {
            let (title, body) = if *uploaded {
                (s.unreadable_title, s.unreadable_body)
            } else {
                (s.unreadable_none_title, s.unreadable_none_body)
            };
            Note {
                title: title.to_string(),
                body: fill(
                    body[usize::from(*count != 1)],
                    &[("name", name), ("count", &count.to_string())],
                ),
            }
        }
        Kind::NeedsAttention { conflicts } => Note {
            title: s.blocked_title.to_string(),
            body: fill(
                s.blocked_body,
                &[("name", name), ("count", &conflicts.to_string())],
            ),
        },
        Kind::WrongFolder => Note {
            title: s.wrong_folder_title.to_string(),
            body: fill(s.wrong_folder_body, &[("name", name)]),
        },
        Kind::ConflictsKept { count } => Note {
            title: s.conflicts_title.to_string(),
            body: fill(
                s.conflicts_body[usize::from(*count != 1)],
                &[("name", name), ("count", &count.to_string())],
            ),
        },
        Kind::GameStarted => Note {
            title: s.game_started_title.to_string(),
            body: name.to_string(),
        },
        Kind::GameStopped => Note {
            title: s.game_stopped_title.to_string(),
            body: name.to_string(),
        },
        // No lleva `name`: no habla de una partida, habla de la app.
        Kind::UpdateReady { version } => Note {
            title: s.update_ready_title.to_string(),
            body: fill(s.update_ready_body, &[("version", version)]),
        },
        Kind::BackupAllStarted { count } => Note {
            title: s.backup_all_title.to_string(),
            body: fill(
                s.backup_all_body[usize::from(*count != 1)],
                &[("count", &count.to_string())],
            ),
        },
        Kind::AiTracked { path } => Note {
            title: fill(s.ai_tracked_title, &[("name", name)]),
            body: fill(s.ai_tracked_body, &[("path", &short_path(path))]),
        },
        Kind::AiUntracked { .. } => Note {
            title: fill(s.ai_untracked_title, &[("name", name)]),
            body: s.ai_untracked_body.to_string(),
        },
        Kind::FolderMissing { path } => Note {
            title: fill(s.folder_title, &[("name", name)]),
            body: fill(s.folder_body, &[("path", &short_path(path))]),
        },
        // Several at once: how many, and which.
        Kind::AiTrackedMany { count } => Note {
            title: fill(s.ai_tracked_many, &[("count", &count.to_string())]),
            body: name.to_string(),
        },
        Kind::AiUntrackedMany { count } => Note {
            title: fill(s.ai_untracked_many, &[("count", &count.to_string())]),
            body: name.to_string(),
        },
        Kind::FoldersMissing { count, .. } => Note {
            title: fill(s.folder_many, &[("count", &count.to_string())]),
            body: name.to_string(),
        },
    }
}

/// The same news for the list, which names the game in a column of its own.
pub fn row(kind: &Kind, name: &str, lang: Lang) -> Note {
    let s = lang.strings();
    let note = render(kind, name, lang);
    let title = match kind {
        Kind::AiTracked { .. } => s.ai_tracked_row,
        Kind::AiUntracked { .. } => s.ai_untracked_row,
        Kind::FolderMissing { .. } => s.folder_row,
        Kind::FoldersMissing {
            path: Some(path), ..
        } => {
            return Note {
                title: note.title,
                body: fill(s.folder_body, &[("path", &short_path(path))]),
            }
        }
        _ => {
            return Note {
                title: note.title,
                body: without_name(&note.body, name),
            }
        }
    };
    Note {
        title: title.to_string(),
        body: note.body,
    }
}

/// "Factorio: 2 files were left out" becomes "2 files were left out". A sentence
/// built around the name keeps it.
fn without_name(body: &str, name: &str) -> String {
    let Some(rest) = body.strip_prefix(name) else {
        return body.to_string();
    };
    let said = rest.trim_start();
    // "Factorio · v3": a version, not the start of a sentence.
    if let Some(version) = said.strip_prefix('·') {
        return version.trim_start().to_string();
    }
    let Some(rest) = said.strip_prefix([':', '：', ',', '、']) else {
        return if said.is_empty() {
            String::new()
        } else {
            body.to_string()
        };
    };
    let mut letters = rest.trim_start().chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

type Gist = fn(&Strings) -> &'static str;

/// What each failure looks like in the engine's own words, the surest first: a server's
/// answer can quote a whole page, with any word in it. The window tells them apart by this
/// same table and says the same (`plainError.ts`, whose tests read it from here).
///
/// The `os error` codes are there because Windows words the same failure in the
/// language of the system, and its code for a full disk is not Linux's.
const FAILURES: &[(Gist, &[&str])] = &[
    (|s| s.error_storage, &["can't reach the storage endpoint"]),
    (|s| s.error_level, &["this version was taken from"]),
    (|s| s.error_server, &["server error ("]),
    (|s| s.error_signed_out, &[" 401", "(401", "unauthorized"]),
    (|s| s.error_rate, &[" 429", "(429"]),
    (
        |s| s.error_unreachable,
        &[
            "error sending request",
            "connection refused",
            "dns error",
            // A service that has not reached the server once since it started.
            "/v1/health probe",
            // Linux's 32. Windows's is a file in use.
            "broken pipe",
        ],
    ),
    (|s| s.error_timeout, &["timed out", "timeout"]),
    (
        |s| s.error_disk_full,
        &["no space left", "(os error 28)", "(os error 112)"],
    ),
    (
        |s| s.error_permission,
        &["permission denied", "(os error 13)", "(os error 5)"],
    ),
    (
        |s| s.error_busy,
        &[
            "while it was being uploaded",
            "(os error 32)",
            "(os error 33)",
        ],
    ),
];

/// The engine's errors are written for logs: a URL, a whole context chain, in English. A
/// notification gets the gist, and the full text stays in the service's log.
fn plain_error(error: &str, s: &Strings) -> &'static str {
    let error = error.to_lowercase();
    let known = FAILURES
        .iter()
        .find(|(_, signs)| signs.iter().any(|sign| error.contains(sign)));
    known.map_or(s.error_other, |(say, _)| say(s))
}

/// Sustituye `{clave}` por su valor. Deliberadamente tonto: son plantillas
/// nuestras, no entrada del usuario.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// A size written the way the window writes it (`formatBytes` in
/// `ui/src/lib/utils/format.ts`): one decimal at most, none from 100 of a unit
/// up, the language's own decimal mark, and octets in French.
fn bytes_human(n: u64, lang: Lang) -> String {
    let octet = if lang == Lang::Fr { "o" } else { "B" };
    let mut value = n as f64;
    let mut prefixes = ["", "k", "M", "G", "T"].into_iter().peekable();
    let mut prefix = "";
    while let Some(next) = prefixes.next() {
        prefix = next;
        let places = usize::from(!prefix.is_empty() && value < 100.0);
        // 1048575 bytes round to "1024 kB", which is the next unit's 1.
        let rounded = format!("{value:.places$}").parse().unwrap_or(value);
        if rounded < 1024.0 || prefixes.peek().is_none() {
            value = rounded;
            break;
        }
        value /= 1024.0;
    }
    // A whole number prints without its zero: "3 GB".
    let mut digits = value.to_string();
    if !matches!(lang, Lang::En | Lang::Ja | Lang::Zh) {
        digits = digits.replace('.', ",");
    }
    format!("{digits} {prefix}{octet}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Lang; 8] = [
        Lang::En,
        Lang::Es,
        Lang::De,
        Lang::Fr,
        Lang::It,
        Lang::Ja,
        Lang::Pt,
        Lang::Zh,
    ];

    /// A misspelt slot is not a compile error: it comes out verbatim in the user's
    /// notification ("{nombre}: failed"). This test is the net.
    #[test]
    fn every_language_keeps_its_placeholders() {
        for lang in ALL {
            let s = lang.strings();
            for hole in ["{name}", "{version}", "{size}"] {
                assert!(s.saved_body.contains(hole), "{lang:?} saved_body: {hole}");
                assert!(
                    s.restored_body.contains(hole),
                    "{lang:?} restored_body: {hole}"
                );
            }
            for hole in ["{name}", "{error}"] {
                assert!(s.failed_body.contains(hole), "{lang:?} failed_body: {hole}");
            }
            for hole in ["{name}", "{size}", "{limit}"] {
                assert!(
                    s.too_large_body.contains(hole),
                    "{lang:?} too_large_body: {hole}"
                );
            }
            assert!(s.too_large_body_generic.contains("{name}"));
            for hole in ["{name}", "{limit}"] {
                assert!(
                    s.too_large_server_body.contains(hole),
                    "{lang:?} too_large_server_body: {hole}"
                );
            }
            assert!(s.too_large_proxy_body.contains("{name}"));
            for hole in ["{name}", "{size}", "{limit}"] {
                assert!(
                    s.too_large_server_body_sized.contains(hole),
                    "{lang:?} too_large_server_body_sized: {hole}"
                );
            }
            for hole in ["{name}", "{count}"] {
                assert!(s.stuck_body.contains(hole), "{lang:?} stuck_body: {hole}");
                for body in [
                    s.trimmed_body[1],
                    s.unreadable_body[1],
                    s.unreadable_none_body[1],
                    s.blocked_body,
                    s.conflicts_body[1],
                ] {
                    assert!(body.contains(hole), "{lang:?} {body}: {hole}");
                }
            }
            assert!(s.quota_full_body.contains("{name}"));
            assert!(s.wrong_folder_body.contains("{name}"));
        }
    }

    /// No empty sentences: a notification with no title is invisible in GNOME.
    #[test]
    fn nothing_renders_empty_and_nothing_leaks_a_hole() {
        let kinds = [
            Kind::BackupSaved {
                version: 3,
                bytes: 5 * 1024 * 1024,
            },
            Kind::RestoreDone {
                version: 4,
                bytes: 5 * 1024 * 1024,
            },
            Kind::BackupFailed {
                error: "boom".into(),
                retrying: true,
            },
            Kind::BackupFailed {
                error: "boom".into(),
                retrying: false,
            },
            Kind::BackupTooLarge {
                kind: TooLargeKind::PlanCap,
                limit_bytes: 1024,
                actual_bytes: 4096,
            },
            Kind::BackupTooLarge {
                kind: TooLargeKind::PlanCap,
                limit_bytes: 0,
                actual_bytes: 0,
            },
            Kind::BackupTooLarge {
                kind: TooLargeKind::ServerLimit,
                limit_bytes: 1024 * 1024 * 1024,
                actual_bytes: 0,
            },
            Kind::BackupTooLarge {
                kind: TooLargeKind::ServerLimit,
                limit_bytes: 1024 * 1024 * 1024,
                actual_bytes: 3_827_416_709,
            },
            Kind::BackupTooLarge {
                kind: TooLargeKind::Proxy,
                limit_bytes: 0,
                actual_bytes: 0,
            },
            Kind::RestoreStuck { failures: 3 },
            Kind::QuotaFull,
            Kind::BackupTrimmed { omitted: 2 },
            Kind::FilesUnreadable {
                count: 2,
                uploaded: true,
            },
            Kind::FilesUnreadable {
                count: 2,
                uploaded: false,
            },
            Kind::NeedsAttention { conflicts: 5 },
            Kind::WrongFolder,
            Kind::ConflictsKept { count: 2 },
            Kind::GameStarted,
            Kind::GameStopped,
        ];
        for lang in ALL {
            for kind in &kinds {
                let note = render(kind, "Factorio", lang);
                assert!(!note.title.trim().is_empty(), "{lang:?} {kind:?}");
                assert!(!note.body.trim().is_empty(), "{lang:?} {kind:?}");
                assert!(!note.body.contains('{'), "unfilled hole: {}", note.body);
                assert!(note.body.contains("Factorio"), "{lang:?} {kind:?}");
            }
        }
    }

    /// The notification names the game in its title, the list never does, and both
    /// say where the folder was.
    #[test]
    fn what_happens_to_a_folder_reads_in_both_places() {
        let folder = std::path::PathBuf::from("/data/saves/factorio");
        let shown = short_path(&folder);
        let one = [
            Kind::AiTracked {
                path: folder.clone(),
            },
            Kind::AiUntracked {
                path: folder.clone(),
            },
            Kind::FolderMissing {
                path: folder.clone(),
            },
        ];
        for lang in ALL {
            for kind in &one {
                let note = render(kind, "Factorio", lang);
                let listed = row(kind, "Factorio", lang);
                assert!(note.title.contains("Factorio"), "{lang:?} {}", note.title);
                assert!(
                    !listed.title.contains("Factorio"),
                    "{lang:?} {}",
                    listed.title
                );
                assert_eq!(note.body, listed.body);
                let says_where = !matches!(kind, Kind::AiUntracked { .. });
                assert_eq!(note.body.contains(&shown), says_where);
                for text in [note.title, note.body, listed.title] {
                    assert!(!text.is_empty() && !text.contains('{'), "{lang:?} {text}");
                }
            }
            for kind in [
                Kind::AiTrackedMany { count: 12 },
                Kind::AiUntrackedMany { count: 12 },
                Kind::FoldersMissing {
                    count: 12,
                    path: None,
                },
            ] {
                let note = render(&kind, "Factorio, Hades…", lang);
                assert!(note.title.contains("12"), "{lang:?} {}", note.title);
                assert_eq!(note.body, "Factorio, Hades…");
            }
            let shared = Kind::FoldersMissing {
                count: 12,
                path: Some(folder.clone()),
            };
            assert!(row(&shared, "Factorio, Hades…", lang).body.contains(&shown));
        }
    }

    #[test]
    fn the_list_does_not_repeat_the_name() {
        assert_eq!(
            without_name("Factorio: the disk is full", "Factorio"),
            "The disk is full"
        );
        assert_eq!(
            without_name("Factorio · v3 (5 MB)", "Factorio"),
            "v3 (5 MB)"
        );
        assert_eq!(without_name("Factorio", "Factorio"), "");
        assert_eq!(
            without_name("Factorio wasn't uploaded.", "Factorio"),
            "Factorio wasn't uploaded."
        );
        assert_eq!(
            without_name("Factorio 2: full", "Factorio"),
            "Factorio 2: full"
        );
        for lang in ALL {
            let listed = row(&Kind::WrongFolder, "Factorio", lang);
            assert!(
                !listed.body.contains("Factorio"),
                "{lang:?} {}",
                listed.body
            );
        }
    }

    /// Nobody can act on a URL and a context chain in a toast on a handheld.
    #[test]
    fn a_failure_says_the_gist_not_the_log_line() {
        let refused = "cas init: error sending request for url \
                       (http://10.0.2.2:12431/v1/saves/7a4a6dbb/cas/init): client error (Connect)";
        for lang in ALL {
            let s = lang.strings();
            let note = render(
                &Kind::BackupFailed {
                    error: refused.into(),
                    retrying: false,
                },
                "Factorio",
                lang,
            );
            assert!(!note.body.contains("http"), "{lang:?}: {}", note.body);
            assert!(note.body.contains(s.error_unreachable), "{}", note.body);
        }
        let s = Lang::En.strings();
        for (error, gist) in [
            ("the /v1/health probe hasn't succeeded", s.error_unreachable),
            ("operation timed out", s.error_timeout),
            ("server said 401", s.error_signed_out),
            (
                "write: No space left on device (os error 28)",
                s.error_disk_full,
            ),
            ("write failed (os error 112)", s.error_disk_full),
            ("open: Permission denied (os error 13)", s.error_permission),
            ("open failed (os error 5)", s.error_permission),
        ] {
            assert_eq!(plain_error(error, &s), gist, "{error}");
        }
        // Another code that only starts the same is not the same failure.
        assert_eq!(plain_error("(os error 53)", &s), s.error_other);
    }

    /// The ones people really got in English (client logs, Dec 2026), and one nobody has
    /// a sentence for.
    #[test]
    fn no_failure_is_said_in_the_engines_words() {
        for lang in ALL {
            let s = lang.strings();
            for (error, gist) in [
                (
                    "cas: can't reach the storage endpoint (eu.example): connection timed out",
                    s.error_storage,
                ),
                (
                    "cloud cas init: server error (502): <!DOCTYPE html> gateway timeout",
                    s.error_server,
                ),
                (
                    "cloud cas init: authentication failed: token rejected by server (401)",
                    s.error_signed_out,
                ),
                (
                    "rate limited (429, requests): retry after 30s",
                    s.error_rate,
                ),
                (
                    "a.sav changed while it was being uploaded (shrank from 9 to 4 bytes).",
                    s.error_busy,
                ),
                ("open a.sav (os error 32)", s.error_busy),
                ("send: Broken pipe (os error 32)", s.error_unreachable),
                (
                    "this version was taken from C:\\Users\\x, which holds the save",
                    s.error_level,
                ),
                ("blob 3f was declared as 9 bytes", s.error_other),
            ] {
                assert_eq!(plain_error(error, &s), gist, "{lang:?} {error}");
            }
        }
    }

    #[test]
    fn one_file_is_not_several() {
        let said = |count| {
            let kind = Kind::FilesUnreadable {
                count,
                uploaded: true,
            };
            render(&kind, "Factorio", Lang::Es).body
        };
        assert_eq!(
            said(1),
            "Factorio: 1 archivo se ha quedado fuera de esta copia."
        );
        assert_eq!(
            said(2),
            "Factorio: 2 archivos se han quedado fuera de esta copia."
        );
    }

    /// A 413 from the user's own server must not mention a plan and must not
    /// print a size. Both happened in 1.1.3: the arm keyed off `limit_bytes`,
    /// which self-hosted started sending, so the notification read
    /// "0 B is over your plan's 1.0 GB per-save limit" to someone who had never
    /// signed in to Cloud.
    #[test]
    fn a_self_hosted_rejection_names_the_server_not_a_plan() {
        let note = render(
            &Kind::BackupTooLarge {
                kind: TooLargeKind::ServerLimit,
                limit_bytes: 1024 * 1024 * 1024,
                actual_bytes: 0,
            },
            "Factorio",
            Lang::En,
        );
        assert!(note.body.contains("1 GB"), "{}", note.body);
        assert!(!note.body.contains("0 B"), "{}", note.body);
        for lang in ALL {
            let note = render(
                &Kind::BackupTooLarge {
                    kind: TooLargeKind::ServerLimit,
                    limit_bytes: 1024 * 1024 * 1024,
                    actual_bytes: 0,
                },
                "Factorio",
                lang,
            );
            assert!(!note.body.contains("0 B"), "{lang:?}: {}", note.body);
        }
    }

    /// It names no game, so the check above (which wants "Factorio" in every body)
    /// cannot hold it.
    #[test]
    fn back_up_everything_says_how_many_in_every_language() {
        for lang in ALL {
            let one = render(&Kind::BackupAllStarted { count: 1 }, "", lang);
            let many = render(&Kind::BackupAllStarted { count: 12 }, "", lang);
            for note in [&one, &many] {
                assert!(!note.title.trim().is_empty(), "{lang:?}");
                assert!(!note.body.contains('{'), "unfilled hole: {}", note.body);
            }
            assert!(one.body.contains('1'), "{lang:?}: {}", one.body);
            assert!(many.body.contains("12"), "{lang:?}: {}", many.body);
        }
    }

    #[test]
    fn the_users_choice_beats_the_environment() {
        assert_eq!(Lang::for_user(Some("es-ES")), Lang::Es);
        assert_eq!(Lang::for_user(Some("ja")), Lang::Ja);
        // Un idioma que la app no tiene no puede dejar el aviso en blanco.
        assert_eq!(Lang::for_user(Some("eu")), Lang::for_user(None));
    }

    #[test]
    fn locale_tags_are_parsed_the_way_the_environment_writes_them() {
        assert_eq!(Lang::parse("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(Lang::parse("pt-BR"), Some(Lang::Pt));
        assert_eq!(Lang::parse("C"), None);
        assert_eq!(Lang::parse(""), None);
    }

    #[test]
    fn sizes_read_like_the_ui() {
        assert_eq!(bytes_human(512, Lang::En), "512 B");
        assert_eq!(bytes_human(2048, Lang::En), "2 kB");
        assert_eq!(bytes_human(1_048_575, Lang::En), "1 MB");
        assert_eq!(bytes_human(5 * 1024 * 1024, Lang::En), "5 MB");
        assert_eq!(bytes_human(3 * 1024 * 1024 * 1024, Lang::En), "3 GB");
        assert_eq!(bytes_human(3_827_416_709, Lang::En), "3.6 GB");
        assert_eq!(bytes_human(3_827_416_709, Lang::Es), "3,6 GB");
        assert_eq!(bytes_human(3_827_416_709, Lang::Fr), "3,6 Go");
    }

    #[test]
    fn a_retrying_failure_says_so() {
        let retry = render(
            &Kind::BackupFailed {
                error: "no".into(),
                retrying: true,
            },
            "Factorio",
            Lang::Es,
        );
        let final_ = render(
            &Kind::BackupFailed {
                error: "no".into(),
                retrying: false,
            },
            "Factorio",
            Lang::Es,
        );
        assert_ne!(retry.title, final_.title);
    }
}
