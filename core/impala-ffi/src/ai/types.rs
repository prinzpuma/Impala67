//! KI-Typen an der Grenze: Anfrage, Ergebnis, Fehler, Rückrufe der App.

use super::*;

// ---------------------------------------------------------------------------
// Typen an der Grenze

/// Anhang (Text- oder PDF-Datei) einer Nachricht.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiFile {
    pub name: String,
    pub content: String,
}

/// Karteikarten-Ansicht als Kontext (statt einer Seite).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiAnki {
    pub tab: String,
    pub deck: String,
    pub new: u32,
    pub learn: u32,
    pub review: u32,
    /// Sichtbare Lernkarte; die Rückseite nur, wenn sie aufgedeckt ist.
    pub card_front: Option<String>,
    pub card_back: Option<String>,
}

/// Eine Nutzernachricht samt Umfeld.
#[derive(Debug, Clone, Default, uniffi::Record)]
pub struct AiRunRequest {
    /// Chat, in den geschrieben wird; leer = neuer Chat (die ID steht im Ergebnis).
    pub chat_id: String,
    pub text: String,
    /// Bild-Anhang als Data-URL.
    pub image: Option<String>,
    pub text_file: Option<AiFile>,
    pub pdf_file: Option<AiFile>,
    /// Geöffnete Seite (Notiz oder Heft) als Kontext.
    pub active_page_id: Option<String>,
    /// Angezeigte Heftseite (ab 0), wenn `active_page_id` ein Heft ist.
    pub heft_page_index: Option<u32>,
    /// Inhalt der geöffneten Seite mitsenden (sonst nur ihr Titel).
    pub send_page_context: bool,
    pub anki: Option<AiAnki>,
    /// Automatisch in den Notizen suchen (braucht eine [`SemanticSearch`]).
    pub use_rag: bool,
    /// Versatz der Ortszeit zu UTC in Minuten (MEZ +60) für „Heute: …“ und Tagesgrenzen.
    pub utc_offset_minutes: i32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiOutcome {
    pub chat_id: String,
    /// Letzte Antwort des Modells.
    pub text: String,
    /// Wie viel vom Seitentext mitging (Anzeige „Kontext: x von y Zeichen“).
    pub context_sent: Option<u32>,
    pub context_total: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Error)]
pub enum AiFailure {
    /// Es läuft schon eine Anfrage dieses Assistenten.
    Busy,
    /// Mit `cancel` (oder durch Abbruch einer Rückfrage) beendet.
    Aborted,
    Timeout {
        reason: String,
    },
    Network {
        reason: String,
    },
    Http {
        status: u16,
        reason: String,
        retry_after_ms: u64,
    },
    /// Fehlende Einrichtung, unbrauchbare Antwort, Speicherfehler.
    Other {
        reason: String,
    },
}

impl std::fmt::Display for AiFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            AiFailure::Busy => f.write_str("Es läuft bereits eine KI-Anfrage."),
            AiFailure::Aborted => f.write_str("Abgebrochen."),
            AiFailure::Timeout { reason: message }
            | AiFailure::Network { reason: message }
            | AiFailure::Http { reason: message, .. }
            | AiFailure::Other { reason: message } => f.write_str(message),
        }
    }
}

impl std::error::Error for AiFailure {}

impl From<AiError> for AiFailure {
    fn from(e: AiError) -> Self {
        let message = e.to_string();
        match e {
            AiError::Aborted => AiFailure::Aborted,
            AiError::Timeout { .. } => AiFailure::Timeout { reason: message },
            AiError::Network(_) => AiFailure::Network { reason: message },
            AiError::Http { status, retry_after_ms, .. } => AiFailure::Http { status, reason: message, retry_after_ms },
            AiError::Other(_) => AiFailure::Other { reason: message },
        }
    }
}

/// Rückrufe eines Laufs, vom Lauf-Thread aufgerufen: schnell zurückkehren.
#[uniffi::export(with_foreign)]
pub trait AiListener: Send + Sync {
    /// Entwurf der laufenden Antwort (der ganze bisherige Text; leer = zurücksetzen).
    fn on_draft(&self, text: String);
    /// Denktext der laufenden Antwort (ganzer Text; leer = zurücksetzen).
    fn on_thinking(&self, text: String);
    /// Ein Werkzeug startet (Statuszeile).
    fn on_tool_started(&self, name: String);
    /// Neuer Eintrag im Chat in Anzeigereihenfolge: `thought`, `assistant`, `tool` (Chip), `edit`
    /// (Änderungs-Karte mit Rückgängig), `question` (Rückfrage; die Antwort holt [`AiPlatform::ask`]).
    fn on_message(&self, message: ChatMessage);
    /// Nur bei [`AiAssistant::run_async`]: Lauf fertig.
    fn on_finished(&self, outcome: AiOutcome);
    /// Nur bei [`AiAssistant::run_async`]: Lauf gescheitert (`aborted`: vom Nutzer abgebrochen).
    fn on_failed(&self, message: String, aborted: bool);
}

/// Was nur die Plattform kann. Wird vom Lauf-Thread aufgerufen und darf blockieren (Rückfragen warten
/// auf den Nutzer).
#[uniffi::export(with_foreign)]
pub trait AiPlatform: Send + Sync {
    /// Anklickbare Rückfrage (`ask_choice` und Bestätigung löschender Änderungen: Optionen
    /// „Ja, ausführen“ / „Abbrechen“). `None` = Nutzer hat abgebrochen, der Lauf endet mit `Aborted`.
    fn ask(&self, question: String, options: Vec<String>) -> Option<String>;
    /// Heftseite als Bild (Data-URL, z. B. PNG) für `view_heft_page`; `None` = nicht möglich.
    fn heft_page_image(&self, page_id: String, page_index: u32) -> Option<String>;
    /// Namen weiterer Werkzeuge, die [`AiPlatform::run_tool`] ausführt (`calculate`).
    fn supported_tools(&self) -> Vec<String>;
    /// Führt eines davon aus: Argumente und Ergebnis als JSON-Text (das Ergebnis geht ans Modell;
    /// Fehler als `{"error": "…"}`). `None` = unbekannt.
    fn run_tool(&self, name: String, args_json: String) -> Option<String>;
}
