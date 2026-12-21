//! Native Windows command system.
//!
//! Natural, deterministic phrases in English, Italian and German map to a
//! fixed allowlist of typed Rust commands. No AI model, no shell interpreter
//! and no user text ever reaches cmd.exe or PowerShell. Shutdown, restart,
//! sleep and emptying the Recycle Bin always require explicit confirmation,
//! checked again here on the backend before anything runs.

mod sys;

use serde::{Deserialize, Serialize};

use crate::smart::SmartResult;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommandArgs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CommandPayload {
    /// Stable command id from the allowlist (for example `shutdown`).
    pub id: String,
    #[serde(default)]
    pub args: CommandArgs,
    /// Icon family hint for the interface: power, restart, lock, moon, trash,
    /// volume, settings, window, info, battery, memory, disk, cpu.
    pub icon: String,
    pub requires_confirmation: bool,
    /// "info" (read-only, Enter copies the value), "normal" or "dangerous".
    pub severity: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandOutcome {
    pub ok: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParseError {
    VolumeRange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Cmd {
    Shutdown,
    Restart,
    Lock,
    Sleep,
    EmptyRecycleBin,
    VolumeSet(u8),
    VolumeMute,
    VolumeUnmute,
    VolumeUp,
    VolumeDown,
    VolumeInfo,
    OpenSettings(&'static str),
    TaskManager,
    SystemInfo,
    Battery,
    Memory,
    DiskSpace,
    CpuUsage,
}

fn normalize_lang(lang: &str) -> &'static str {
    match lang.trim().to_lowercase().as_str() {
        "it" => "it",
        "de" => "de",
        _ => "en",
    }
}

fn t(lang: &str, en: &str, it: &str, de: &str) -> String {
    match lang {
        "it" => it.to_string(),
        "de" => de.to_string(),
        _ => en.to_string(),
    }
}

fn normalize_query(query: &str) -> String {
    let lowered = query.trim().to_lowercase();
    let joined = lowered.split_whitespace().collect::<Vec<_>>().join(" ");
    joined
        .trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | ';' | ','))
        .trim()
        .to_string()
}

fn any_phrase(norm: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| *phrase == norm)
}

const SHUTDOWN: &[&str] = &[
    "shutdown",
    "shut down",
    "shut down computer",
    "shut down the computer",
    "turn off computer",
    "turn off the computer",
    "power off",
    "power off computer",
    "spegni computer",
    "spegni il computer",
    "spegni pc",
    "spegni il pc",
    "arresta il sistema",
    "arresta sistema",
    "herunterfahren",
    "computer herunterfahren",
    "pc herunterfahren",
    "rechner herunterfahren",
];

const RESTART: &[&str] = &[
    "restart",
    "restart computer",
    "restart the computer",
    "reboot",
    "reboot computer",
    "riavvia",
    "riavvia computer",
    "riavvia il computer",
    "riavvia pc",
    "riavvia il pc",
    "neustarten",
    "neu starten",
    "computer neu starten",
    "pc neu starten",
    "neustart",
];

const LOCK: &[&str] = &[
    "lock",
    "lock screen",
    "lock computer",
    "lock the computer",
    "lock pc",
    "blocca schermo",
    "blocca lo schermo",
    "blocca computer",
    "blocca il computer",
    "blocca sessione",
    "bildschirm sperren",
    "sperren",
    "pc sperren",
    "computer sperren",
];

const SLEEP: &[&str] = &[
    "sleep",
    "sleep computer",
    "sleep the computer",
    "sleep mode",
    "sospendi",
    "sospendi computer",
    "sospendi il computer",
    "sospensione",
    "standby",
    "computer in standby",
    "ruhezustand",
    "schlafmodus",
];

const EMPTY_RECYCLE: &[&str] = &[
    "empty recycle bin",
    "empty the recycle bin",
    "clear recycle bin",
    "clear the recycle bin",
    "svuota cestino",
    "svuota il cestino",
    "svuota cestino di sistema",
    "papierkorb leeren",
    "den papierkorb leeren",
];

const VOLUME_MUTE: &[&str] = &[
    "mute",
    "mute volume",
    "mute audio",
    "muta",
    "muta audio",
    "silenzia",
    "disattiva audio",
    "stummschalten",
    "stumm",
    "stumm schalten",
    "ton aus",
];

const VOLUME_UNMUTE: &[&str] = &[
    "unmute",
    "unmute volume",
    "unmute audio",
    "unmuta",
    "riattiva audio",
    "togli muto",
    "stummschaltung aufheben",
    "ton an",
    "laut an",
    "stumm aus",
];

const VOLUME_UP: &[&str] = &[
    "volume up",
    "turn volume up",
    "increase volume",
    "raise volume",
    "alza volume",
    "alza il volume",
    "aumenta volume",
    "lautstärke erhöhen",
    "lautstärke hoch",
    "lauter",
];

const VOLUME_DOWN: &[&str] = &[
    "volume down",
    "turn volume down",
    "decrease volume",
    "lower volume",
    "abbassa volume",
    "abbassa il volume",
    "diminuisci volume",
    "lautstärke verringern",
    "lautstärke runter",
    "leiser",
];

const VOLUME_INFO: &[&str] = &[
    "volume",
    "audio volume",
    "volume level",
    "livello volume",
    "lautstärke",
    "lautstarke",
    "lautstaerke",
    "aktuelle lautstärke",
];

const TASK_MANAGER: &[&str] = &[
    "task manager",
    "open task manager",
    "gestione attività",
    "gestione attivita",
    "apri gestione attività",
    "task-manager",
    "taskmanager",
    "aufgabenmanager",
    "aufgaben-manager",
];

