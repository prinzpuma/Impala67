//! Sync-Konflikte: Liste offener Konflikte, Zeilenvergleich und Entscheidungen wie der
//! Konflikt-Dialog der PWA (`web/render.js`, `web/conflict-ui.js`), mit der Logik aus
//! `impala_model::conflict`.
//!
//! Der Import (auch der native Sync) merkt sich die gefundenen Konflikte mit Details in der
//! Datenbank (Meta `pendingConflicts`, in der PWA `impala67_pending_conflicts` im localStorage).
//! Einträge, deren Kopie auf einem anderen Gerät schon erledigt wurde, fallen weg.

use impala_model::conflict::{Conflict, ConflictKind, Resolution, Row, align_diff_rows, conflict_diff};
use impala_model::conflict_text;
use impala_model::{Merge3, merge3};

use crate::{CoreError, ImpalaCore};

mod types;
pub use types::*;

fn resolution_of(r: Resolution) -> ConflictResolution {
    match r {
        Resolution::KeepWinner => ConflictResolution::KeepWinner,
        Resolution::UseLoser => ConflictResolution::UseLoser,
        Resolution::KeepBoth => ConflictResolution::KeepBoth,
    }
}

fn resolution_to(r: ConflictResolution) -> Resolution {
    match r {
        ConflictResolution::KeepWinner => Resolution::KeepWinner,
        ConflictResolution::UseLoser => Resolution::UseLoser,
        ConflictResolution::KeepBoth => Resolution::KeepBoth,
    }
}

fn info(c: &Conflict) -> ConflictInfo {
    let kind = match c.kind() {
        ConflictKind::Both => ConflictType::Both,
        ConflictKind::Delete => ConflictType::Delete,
    };
    ConflictInfo {
        key: c.key(),
        kind,
        title: c.display_title(),
        kind_label: conflict_text::kind_label(c),
        explanation: conflict_text::explain(c),
        time: c.time(),
        reason: c.reason.clone(),
        page_id: c.page_id.clone().filter(|p| !p.is_empty()),
        copy_page_id: c.conflict_page_id.clone().filter(|p| !p.is_empty()),
        winner: match (kind, c.winner.as_deref()) {
            (ConflictType::Delete, _) => None,
            (_, Some("remote")) => Some(ConflictSide::Remote),
            (_, Some("local")) => Some(ConflictSide::Local),
            _ => None,
        },
        local_content: c.local_content.clone(),
        remote_content: c.remote_content.clone(),
        local_time: c.local_time.clone(),
        remote_time: c.remote_time.clone(),
        deleted_at: c.deleted_at.clone(),
        changed_at: c.changed_at.clone(),
        choices: conflict_text::labelled_choices(c)
            .into_iter()
            .map(|ch| ConflictChoice {
                resolution: resolution_of(ch.resolution),
                recommended: ch.recommended,
                title: ch.text.title.into(),
                sub: ch.text.sub.into(),
                badge: ch.text.badge.map(Into::into),
            })
            .collect(),
        recommended: c.recommended().map(resolution_of),
    }
}

impl ImpalaCore {
    /// Offene Konflikte aus Schnappschuss und Lese-Verbindung (wartet nicht auf die Kern-Sperre).
    fn open_conflicts(&self) -> Vec<Conflict> {
        let view = self.read();
        self.with_storage(|st| impala_app::open_conflicts(st, view.model.state()))
    }
}

#[uniffi::export]
impl ImpalaCore {
    /// Offene Konflikte in Anzeigereihenfolge (ältere Vormerkungen zuerst).
    pub fn conflicts(&self) -> Vec<ConflictInfo> {
        self.open_conflicts().iter().map(info).collect()
    }

    /// Zahl der offenen Konflikte (Hinweis-Zähler).
    pub fn conflict_count(&self) -> u32 {
        self.open_conflicts().len() as u32
    }

    /// Einen Konflikt auflösen. `key` ist `ConflictInfo::key`; erlaubt sind die `choices`. Scheitert
    /// ohne Änderung, wenn Kopie oder Gegenstand fehlen.
    pub fn resolve_conflict(&self, key: String, resolution: ConflictResolution) -> Result<(), CoreError> {
        Ok(self.lock().resolve_conflict(&key, resolution_to(resolution))?)
    }

    /// „Alle Konflikte mit Empfehlung lösen“: wendet die Empfehlung an, wo es eine gibt. Hält beim ersten Fehler an; `resolved` zählt bis dahin.
    pub fn resolve_conflicts_recommended(&self) -> BulkResolve {
        let mut inner = self.lock();
        let todo: Vec<(String, Resolution)> =
            inner.open_conflicts().iter().filter_map(|c| Some((c.key(), c.recommended()?))).collect();
        let mut resolved = 0;
        for (key, how) in todo {
            if let Err(e) = inner.resolve_conflict(&key, how) {
                return BulkResolve { resolved, error: Some(CoreError::from(e).to_string()) };
            }
            resolved += 1;
        }
        BulkResolve { resolved, error: None }
    }
}

/// Zweispaltiger Vergleich zweier Fassungen für den Konflikt-Dialog. `None`, wenn der abweichende
/// Mittelteil zu groß ist (dann beide Volltexte nebeneinander zeigen).
#[uniffi::export]
pub fn conflict_diff_rows(left: String, right: String) -> Option<Vec<DiffRow>> {
    let diff = conflict_diff(&left, &right)?;
    Some(
        align_diff_rows(&diff)
            .into_iter()
            .map(|row| match row {
                Row::Line { left, right, changed, start } => DiffRow::Line { left, right, changed, start },
                Row::Gap(n) => DiffRow::Gap { count: n as u64 },
            })
            .collect(),
    )
}

/// Drei-Wege-Abgleich eines Textes (`base` = gemeinsamer Stand): der zusammengeführte Text, oder
/// `None` bei Überlappung.
#[uniffi::export]
pub fn merge_texts(base: String, mine: String, theirs: String) -> Option<String> {
    match merge3(&base, &mine, &theirs) {
        Merge3::Merged { text, .. } => Some(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
