//! Datensätze der Konflikt-Ansicht: Art, Entscheidung, Liste, Zeilenvergleich, Sammel-Ergebnis.

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConflictType {
    /// Beide Seiten haben dieselbe Stelle geändert.
    Both,
    /// Auf einem Gerät endgültig gelöscht, auf dem anderen geändert oder verschoben.
    Delete,
}

/// Entscheidung für einen Konflikt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConflictResolution {
    /// Den gewinnenden Stand behalten, die Kopie in den Papierkorb.
    KeepWinner,
    /// Den unterlegenen Stand übernehmen (bei Lösch-Konflikt: die Seite zurückholen).
    UseLoser,
    /// Beide behalten: die Kopie bleibt als eigene Seite „… (Kopie)“.
    KeepBoth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ConflictSide {
    Local,
    Remote,
}

/// Eine angebotene Entscheidung samt Text (`impala_model::conflict_text`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ConflictChoice {
    pub resolution: ConflictResolution,
    /// Der neuere Stand bzw. „Löschen gewinnt“.
    pub recommended: bool,
    pub title: String,
    pub sub: String,
    /// Nur an der Empfehlung („Empfohlen · neuer“ …).
    pub badge: Option<String>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ConflictInfo {
    /// Schlüssel für `resolve_conflict` (ID der Konfliktkopie, sonst der Seite).
    pub key: String,
    pub kind: ConflictType,
    /// Titel ohne „⚠ Konflikt“-Präfix und Zeitstempel.
    pub title: String,
    /// Art für Liste und Kopf („Beide geändert“, „3 Zeilen neu“ …).
    pub kind_label: String,
    /// Ein Satz, was passiert ist.
    pub explanation: String,
    /// Zeitpunkt für die Liste.
    pub time: Option<String>,
    /// Erklärung für den Dialog.
    pub reason: Option<String>,
    /// Die Seite, um die es geht.
    pub page_id: Option<String>,
    /// Die gerettete Kopie des unterlegenen Stands.
    pub copy_page_id: Option<String>,
    /// Wer gewonnen hat (nur bei `Both`).
    pub winner: Option<ConflictSide>,
    /// Inhalt hier / auf dem anderen Gerät (für den Zeilenvergleich).
    pub local_content: Option<String>,
    pub remote_content: Option<String>,
    pub local_time: Option<String>,
    pub remote_time: Option<String>,
    /// Gelöscht am / geändert am (Lösch-Konflikt).
    pub deleted_at: Option<String>,
    pub changed_at: Option<String>,
    pub choices: Vec<ConflictChoice>,
    pub recommended: Option<ConflictResolution>,
}

/// Eine Zeile des zweispaltigen Vergleichs.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum DiffRow {
    Line {
        left: Option<String>,
        right: Option<String>,
        changed: bool,
        /// Beginn eines Änderungsblocks (Sprungziel „Nächste Änderung“).
        start: bool,
    },
    /// So viele unveränderte Zeilen sind eingeklappt.
    Gap { count: u64 },
}

/// Ergebnis von `resolve_conflicts_recommended`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BulkResolve {
    pub resolved: u64,
    /// Warum die Reihenfolge stehen blieb (der Rest ist unverändert).
    pub error: Option<String>,
}