const SYSTEM_INFO: &[&str] = &[
    "system info",
    "system information",
    "systeminfo",
    "pc info",
    "computer info",
    "about this pc",
    "about my pc",
    "info sistema",
    "informazioni sistema",
    "informazioni sul sistema",
    "informazioni pc",
    "info pc",
    "systeminformationen",
    "system informationen",
    "pc informationen",
    "über diesen pc",
];

const BATTERY: &[&str] = &[
    "battery",
    "battery status",
    "battery level",
    "batteria",
    "stato batteria",
    "livello batteria",
    "akku",
    "batterie",
    "akkustatus",
    "batteriestand",
    "akkustand",
    "batterie status",
];

const MEMORY: &[&str] = &[
    "memory",
    "memory usage",
    "ram",
    "ram usage",
    "memoria",
    "memoria ram",
    "utilizzo memoria",
    "uso memoria",
    "arbeitsspeicher",
    "arbeitsspeicher auslastung",
    "speichernutzung",
    "ram auslastung",
];

const DISK_SPACE: &[&str] = &[
    "disk space",
    "available disk space",
    "free disk space",
    "storage space",
    "free space",
    "spazio disponibile",
    "spazio libero",
    "spazio disco",
    "spazio su disco",
    "festplattenspeicher",
    "freier speicherplatz",
    "verfügbarer speicherplatz",
    "speicherplatz",
];

const CPU_USAGE: &[&str] = &[
    "cpu",
    "cpu usage",
    "cpu load",
    "processor usage",
    "processor load",
    "utilizzo cpu",
    "uso cpu",
    "carico cpu",
    "cpu auslastung",
    "prozessorauslastung",
    "prozessor auslastung",
];

const SETTINGS_TARGETS: &[(&str, &[&str])] = &[
    (
        "wifi",
        &[
            "wifi",
            "wifi settings",
            "wi-fi",
            "wi-fi settings",
            "wi fi settings",
            "open wifi settings",
            "impostazioni wifi",
            "impostazioni wi-fi",
            "wlan",
            "wlan-einstellungen",
            "wlan einstellungen",
        ],
    ),
    (
        "bluetooth",
        &[
            "bluetooth",
            "bluetooth settings",
            "open bluetooth settings",
            "impostazioni bluetooth",
            "bluetooth-einstellungen",
        ],
    ),
    (
        "network",
        &[
            "network",
            "network settings",
            "network & internet",
            "network and internet",
            "internet settings",
            "impostazioni rete",
            "impostazioni di rete",
            "netzwerk",
            "netzwerkeinstellungen",
            "netzwerk einstellungen",
        ],
    ),
    (
        "display",
        &[
            "display",
            "display settings",
            "screen settings",
            "screen resolution",
            "resolution",
            "impostazioni schermo",
            "impostazioni display",
            "risoluzione schermo",
            "anzeige",
            "anzeigeeinstellungen",
            "anzeige einstellungen",
            "auflösung",
        ],
    ),
    (
        "sound",
        &[
            "sound",
            "sound settings",
            "audio",
            "audio settings",
            "impostazioni audio",
            "impostazioni suono",
            "suono",
            "soundeinstellungen",
            "klang einstellungen",
            "audio-einstellungen",
        ],
    ),
    (
        "installed_apps",
        &[
            "installed applications",
            "installed apps",
            "installed programs",
            "apps settings",
            "app installate",
            "applicazioni installate",
            "programmi installati",
            "app e funzionalità",
            "installierte apps",
            "installierte anwendungen",
            "installierte programme",
        ],
    ),
];

fn settings_uri(target: &str) -> Option<&'static str> {
    match target {
        "wifi" => Some("ms-settings:network-wifi"),
        "bluetooth" => Some("ms-settings:bluetooth"),
        "network" => Some("ms-settings:network-status"),
        "display" => Some("ms-settings:display"),
        "sound" => Some("ms-settings:sound"),
        "installed_apps" => Some("ms-settings:appsfeatures"),
        _ => None,
    }
}

/// Parse "volume 50", "set volume to 50%", "lautstärke 50" and similar.
fn parse_volume_set(norm: &str) -> Option<Result<Cmd, ParseError>> {
    let mut tokens: Vec<&str> = norm.split_whitespace().collect();
    if let Some(first) = tokens.first().copied() {
        if matches!(
            first,
            "set" | "change" | "imposta" | "impostare" | "stelle" | "einstellen" | "ändere" | "aendere"
        ) {
            tokens.remove(0);
        }
    }
    if tokens.len() < 2 {
        return None;
    }
    if !matches!(
        tokens[0],
        "volume" | "lautstärke" | "lautstarke" | "lautstaerke"
    ) {
        return None;
    }
    let mut rest = &tokens[1..];
    if let Some(first) = rest.first().copied() {
        if matches!(first, "to" | "a" | "ad" | "al" | "auf" | "at" | "su") {
            rest = &rest[1..];
        }
    }
    if rest.len() != 1 {
        return None;
    }
    let raw = rest[0].trim_end_matches('%');
    if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    match raw.parse::<u32>() {
        Ok(value) if value <= 100 => Some(Ok(Cmd::VolumeSet(value as u8))),
        _ => Some(Err(ParseError::VolumeRange)),
    }
}

