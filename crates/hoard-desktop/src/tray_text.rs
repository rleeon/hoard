//! The tray's words, in the app's eight languages.
//!
//! The tray is drawn from Rust before there is any window to ask (a silent start
//! never makes one), so it cannot borrow the UI's JSON. It speaks the language
//! hoardd's notices speak, by the same rule: what the user picked in Settings, else
//! the OS's. Until November 2026 it was English only.

use hoardd::notify::text::Lang;

use crate::tray::TrayState;

pub struct TrayText {
    pub show: &'static str,
    pub backup_all: &'static str,
    pub settings: &'static str,
    pub sign_out: &'static str,
    pub quit: &'static str,
    /// Linux only, and only on the NVIDIA GPU path (`graphics::gpu_path`).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub safe_graphics: &'static str,
    idle: &'static str,
    running: &'static str,
    uploading: &'static str,
    ok: &'static str,
    error: &'static str,
    offline: &'static str,
}

impl TrayText {
    /// The hover text. Most trays cut it short, so it stays a few words.
    pub fn tooltip(&self, state: TrayState) -> &'static str {
        match state {
            TrayState::Idle => self.idle,
            TrayState::Running => self.running,
            TrayState::Uploading => self.uploading,
            TrayState::Ok => self.ok,
            TrayState::Error => self.error,
            TrayState::Offline => self.offline,
        }
    }
}

/// The language the tray should speak right now.
pub fn current_lang() -> Lang {
    let picked = hoard_agent::prefs::Prefs::load_default()
        .ok()
        .and_then(|(prefs, _)| prefs.language);
    Lang::for_user(picked.as_deref())
}

pub fn for_lang(lang: Lang) -> &'static TrayText {
    match lang {
        Lang::En => &EN,
        Lang::Es => &ES,
        Lang::De => &DE,
        Lang::Fr => &FR,
        Lang::It => &IT,
        Lang::Ja => &JA,
        Lang::Pt => &PT,
        Lang::Zh => &ZH,
    }
}

const EN: TrayText = TrayText {
    show: "Show Hoard",
    backup_all: "Back up everything now",
    settings: "Settings…",
    sign_out: "Sign out",
    quit: "Quit Hoard",
    safe_graphics: "Restart with safe graphics",
    idle: "Hoard — watching",
    running: "Hoard — game running",
    uploading: "Hoard — backing up",
    ok: "Hoard — backup complete",
    error: "Hoard — backup failed",
    offline: "Hoard — agent offline",
};

const ES: TrayText = TrayText {
    show: "Mostrar Hoard",
    backup_all: "Copiar todo ahora",
    settings: "Ajustes…",
    sign_out: "Cerrar sesión",
    quit: "Salir de Hoard",
    safe_graphics: "Reiniciar con gráficos seguros",
    idle: "Hoard — vigilando",
    running: "Hoard — juego en marcha",
    uploading: "Hoard — copiando",
    ok: "Hoard — copia completada",
    error: "Hoard — la copia falló",
    offline: "Hoard — servicio desconectado",
};

const DE: TrayText = TrayText {
    show: "Hoard anzeigen",
    backup_all: "Jetzt alles sichern",
    settings: "Einstellungen…",
    sign_out: "Abmelden",
    quit: "Hoard beenden",
    safe_graphics: "Mit sicherer Grafik neu starten",
    idle: "Hoard — überwacht",
    running: "Hoard — Spiel läuft",
    uploading: "Hoard — sichert",
    ok: "Hoard — Sicherung fertig",
    error: "Hoard — Sicherung fehlgeschlagen",
    offline: "Hoard — Dienst offline",
};

const FR: TrayText = TrayText {
    show: "Afficher Hoard",
    backup_all: "Tout sauvegarder maintenant",
    settings: "Paramètres…",
    sign_out: "Se déconnecter",
    quit: "Quitter Hoard",
    safe_graphics: "Redémarrer en mode graphique sûr",
    idle: "Hoard — en veille",
    running: "Hoard — jeu en cours",
    uploading: "Hoard — sauvegarde en cours",
    ok: "Hoard — sauvegarde terminée",
    error: "Hoard — échec de la sauvegarde",
    offline: "Hoard — service hors ligne",
};

const IT: TrayText = TrayText {
    show: "Mostra Hoard",
    backup_all: "Backup di tutto ora",
    settings: "Impostazioni…",
    sign_out: "Esci",
    quit: "Chiudi Hoard",
    safe_graphics: "Riavvia con grafica sicura",
    idle: "Hoard — in ascolto",
    running: "Hoard — gioco in corso",
    uploading: "Hoard — backup in corso",
    ok: "Hoard — backup completato",
    error: "Hoard — backup non riuscito",
    offline: "Hoard — servizio offline",
};

const JA: TrayText = TrayText {
    show: "Hoard を表示",
    backup_all: "今すぐすべてバックアップ",
    settings: "設定…",
    sign_out: "サインアウト",
    quit: "Hoard を終了",
    safe_graphics: "安全なグラフィックで再起動",
    idle: "Hoard — 監視中",
    running: "Hoard — ゲーム実行中",
    uploading: "Hoard — バックアップ中",
    ok: "Hoard — バックアップ完了",
    error: "Hoard — バックアップ失敗",
    offline: "Hoard — サービス停止中",
};

const PT: TrayText = TrayText {
    show: "Mostrar o Hoard",
    backup_all: "Copiar tudo agora",
    settings: "Definições…",
    sign_out: "Sair",
    quit: "Fechar o Hoard",
    safe_graphics: "Reiniciar com gráficos seguros",
    idle: "Hoard — a vigiar",
    running: "Hoard — jogo a correr",
    uploading: "Hoard — a copiar",
    ok: "Hoard — cópia concluída",
    error: "Hoard — a cópia falhou",
    offline: "Hoard — serviço desligado",
};

const ZH: TrayText = TrayText {
    show: "显示 Hoard",
    backup_all: "立即备份全部",
    settings: "设置…",
    sign_out: "退出登录",
    quit: "退出 Hoard",
    safe_graphics: "以安全图形模式重启",
    idle: "Hoard — 监视中",
    running: "Hoard — 游戏运行中",
    uploading: "Hoard — 正在备份",
    ok: "Hoard — 备份完成",
    error: "Hoard — 备份失败",
    offline: "Hoard — 服务离线",
};
