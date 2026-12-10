//! Ergebnisse der semantischen Suche.

/// Trefferliste der semantischen Suche (Werte auf drei Stellen gerundet).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SemanticHit {
    pub page_id: String,
    pub title: String,
    pub snippet: String,
    /// Gesamtwertung 0…1 (Mischung aus Bedeutung und Wortübereinstimmung).
    pub score: f64,
    pub semantic_score: f64,
    pub lexical_score: f64,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RelatedPage {
    pub page_id: String,
    pub score: f32,
}

/// Ergebnis von [`SemanticSearch::update`].
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct IndexReport {
    /// Neu geschriebene Seiten.
    pub indexed: u32,
    /// Davon wirklich neu eingebettete Abschnitte (der Rest kam aus dem Speicher).
    pub embedded_chunks: u32,
    /// Entfernte Einträge (gelöschte Seiten, Seiten ohne Text).
    pub removed: u32,
    /// Noch veraltete Seiten (bei begrenztem Lauf).
    pub remaining: u32,
}