fn parse(norm: &str) -> Option<Result<Cmd, ParseError>> {
    if let Some(volume) = parse_volume_set(norm) {
        return Some(volume);
    }
    let cmd = if any_phrase(norm, VOLUME_MUTE) {
        Cmd::VolumeMute
    } else if any_phrase(norm, VOLUME_UNMUTE) {
        Cmd::VolumeUnmute
    } else if any_phrase(norm, VOLUME_UP) {
        Cmd::VolumeUp
    } else if any_phrase(norm, VOLUME_DOWN) {
        Cmd::VolumeDown
    } else {
        let mut settings: Option<Cmd> = None;
        for (target, phrases) in SETTINGS_TARGETS {
            if any_phrase(norm, phrases) {
                settings = Some(Cmd::OpenSettings(target));
                break;
            }
        }
        if let Some(cmd) = settings {
            cmd
        } else if any_phrase(norm, SHUTDOWN) {
            Cmd::Shutdown
        } else if any_phrase(norm, RESTART) {
            Cmd::Restart
        } else if any_phrase(norm, LOCK) {
            Cmd::Lock
        } else if any_phrase(norm, SLEEP) {
            Cmd::Sleep
        } else if any_phrase(norm, EMPTY_RECYCLE) {
            Cmd::EmptyRecycleBin
        } else if any_phrase(norm, VOLUME_INFO) {
            Cmd::VolumeInfo
        } else if any_phrase(norm, TASK_MANAGER) {
            Cmd::TaskManager
        } else if any_phrase(norm, SYSTEM_INFO) {
            Cmd::SystemInfo
        } else if any_phrase(norm, BATTERY) {
            Cmd::Battery
        } else if any_phrase(norm, MEMORY) {
            Cmd::Memory
        } else if any_phrase(norm, DISK_SPACE) {
            Cmd::DiskSpace
        } else if any_phrase(norm, CPU_USAGE) {
            Cmd::CpuUsage
        } else {
            return None;
        }
    };
    Some(Ok(cmd))
}

// ------------------------------------------------------------- metadata ----

fn settings_name(target: &str, lang: &str) -> String {
    match target {
        "wifi" => t(lang, "Wi-Fi settings", "Impostazioni Wi-Fi", "WLAN-Einstellungen"),
        "bluetooth" => t(
            lang,
            "Bluetooth settings",
            "Impostazioni Bluetooth",
            "Bluetooth-Einstellungen",
        ),
        "network" => t(
            lang,
            "Network settings",
            "Impostazioni di rete",
            "Netzwerkeinstellungen",
        ),
        "display" => t(
            lang,
            "Display settings",
            "Impostazioni schermo",
            "Anzeigeeinstellungen",
        ),
        "sound" => t(
            lang,
            "Sound settings",
            "Impostazioni audio",
            "Soundeinstellungen",
        ),
        "installed_apps" => t(
            lang,
            "Installed applications",
            "Applicazioni installate",
            "Installierte Apps",
        ),
        _ => String::new(),
    }
}

struct CommandMeta {
    id: &'static str,
    icon: &'static str,
    title: String,
    description: String,
    requires_confirmation: bool,
    severity: &'static str,
    args: CommandArgs,
    is_info: bool,
}

