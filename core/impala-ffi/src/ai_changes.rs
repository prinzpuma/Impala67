//! „Änderungen anzeigen“ im Chat (`impala_tools::change_view`) und der Zeilenvergleich dazu.

use impala_model::conflict::{LineChange, UnifiedRow, unified_diff};
use impala_tools::ChangeKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AiChangeKind {
    Created,
    Updated,
    Deleted,
}

impl From<ChangeKind> for AiChangeKind {
    fn from(k: ChangeKind) -> Self {
        match k {
            ChangeKind::Created => Self::Created,
            ChangeKind::Updated => Self::Updated,
            ChangeKind::Deleted => Self::Deleted,
        }
    }
}

/// Eine Seite; bei `content_changed` lohnt [`ai_diff_lines`] mit `before` und `after`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiPageChange {
    pub id: String,
    pub title: String,
    pub kind: AiChangeKind,
    pub badge: String,
    /// „Verschoben · Archiviert“ oder leer.
    pub detail: String,
    pub before: String,
    pub after: String,
    pub content_changed: bool,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiItemChange {
    pub label: String,
    pub kind: AiChangeKind,
    pub badge: String,
    pub detail: String,
}

/// Karten, Stapel, Hefte …; `icon` ist ein Name aus `web/icons.svg`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiChangeSection {
    pub title: String,
    pub icon: String,
    pub items: Vec<AiItemChange>,
}

/// „Neu: 2“
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiChangeCount {
    pub kind: AiChangeKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiChanges {
    pub counts: Vec<AiChangeCount>,
    pub pages: Vec<AiPageChange>,
    pub sections: Vec<AiChangeSection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AiDiffMark {
    Added,
    Removed,
    Same,
    /// Eingeklappte Stelle; `text` ist der fertige Hinweis.
    Gap,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AiDiffLine {
    pub mark: AiDiffMark,
    pub text: String,
}

/// Was hat die KI geändert? `extra_json` sind die Zusatzfelder der Chat-Nachricht; `None`: nichts zu zeigen.
#[uniffi::export]
pub fn ai_changes(extra_json: String) -> Option<AiChanges> {
    let view = impala_tools::change_view(&serde_json::from_str(&extra_json).ok()?)?;
    let item = |i: impala_tools::ItemChange| AiItemChange {
        label: i.label,
        kind: i.kind.into(),
        badge: i.badge,
        detail: i.detail,
    };
    Some(AiChanges {
        counts: view.counts.into_iter().map(|(kind, text)| AiChangeCount { kind: kind.into(), text }).collect(),
        pages: view
            .pages
            .into_iter()
            .map(|p| AiPageChange {
                id: p.id,
                title: p.title,
                kind: p.kind.into(),
                badge: p.badge,
                detail: p.detail,
                before: p.before,
                after: p.after,
                content_changed: p.content_changed,
            })
            .collect(),
        sections: view
            .sections
            .into_iter()
            .map(|s| AiChangeSection { title: s.title, icon: s.icon, items: s.items.into_iter().map(item).collect() })
            .collect(),
    })
}

/// Einspaltiger Zeilenvergleich. `None`: zu große Änderung, dann beide Fassungen untereinander zeigen.
#[uniffi::export]
pub fn ai_diff_lines(before: String, after: String) -> Option<Vec<AiDiffLine>> {
    let line = |row| match row {
        UnifiedRow::Line(l) => {
            let mark = match l.change {
                LineChange::Add => AiDiffMark::Added,
                LineChange::Del => AiDiffMark::Removed,
                LineChange::Same => AiDiffMark::Same,
            };
            AiDiffLine { mark, text: l.text }
        }
        UnifiedRow::Gap(1) => AiDiffLine { mark: AiDiffMark::Gap, text: "··· 1 unveränderte Zeile ···".into() },
        UnifiedRow::Gap(n) => {
            AiDiffLine { mark: AiDiffMark::Gap, text: format!("··· {n} unveränderte Zeilen ···") }
        }
    };
    Some(unified_diff(&before, &after)?.into_iter().map(line).collect())
}
