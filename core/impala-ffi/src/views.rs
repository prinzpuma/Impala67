//! Sichten an der Grenze: Startinfo, Seiten-Zusammenfassungen, Suchtreffer, Dateien, Import.

use super::*;

/// Wie der Start verlief (Diagnose).
#[derive(Debug, Clone, uniffi::Record)]
pub struct LoadInfo {
    pub event_count: u64,
    pub max_seq: u64,
    /// Nach dem Checkpoint (oder voll) abgespielte Events.
    pub replayed: u64,
    pub checkpoint_used: bool,
    /// Warum der Checkpoint nicht taugte (`missing`, `older-tail` …).
    pub checkpoint_reject: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PageKind {
    /// Getippte Notiz (Markdown).
    Note,
    /// Handschrift-Heft.
    Heft,
}

/// Sichtbare Unterseiten einer Elternseite (`None`: Wurzeln) in einem Workspace.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChildList {
    pub parent_id: Option<String>,
    pub workspace_id: String,
    pub pages: Vec<PageSummary>,
}

/// Seite ohne Inhalt: Listen, Seitenbaum, Brotkrumen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageSummary {
    pub id: String,
    pub title: String,
    pub parent_id: Option<String>,
    pub workspace_id: String,
    pub kind: PageKind,
    /// Emoji vor dem Titel, leer ohne.
    pub icon: String,
    /// Angeheftet (Startseite, Seitenleiste).
    pub favorite: bool,
    /// Cover (Farbe/Verlauf/Muster wie in der PWA), leer ohne.
    pub cover: String,
    /// Eigenes Cover-Bild (Blob-ID `cover:…`, Bytes über `file`), statt `cover`.
    pub cover_img: Option<String>,
    /// Schlagwörter der Seite.
    pub tags: Vec<String>,
    /// Blob-ID des PDFs bei PDF-Seiten (Bibliothek).
    pub pdf_id: Option<String>,
    /// Als Vorlage markiert (Auswahl bei „Neu anlegen“).
    pub is_template: bool,
    pub created: String,
    pub updated: String,
}

/// Seite samt Markdown-Inhalt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageDetail {
    pub summary: PageSummary,
    pub content: String,
    pub trashed: bool,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WorkspaceInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SearchHit {
    pub page_id: String,
    pub title: String,
    pub snippet: String,
    pub score: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CheckpointResult {
    Written,
    /// Nichts Neues seit dem letzten Checkpoint.
    Unchanged,
    /// Fremd-Events kamen außer Reihenfolge: erst der nächste Start schreibt wieder.
    OutOfOrder,
    /// Im Log liegen noch nicht angewandte Events: später erneut versuchen.
    Stale,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FileData {
    pub bytes: Vec<u8>,
    /// MIME-Typ, leer wenn unbekannt.
    pub mime: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ImportSummary {
    pub added: u64,
    pub malformed: u64,
    pub bad_blobs: u64,
}

pub(crate) fn summary(pg: &Page) -> PageSummary {
    PageSummary {
        id: pg.id().to_owned(),
        title: pg.title().to_owned(),
        parent_id: pg.parent().map(str::to_owned),
        workspace_id: pg.workspace().to_owned(),
        kind: if pg.is_heft() { PageKind::Heft } else { PageKind::Note },
        icon: pg.extra.get("icon").and_then(Value::as_str).unwrap_or("").to_owned(),
        favorite: pg.extra.get("favorite").is_some_and(|v| v.as_bool().unwrap_or(false)),
        cover: pg.extra.get("cover").and_then(Value::as_str).unwrap_or("").to_owned(),
        cover_img: pg.extra.get("coverImg").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        tags: pg
            .extra
            .get("tags")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |t| t.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
        is_template: pg.extra.get("isTemplate").is_some_and(|v| v.as_bool().unwrap_or(false)),
        pdf_id: pg.extra.get("pdfId").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        created: pg.created_at().to_owned(),
        updated: pg.updated().to_owned(),
    }
}

pub(crate) fn summaries(pages: Vec<&Page>) -> Vec<PageSummary> {
    pages.into_iter().map(summary).collect()
}