fn meta_for(cmd: &Cmd, lang: &str) -> CommandMeta {
    let simple = |id, icon, title: String, description: String| CommandMeta {
        id,
        icon,
        title,
        description,
        requires_confirmation: false,
        severity: "normal",
        args: CommandArgs::default(),
        is_info: false,
    };
    let dangerous = |id, icon, title: String, description: String| CommandMeta {
        id,
        icon,
        title,
        description,
        requires_confirmation: true,
        severity: "dangerous",
        args: CommandArgs::default(),
        is_info: false,
    };
    match cmd {
        Cmd::Shutdown => dangerous(
            "shutdown",
            "power",
            t(lang, "Shut down the computer", "Spegni il computer", "Computer herunterfahren"),
            t(
                lang,
                "Closes all applications and turns off this PC.",
                "Chiude tutte le applicazioni e spegne il PC.",
                "Schließt alle Apps und schaltet den PC aus.",
            ),
        ),
        Cmd::Restart => dangerous(
            "restart",
            "restart",
            t(lang, "Restart the computer", "Riavvia il computer", "Computer neu starten"),
            t(
                lang,
                "Closes all applications and restarts this PC.",
                "Chiude tutte le applicazioni e riavvia il PC.",
                "Schließt alle Apps und startet den PC neu.",
            ),
        ),
        Cmd::Lock => simple(
            "lock",
            "lock",
            t(lang, "Lock the screen", "Blocca lo schermo", "Bildschirm sperren"),
            t(
                lang,
                "Locks your Windows session. You can sign back in at any time.",
                "Blocca la sessione di Windows. Puoi accedere di nuovo in qualsiasi momento.",
                "Sperrt deine Windows-Sitzung. Du kannst dich jederzeit wieder anmelden.",
            ),
        ),
        Cmd::Sleep => dangerous(
            "sleep",
            "moon",
            t(
                lang,
                "Put the computer to sleep",
                "Sospendi il computer",
                "Computer in den Standby versetzen",
            ),
            t(
                lang,
                "Pauses the PC and saves power. Open apps stay open.",
                "Sospende il PC e riduce i consumi. Le app restano aperte.",
                "Versetzt den PC in den Energiesparmodus. Apps bleiben geöffnet.",
            ),
        ),
        Cmd::EmptyRecycleBin => dangerous(
            "empty_recycle_bin",
            "trash",
            t(lang, "Empty the Recycle Bin", "Svuota il cestino", "Papierkorb leeren"),
            t(
                lang,
                "Permanently deletes every item in the Recycle Bin.",
                "Elimina definitivamente tutti gli elementi nel cestino.",
                "Löscht alle Elemente im Papierkorb endgültig.",
            ),
        ),
        Cmd::VolumeSet(level) => CommandMeta {
            id: "volume_set",
            icon: "volume",
            title: t(
                lang,
                &format!("Set volume to {level}%"),
                &format!("Imposta il volume al {level}%"),
                &format!("Lautstärke auf {level}% setzen"),
            ),
            description: t(
                lang,
                "Changes the default output volume.",
                "Modifica il volume di uscita predefinito.",
                "Ändert die Standard-Lautstärke der Ausgabe.",
            ),
            requires_confirmation: false,
            severity: "normal",
            args: CommandArgs {
                level: Some(*level),
                target: None,
            },
            is_info: false,
        },
        Cmd::VolumeMute => simple(
            "volume_mute",
            "volume",
            t(lang, "Mute audio", "Disattiva l'audio", "Audio stummschalten"),
            t(
                lang,
                "Mutes the default output device.",
                "Disattiva il dispositivo di uscita predefinito.",
                "Schaltet das Standard-Ausgabegerät stumm.",
            ),
        ),
        Cmd::VolumeUnmute => simple(
            "volume_unmute",
            "volume",
            t(lang, "Unmute audio", "Riattiva l'audio", "Stummschaltung aufheben"),
            t(
                lang,
                "Restores sound on the default output device.",
                "Riattiva l'audio sul dispositivo di uscita predefinito.",
                "Hebt die Stummschaltung des Standard-Ausgabegeräts auf.",
            ),
        ),
        Cmd::VolumeUp => simple(
            "volume_up",
            "volume",
            t(lang, "Turn volume up", "Alza il volume", "Lautstärke erhöhen"),
            t(
                lang,
                "Raises the volume by 5%.",
                "Aumenta il volume del 5%.",
                "Erhöht die Lautstärke um 5 %.",
            ),
        ),
        Cmd::VolumeDown => simple(
            "volume_down",
            "volume",
            t(lang, "Turn volume down", "Abbassa il volume", "Lautstärke verringern"),
            t(
                lang,
                "Lowers the volume by 5%.",
                "Riduce il volume del 5%.",
                "Verringert die Lautstärke um 5 %.",
            ),
        ),
        Cmd::VolumeInfo => CommandMeta {
            is_info: true,
            severity: "info",
            ..simple(
                "volume",
                "volume",
                t(lang, "Volume level", "Livello del volume", "Lautstärke"),
                t(
                    lang,
                    "Shows the current output volume and mute state.",
                    "Mostra il volume di uscita attuale e lo stato di disattivazione.",
                    "Zeigt die aktuelle Ausgabelautstärke und den Stummstatus.",
                ),
            )
        },
        Cmd::OpenSettings(target) => CommandMeta {
            args: CommandArgs {
                level: None,
                target: Some((*target).to_string()),
            },
            ..simple(
                "open_settings",
                "settings",
                t(
                    lang,
                    &format!("Open {}", settings_name(target, "en")),
                    &format!("Apri {}", settings_name(target, "it")),
                    &format!("{} öffnen", settings_name(target, "de")),
                ),
                t(
                    lang,
                    "Opens this page in Windows Settings.",
                    "Apre questa pagina nelle impostazioni di Windows.",
                    "Öffnet diese Seite in den Windows-Einstellungen.",
                ),
            )
        },
        Cmd::TaskManager => simple(
            "task_manager",
            "window",
            t(lang, "Open Task Manager", "Apri Gestione attività", "Task-Manager öffnen"),
            t(
                lang,
                "Opens Task Manager to manage running applications.",
                "Apre Gestione attività per gestire le applicazioni in esecuzione.",
                "Öffnet den Task-Manager zum Verwalten laufender Apps.",
            ),
        ),
        Cmd::SystemInfo => CommandMeta {
            is_info: true,
            severity: "info",
            ..simple(
                "system_info",
                "info",
                t(lang, "System information", "Informazioni di sistema", "Systeminformationen"),
                t(
                    lang,
                    "Shows Windows version, processor architecture and memory.",
                    "Mostra la versione di Windows, l'architettura e la memoria.",
                    "Zeigt Windows-Version, Prozessorarchitektur und Arbeitsspeicher.",
                ),
            )
        },
        Cmd::Battery => CommandMeta {
            is_info: true,
            severity: "info",
            ..simple(
                "battery",
                "battery",
                t(lang, "Battery status", "Stato della batteria", "Akkustatus"),
                t(
                    lang,
                    "Shows the battery level and power source.",
                    "Mostra il livello della batteria e la fonte di alimentazione.",
                    "Zeigt Akkustand und Stromquelle.",
                ),
            )
        },
        Cmd::Memory => CommandMeta {
            is_info: true,
            severity: "info",
            ..simple(
                "memory",
                "memory",
                t(lang, "Memory usage", "Utilizzo della memoria", "Speicherauslastung"),
                t(
                    lang,
                    "Shows used and available RAM.",
                    "Mostra la RAM usata e disponibile.",
                    "Zeigt belegten und verfügbaren Arbeitsspeicher.",
                ),
            )
        },
        Cmd::DiskSpace => CommandMeta {
            is_info: true,
            severity: "info",
            ..simple(
                "disk_space",
                "disk",
                t(lang, "Available disk space", "Spazio disponibile su disco", "Verfügbarer Speicherplatz"),
                t(
                    lang,
                    "Shows free space on the Windows drive.",
                    "Mostra lo spazio libero sull'unità di Windows.",
                    "Zeigt den freien Speicher auf dem Windows-Laufwerk.",
                ),
            )
        },
        Cmd::CpuUsage => CommandMeta {
            is_info: true,
            severity: "info",
            ..simple(
                "cpu_usage",
                "cpu",
                t(lang, "CPU usage", "Utilizzo CPU", "CPU-Auslastung"),
                t(
                    lang,
                    "Measures processor load over a short interval.",
                    "Misura il carico del processore in un breve intervallo.",
                    "Misst die Prozessorauslastung über ein kurzes Intervall.",
                ),
            )
        },
    }
}

// ----------------------------------------------------------- information ----

fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1_073_741_824.0;
    const TB: f64 = 1_099_511_627_776.0;
    let value = bytes as f64;
    if value >= TB {
        format!("{:.2} TB", value / TB)
    } else if value >= GB {
        format!("{:.1} GB", value / GB)
    } else {
        format!("{:.0} MB", value / 1_048_576.0)
    }
}

fn info_for(id: &str, lang: &str) -> Result<(String, String), String> {
    match id {
        "volume" => {
            let (level, muted) = sys::volume_state()?;
            let suffix_en = if muted { " (muted)" } else { "" };
            let suffix_it = if muted { " (disattivato)" } else { "" };
            let suffix_de = if muted { " (stumm)" } else { "" };
            let headline = t(
                lang,
                &format!("Volume: {level}%{suffix_en}"),
                &format!("Volume: {level}%{suffix_it}"),
                &format!("Lautstärke: {level}%{suffix_de}"),
            );
            let muted_text = if muted {
                t(lang, "Yes", "Sì", "Ja")
            } else {
                t(lang, "No", "No", "Nein")
            };
            let full = format!(
                "{headline}\n{}: {level}%\n{}: {muted_text}",
                t(lang, "Volume", "Volume", "Lautstärke"),
                t(lang, "Muted", "Disattivato", "Stumm"),
            );
            Ok((headline, full))
        }
        "battery" => {
            let info = sys::battery_info();
            if !info.present {
                let headline = t(lang, "No battery detected", "Nessuna batteria rilevata", "Kein Akku erkannt");
                let full = format!(
                    "{headline}\n{}",
                    t(
                        lang,
                        "This PC appears to run on AC power.",
                        "Questo PC sembra funzionare con alimentazione da rete.",
                        "Dieser PC wird offenbar über das Netzteil betrieben.",
                    )
                );
                return Ok((headline, full));
            }
            let percent = info.percent;
            let source_en = match info.ac_online {
                Some(true) => "AC adapter",
                Some(false) => "Battery",
                None => "Unknown",
            };
            let source_it = match info.ac_online {
                Some(true) => "Alimentatore",
                Some(false) => "Batteria",
                None => "Sconosciuta",
            };
            let source_de = match info.ac_online {
                Some(true) => "Netzteil",
                Some(false) => "Akku",
                None => "Unbekannt",
            };
            let headline = match percent {
                Some(value) => {
                    let (sen, sit, sde) = if info.charging {
                        (" (charging)", " (in carica)", " (wird geladen)")
                    } else if info.ac_online == Some(true) {
                        (" (plugged in)", " (collegato alla rete)", " (am Netz)")
                    } else {
                        ("", "", "")
                    };
                    t(
                        lang,
                        &format!("Battery: {value}%{sen}"),
                        &format!("Batteria: {value}%{sit}"),
                        &format!("Akku: {value}%{sde}"),
                    )
                }
                None => t(
                    lang,
                    "Battery level not reported",
                    "Livello della batteria non disponibile",
                    "Akkustand nicht verfügbar",
                ),
            };
            let level_text = percent
                .map(|value| format!("{value}%"))
                .unwrap_or_else(|| t(lang, "Not reported", "Non disponibile", "Nicht verfügbar"));
            let full = format!(
                "{headline}\n{}: {level_text}\n{}: {}\n{}: {}",
                t(lang, "Battery level", "Livello batteria", "Akkustand"),
                t(lang, "Power source", "Alimentazione", "Stromquelle"),
                t(lang, source_en, source_it, source_de),
                t(lang, "Charging", "In carica", "Wird geladen"),
                if info.charging {
                    t(lang, "Yes", "Sì", "Ja")
                } else {
                    t(lang, "No", "No", "Nein")
                },
            );
            Ok((headline, full))
        }
        "memory" => {
            let (total, avail) = sys::memory_info()?;
            let used = total.saturating_sub(avail);
            let percent = if total > 0 {
                (used as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            let headline = t(
                lang,
                &format!("Memory in use: {percent:.0}%"),
                &format!("Memoria in uso: {percent:.0}%"),
                &format!("Speicher belegt: {percent:.0}%"),
            );
            let full = format!(
                "{headline}\n{}: {}\n{}: {}\n{}: {}",
                t(lang, "Used", "Usata", "Belegt"),
                format_bytes(used),
                t(lang, "Available", "Disponibile", "Verfügbar"),
                format_bytes(avail),
                t(lang, "Installed", "Installata", "Installiert"),
                format_bytes(total),
            );
            Ok((headline, full))
        }
        "disk_space" => {
            let (root, free, total) = sys::disk_info()?;
            let used = total.saturating_sub(free);
            let headline = t(
                lang,
                &format!("{root} {} free", format_bytes(free)),
                &format!("{root} {} liberi", format_bytes(free)),
                &format!("{root} {} frei", format_bytes(free)),
            );
            let full = format!(
                "{headline}\n{}: {}\n{}: {}\n{}: {}",
                t(lang, "Available", "Disponibile", "Verfügbar"),
                format_bytes(free),
                t(lang, "Used", "Usato", "Belegt"),
                format_bytes(used),
                t(lang, "Total", "Totale", "Gesamt"),
                format_bytes(total),
            );
            Ok((headline, full))
        }
        "cpu_usage" => {
            let percent = sys::cpu_usage_percent()?;
            let headline = t(
                lang,
                &format!("CPU usage: {percent:.0}%"),
                &format!("Utilizzo CPU: {percent:.0}%"),
                &format!("CPU-Auslastung: {percent:.0}%"),
            );
            Ok((headline.clone(), headline))
        }
        "system_info" => {
            let os = sys::os_info();
            let memory = sys::memory_info().map(|(total, _)| format_bytes(total)).unwrap_or_default();
            let version = format!("{} {}", os.product, os.display_version)
                .trim()
                .to_string();
            let headline = if os.build.is_empty() {
                version.clone()
            } else {
                format!("{version} (build {})", os.build)
            };
            let full = format!(
                "{}\n{}: {}\n{}: {}\n{}: {}\n{}: {}",
                headline,
                t(lang, "Computer name", "Nome computer", "Computername"),
                os.computer,
                t(lang, "Architecture", "Architettura", "Architektur"),
                os.arch,
                t(lang, "Logical processors", "Processori logici", "Logische Prozessoren"),
                os.cpus,
                t(lang, "Installed memory", "Memoria installata", "Installierter Speicher"),
                memory,
            );
            Ok((headline, full))
        }
        _ => Err(t(lang, "Unknown command.", "Comando sconosciuto.", "Unbekannter Befehl.")),
    }
}

// ------------------------------------------------------------- evaluate ----

fn result_base(meta: &CommandMeta, lang: &str) -> SmartResult {
    SmartResult {
        id: format!("syscmd-{}", meta.id),
        category: "command".into(),
        title: meta.title.clone(),
        subtitle: meta.description.clone(),
        badge: t(lang, "System command", "Comando di sistema", "Systembefehl"),
        copy_value: String::new(),
        status: None,
        status_label: None,
        detail: None,
        provider: None,
        rate_date: None,
        last_success_at: None,
        command: None,
    }
}

/// Recognize a natural-language system command. Returns `None` when the text
/// is not a command so the normal search continues.
pub fn evaluate(query: &str, lang: &str) -> Option<SmartResult> {
    let lang = normalize_lang(lang);
    let norm = normalize_query(query);
    if norm.is_empty() {
        return None;
    }
    let parsed = parse(&norm)?;
    let cmd = match parsed {
        Ok(cmd) => cmd,
        Err(ParseError::VolumeRange) => {
            let mut result = SmartResult {
                id: "syscmd-error".into(),
                category: "command".into(),
                title: t(
                    lang,
                    "Volume must be a whole number between 0 and 100",
                    "Il volume deve essere un numero intero tra 0 e 100",
                    "Die Lautstärke muss eine ganze Zahl von 0 bis 100 sein",
                ),
                subtitle: t(
                    lang,
                    "Example: volume 50",
                    "Esempio: volume 50",
                    "Beispiel: Lautstärke 50",
                ),
                badge: t(lang, "System command", "Comando di sistema", "Systembefehl"),
                copy_value: String::new(),
                status: Some("error".into()),
                status_label: None,
                detail: None,
                provider: None,
                rate_date: None,
                last_success_at: None,
                command: None,
            };
            result.status = Some("error".into());
            return Some(result);
        }
    };
    let meta = meta_for(&cmd, lang);
    let mut result = result_base(&meta, lang);
    if meta.is_info {
        match info_for(meta.id, lang) {
            Ok((headline, full)) => {
                result.title = headline;
                result.copy_value = full;
            }
            Err(error) => {
                result.status = Some("error".into());
                result.detail = Some(error);
                return Some(result);
            }
        }
    }
    result.command = Some(CommandPayload {
        id: meta.id.to_string(),
        args: meta.args,
        icon: meta.icon.to_string(),
        requires_confirmation: meta.requires_confirmation,
        severity: meta.severity.to_string(),
    });
    Some(result)
}

// -------------------------------------------------------------- execute ----

fn outcome(lang: &str, en: &str, it: &str, de: &str) -> CommandOutcome {
    CommandOutcome {
        ok: true,
        message: t(lang, en, it, de),
        info: None,
    }
}

fn require_confirmation(confirmed: bool, lang: &str) -> Result<(), String> {
    if confirmed {
        Ok(())
    } else {
        Err(t(
            lang,
            "This command needs explicit confirmation before it can run.",
            "Questo comando richiede una conferma esplicita prima di essere eseguito.",
            "Dieser Befehl benötigt eine ausdrückliche Bestätigung, bevor er ausgeführt wird.",
        ))
    }
}

/// Run one allowlisted command. `confirmed` must be true for destructive or
/// disruptive actions (shutdown, restart, sleep, empty recycle bin).
pub fn execute(
    id: &str,
    args: &CommandArgs,
    confirmed: bool,
    lang: &str,
) -> Result<CommandOutcome, String> {
    let lang = normalize_lang(lang);
    match id {
        "shutdown" => {
            require_confirmation(confirmed, lang)?;
            sys::shutdown()?;
            Ok(outcome(
                lang,
                "The computer is shutting down.",
                "Il computer si sta spegnendo.",
                "Der Computer wird heruntergefahren.",
            ))
        }
        "restart" => {
            require_confirmation(confirmed, lang)?;
            sys::restart()?;
            Ok(outcome(
                lang,
                "The computer is restarting.",
                "Il computer si sta riavviando.",
                "Der Computer wird neu gestartet.",
            ))
        }
        "sleep" => {
            require_confirmation(confirmed, lang)?;
            sys::sleep()?;
            Ok(outcome(
                lang,
                "The computer is going to sleep.",
                "Il computer sta entrando in sospensione.",
                "Der Computer wechselt in den Standby.",
            ))
        }
        "empty_recycle_bin" => {
            require_confirmation(confirmed, lang)?;
            sys::empty_recycle_bin()?;
            Ok(outcome(
                lang,
                "The Recycle Bin was emptied.",
                "Il cestino è stato svuotato.",
                "Der Papierkorb wurde geleert.",
            ))
        }
        "lock" => {
            sys::lock_workstation()?;
            Ok(outcome(
                lang,
                "The screen is locking.",
                "Lo schermo si sta bloccando.",
                "Der Bildschirm wird gesperrt.",
            ))
        }
        "volume_set" => {
            let level = args
                .level
                .ok_or_else(|| t(lang, "Missing volume level.", "Livello del volume mancante.", "Lautstärkewert fehlt."))?;
            if level > 100 {
                return Err(t(
                    lang,
                    "Volume must be a whole number between 0 and 100.",
                    "Il volume deve essere un numero intero tra 0 e 100.",
                    "Die Lautstärke muss eine ganze Zahl von 0 bis 100 sein.",
                ));
            }
            sys::set_volume(level)?;
            Ok(outcome(
                lang,
                &format!("Volume set to {level}%."),
                &format!("Volume impostato al {level}%."),
                &format!("Lautstärke auf {level}% gesetzt."),
            ))
        }
        "volume_mute" => {
            sys::set_mute(true)?;
            Ok(outcome(lang, "Audio muted.", "Audio disattivato.", "Audio stummgeschaltet."))
        }
        "volume_unmute" => {
            sys::set_mute(false)?;
            Ok(outcome(lang, "Audio unmuted.", "Audio riattivato.", "Stummschaltung aufgehoben."))
        }
        "volume_up" => {
            let level = sys::change_volume(5)?;
            Ok(outcome(
                lang,
                &format!("Volume set to {level}%."),
                &format!("Volume impostato al {level}%."),
                &format!("Lautstärke auf {level}% gesetzt."),
            ))
        }
        "volume_down" => {
            let level = sys::change_volume(-5)?;
            Ok(outcome(
                lang,
                &format!("Volume set to {level}%."),
                &format!("Volume impostato al {level}%."),
                &format!("Lautstärke auf {level}% gesetzt."),
            ))
        }
        "open_settings" => {
            let target = args.target.as_deref().unwrap_or("");
            let uri = settings_uri(target).ok_or_else(|| {
                t(
                    lang,
                    "Unknown settings page.",
                    "Pagina di impostazioni sconosciuta.",
                    "Unbekannte Einstellungsseite.",
                )
            })?;
            crate::system::shell_open(uri)?;
            Ok(outcome(
                lang,
                &format!("Opening {}.", settings_name(target, "en")),
                &format!("Apertura di {}.", settings_name(target, "it")),
                &format!("{} wird geöffnet.", settings_name(target, "de")),
            ))
        }
        "task_manager" => {
            std::process::Command::new("taskmgr.exe")
                .spawn()
                .map_err(|error| {
                    format!(
                        "{}: {error}",
                        t(lang, "Task Manager could not be opened", "Impossibile aprire Gestione attività", "Task-Manager konnte nicht geöffnet werden")
                    )
                })?;
            Ok(outcome(
                lang,
                "Task Manager is opening.",
                "Gestione attività si sta aprendo.",
                "Der Task-Manager wird geöffnet.",
            ))
        }
        "system_info" | "battery" | "memory" | "disk_space" | "cpu_usage" | "volume" => {
            let (_, full) = info_for(id, lang)?;
            Ok(CommandOutcome {
                ok: true,
                message: full.clone(),
                info: Some(full),
            })
        }
        _ => Err(t(
            lang,
            "This command is not in the allowed command list.",
            "Questo comando non è nell'elenco dei comandi consentiti.",
            "Dieser Befehl steht nicht auf der Liste der erlaubten Befehle.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(query: &str) -> Option<Result<Cmd, ParseError>> {
        parse(&normalize_query(query))
    }

    #[test]
    fn recognizes_english_commands() {
        assert_eq!(parsed("shutdown").unwrap().unwrap(), Cmd::Shutdown);
        assert_eq!(parsed("Restart").unwrap().unwrap(), Cmd::Restart);
        assert_eq!(parsed("lock screen").unwrap().unwrap(), Cmd::Lock);
        assert_eq!(parsed("sleep").unwrap().unwrap(), Cmd::Sleep);
        assert_eq!(
            parsed("empty recycle bin").unwrap().unwrap(),
            Cmd::EmptyRecycleBin
        );
        assert_eq!(parsed("volume 50").unwrap().unwrap(), Cmd::VolumeSet(50));
        assert_eq!(parsed("volume 50%").unwrap().unwrap(), Cmd::VolumeSet(50));
        assert_eq!(parsed("set volume to 0").unwrap().unwrap(), Cmd::VolumeSet(0));
        assert_eq!(parsed("volume up").unwrap().unwrap(), Cmd::VolumeUp);
        assert_eq!(parsed("volume down").unwrap().unwrap(), Cmd::VolumeDown);
        assert_eq!(parsed("mute").unwrap().unwrap(), Cmd::VolumeMute);
        assert_eq!(parsed("unmute").unwrap().unwrap(), Cmd::VolumeUnmute);
        assert_eq!(
            parsed("wifi settings").unwrap().unwrap(),
            Cmd::OpenSettings("wifi")
        );
        assert_eq!(
            parsed("sound settings").unwrap().unwrap(),
            Cmd::OpenSettings("sound")
        );
        assert_eq!(
            parsed("installed applications").unwrap().unwrap(),
            Cmd::OpenSettings("installed_apps")
        );
        assert_eq!(parsed("task manager").unwrap().unwrap(), Cmd::TaskManager);
        assert_eq!(parsed("system info").unwrap().unwrap(), Cmd::SystemInfo);
        assert_eq!(parsed("battery").unwrap().unwrap(), Cmd::Battery);
        assert_eq!(parsed("memory").unwrap().unwrap(), Cmd::Memory);
        assert_eq!(
            parsed("available disk space").unwrap().unwrap(),
            Cmd::DiskSpace
        );
        assert_eq!(parsed("cpu usage").unwrap().unwrap(), Cmd::CpuUsage);
    }

    #[test]
    fn recognizes_italian_commands() {
        assert_eq!(
            parsed("spegni computer").unwrap().unwrap(),
            Cmd::Shutdown
        );
        assert_eq!(parsed("riavvia").unwrap().unwrap(), Cmd::Restart);
        assert_eq!(
            parsed("blocca schermo").unwrap().unwrap(),
            Cmd::Lock
        );
        assert_eq!(parsed("volume 50").unwrap().unwrap(), Cmd::VolumeSet(50));
        assert_eq!(
            parsed("impostazioni audio").unwrap().unwrap(),
            Cmd::OpenSettings("sound")
        );
        assert_eq!(
            parsed("spazio disponibile").unwrap().unwrap(),
            Cmd::DiskSpace
        );
        assert_eq!(
            parsed("gestione attività").unwrap().unwrap(),
            Cmd::TaskManager
        );
        assert_eq!(parsed("sospendi computer").unwrap().unwrap(), Cmd::Sleep);
        assert_eq!(
            parsed("svuota cestino").unwrap().unwrap(),
            Cmd::EmptyRecycleBin
        );
    }

    #[test]
    fn recognizes_german_commands() {
        assert_eq!(
            parsed("herunterfahren").unwrap().unwrap(),
            Cmd::Shutdown
        );
        assert_eq!(parsed("neustarten").unwrap().unwrap(), Cmd::Restart);
        assert_eq!(
            parsed("Bildschirm sperren").unwrap().unwrap(),
            Cmd::Lock
        );
        assert_eq!(
            parsed("lautstärke 50").unwrap().unwrap(),
            Cmd::VolumeSet(50)
        );
        assert_eq!(
            parsed("WLAN-Einstellungen").unwrap().unwrap(),
            Cmd::OpenSettings("wifi")
        );
        assert_eq!(
            parsed("Aufgabenmanager").unwrap().unwrap(),
            Cmd::TaskManager
        );
        assert_eq!(parsed("freier Speicherplatz").unwrap().unwrap(), Cmd::DiskSpace);
    }

    #[test]
    fn rejects_unknown_text_and_invalid_volume() {
        assert!(parsed("open notepad").is_none());
        assert!(parsed("hello world").is_none());
        assert!(parsed("volume up please").is_none());
        assert_eq!(parsed("volume 150").unwrap(), Err(ParseError::VolumeRange));
        assert_eq!(parsed("volume 101").unwrap(), Err(ParseError::VolumeRange));
        assert!(parsed("volume fifty").is_none());
    }

    #[test]
    fn evaluate_returns_dangerous_commands_with_confirmation_flag() {
        let result = evaluate("shutdown", "en").expect("recognized");
        assert_eq!(result.category, "command");
        let payload = result.command.expect("payload");
        assert_eq!(payload.id, "shutdown");
        assert!(payload.requires_confirmation);
        assert_eq!(payload.severity, "dangerous");

        let result = evaluate("spegni computer", "it").expect("recognized");
        assert_eq!(result.command.unwrap().id, "shutdown");
        assert_eq!(result.badge, "Comando di sistema");

        let result = evaluate("lautstärke 50", "de").expect("recognized");
        let payload = result.command.unwrap();
        assert_eq!(payload.id, "volume_set");
        assert!(!payload.requires_confirmation);
        assert_eq!(payload.args.level, Some(50));

        let error = evaluate("volume 150", "en").expect("recognized as error");
        assert_eq!(error.status.as_deref(), Some("error"));
        assert!(error.command.is_none());
    }

    #[test]
    fn destructive_commands_refuse_without_confirmation() {
        for id in ["shutdown", "restart", "sleep", "empty_recycle_bin"] {
            let error = execute(id, &CommandArgs::default(), false, "en")
                .expect_err("must refuse without confirmation");
            assert!(error.contains("confirmation"), "{id}: {error}");
        }
    }

    #[test]
    fn validates_arguments_before_touching_windows() {
        let out_of_range = CommandArgs {
            level: Some(120),
            target: None,
        };
        assert!(execute("volume_set", &out_of_range, true, "en").is_err());
        let missing = CommandArgs::default();
        assert!(execute("volume_set", &missing, true, "en").is_err());
        let bad_target = CommandArgs {
            level: None,
            target: Some("evil".into()),
        };
        assert!(execute("open_settings", &bad_target, true, "en").is_err());
        assert!(execute("arbitrary_shell", &missing, true, "en").is_err());
    }

    #[test]
    fn localized_metadata_is_complete() {
        for lang in ["en", "it", "de"] {
            let result = evaluate("wifi settings", lang).unwrap();
            assert!(!result.title.is_empty());
            assert!(!result.subtitle.is_empty());
            assert!(!result.badge.is_empty());
            let payload = result.command.unwrap();
            assert_eq!(payload.args.target.as_deref(), Some("wifi"));
        }
        let it = evaluate("spegni computer", "it").unwrap();
        assert_eq!(it.title, "Spegni il computer");
        let de = evaluate("herunterfahren", "de").unwrap();
        assert_eq!(de.title, "Computer herunterfahren");
    }
}
