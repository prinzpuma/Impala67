//! Texte des Sync-Konflikt-Dialogs (früher `conflict-ui.js` und `ConflictText` der Apps): Art,
//! Erklärung und Beschriftung jeder Entscheidung. Welche Entscheidungen es gibt und welche empfohlen
//! ist, steht in [`Conflict::choices`].
//!
//! Abweichungen von der PWA: Ein Original-Titel nur aus Leerzeichen zählt als fehlend („Seite“, wie in
//! den Apps); jede Art hat für jede Entscheidung einen Text (Lösch-Konflikt „Beide behalten“, Alt-Kopie
//! „Kopie übernehmen“ aus den Apps), auch wenn der Kern sie heute nicht anbietet.

use crate::conflict::{Conflict, ConflictKind, Resolution};

/// Beschriftung einer Entscheidung; `badge` nur an der Empfehlung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceText {
    pub title: &'static str,
    pub sub: &'static str,
    pub badge: Option<&'static str>,
}

fn lines(n: Option<f64>) -> Option<String> {
    let n = n.filter(|n| *n >= 1.0)? as u64;
    Some(format!("{n} {}", if n == 1 { "Zeile" } else { "Zeilen" }))
}

fn has_page(c: &Conflict) -> bool {
    c.page_id.as_deref().is_some_and(|p| !p.is_empty())
}

/// Kurze Art für Liste und Kopf („Beide geändert“, „3 Zeilen neu“ …).
pub fn kind_label(c: &Conflict) -> String {
    match c.kind() {
        ConflictKind::Both => "Beide geändert".into(),
        ConflictKind::Delete => "Gelöscht vs. geändert".into(),
        ConflictKind::Legacy if c.nested == Some(true) => "Alte Kopie".into(),
        ConflictKind::Legacy if !has_page(c) => "Original fehlt".into(),
        ConflictKind::Legacy => lines(c.extra_lines).map_or_else(|| "Nichts Neues".into(), |l| format!("{l} neu")),
    }
}

/// Ein Satz, was passiert ist.
pub fn explain(c: &Conflict) -> String {
    match c.kind() {
        ConflictKind::Both => "Auf diesem Gerät und auf Drive wurde die Seite unterschiedlich geändert.".into(),
        ConflictKind::Delete => {
            "Auf einem Gerät wurde die Seite gelöscht, auf dem anderen geändert oder verschoben.".into()
        }
        ConflictKind::Legacy if c.nested == Some(true) => {
            "Kopie einer älteren Konfliktkopie, die schon verworfen war. Sie kann weg.".into()
        }
        ConflictKind::Legacy if !has_page(c) => "Die ursprüngliche Seite gibt es nicht mehr (umbenannt oder gelöscht). \
             Schau kurz rein, ob du den Text noch brauchst."
            .into(),
        ConflictKind::Legacy => {
            let title = c.original_title.as_deref().map(str::trim).filter(|t| !t.is_empty()).unwrap_or("Seite");
            let page = format!("„{title}“");
            match lines(c.extra_lines) {
                None => format!("Alles aus dieser Kopie steht schon in {page}. Du verlierst nichts, wenn du sie verwirfst."),
                Some(l) => format!(
                    "Die Kopie enthält {l}, die in {page} fehlen (unten grün markiert). \
                     Brauchst du sie, behalte die Kopie als eigene Seite."
                ),
            }
        }
    }
}

/// Eine angebotene Entscheidung samt Beschriftung (für Dialog und Liste aller Versionen).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelledChoice {
    pub resolution: Resolution,
    pub recommended: bool,
    pub text: ChoiceText,
}

/// [`Conflict::choices`] mit ihren Texten.
pub fn labelled_choices(c: &Conflict) -> Vec<LabelledChoice> {
    c.choices()
        .into_iter()
        .map(|ch| LabelledChoice {
            resolution: ch.resolution,
            recommended: ch.recommended,
            text: choice_text(c, ch.resolution, ch.recommended),
        })
        .collect()
}

/// Text einer Entscheidung; `recommended` wie in [`Conflict::choices`].
pub fn choice_text(c: &Conflict, r: Resolution, recommended: bool) -> ChoiceText {
    let (title, sub, badge) = match c.kind() {
        ConflictKind::Both => both(r, c.winner.as_deref() != Some("remote")),
        ConflictKind::Delete => match r {
            Resolution::UseLoser => {
                ("Seite behalten (wiederherstellen)", "Die Seite kommt mit dem geänderten Stand zurück.", None)
            }
            Resolution::KeepWinner => (
                "Gelöscht lassen",
                "Die Seite bleibt gelöscht. Der geänderte Stand landet im Papierkorb.",
                Some("Empfohlen · Löschen gewinnt"),
            ),
            Resolution::KeepBoth => KEEP_BOTH,
        },
        ConflictKind::Legacy => match r {
            Resolution::KeepWinner => (
                "Kopie verwerfen",
                "Die Kopie landet im Papierkorb. Die Seite bleibt unverändert.",
                Some("Empfohlen · nichts geht verloren"),
            ),
            Resolution::KeepBoth => (
                "Als eigene Seite behalten",
                "Die Kopie wird eine normale Seite mit dem Zusatz „(Kopie)“. Nichts wird gelöscht.",
                None,
            ),
            Resolution::UseLoser => ("Kopie übernehmen", "Der Stand der Kopie wird übernommen.", None),
        },
    };
    ChoiceText { title, sub, badge: badge.filter(|_| recommended) }
}

type Text = (&'static str, &'static str, Option<&'static str>);

const KEEP_BOTH: Text = ("Beide behalten", "Die Konfliktkopie bleibt als eigene Seite. Nichts wird gelöscht.", None);

fn both(r: Resolution, local_wins: bool) -> Text {
    let keep_here = if local_wins { Resolution::KeepWinner } else { Resolution::UseLoser };
    if r == Resolution::KeepBoth {
        KEEP_BOTH
    } else if r == keep_here {
        let sub = if local_wins {
            "Die Fassung von Drive kommt in den Papierkorb."
        } else {
            "Die Seite bekommt diesen Stand. Der Drive-Stand bleibt im Verlauf."
        };
        ("Dieses Gerät behalten", sub, Some("Empfohlen · neuer"))
    } else {
        let sub = if local_wins {
            "Die Seite bekommt den Drive-Stand. Der Stand von diesem Gerät bleibt im Verlauf."
        } else {
            "Die Fassung von diesem Gerät kommt in den Papierkorb."
        };
        ("Anderen Stand behalten", sub, Some("Empfohlen · neuer"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn c(v: Value) -> Conflict {
        let Value::Object(o) = v else { unreachable!() };
        Conflict::from_object(o.into_iter().collect())
    }

    #[test]
    fn arten_und_erklaerungen() {
        assert_eq!(kind_label(&c(json!({ "pageId": "p" }))), "Beide geändert");
        assert_eq!(kind_label(&c(json!({ "conflictType": "delete-change" }))), "Gelöscht vs. geändert");
        assert_eq!(kind_label(&c(json!({ "legacy": true, "nested": true, "pageId": "p" }))), "Alte Kopie");
        assert_eq!(kind_label(&c(json!({ "legacy": true }))), "Original fehlt");
        assert_eq!(kind_label(&c(json!({ "legacy": true, "pageId": "p", "extraLines": 1 }))), "1 Zeile neu");
        assert_eq!(kind_label(&c(json!({ "legacy": true, "pageId": "p", "extraLines": 0 }))), "Nichts Neues");
        let e = explain(&c(json!({ "legacy": true, "pageId": "p", "extraLines": 3, "originalTitle": "Mathe" })));
        assert!(e.starts_with("Die Kopie enthält 3 Zeilen, die in „Mathe“ fehlen"), "{e}");
        let e = explain(&c(json!({ "legacy": true, "pageId": "p", "originalTitle": "  " })));
        assert!(e.contains("„Seite“"), "{e}");
    }

    #[test]
    fn entscheidungen_mit_empfehlung() {
        let local = c(json!({ "pageId": "p", "winner": "local" }));
        let texts: Vec<ChoiceText> =
            local.choices().iter().map(|ch| choice_text(&local, ch.resolution, ch.recommended)).collect();
        assert_eq!(texts[0].title, "Dieses Gerät behalten");
        assert_eq!(texts[0].badge, Some("Empfohlen · neuer"));
        assert_eq!((texts[1].title, texts[1].badge), ("Anderen Stand behalten", None));
        assert_eq!(texts[2].title, "Beide behalten");
        let remote = c(json!({ "pageId": "p", "winner": "remote" }));
        let t = choice_text(&remote, Resolution::KeepWinner, true);
        assert_eq!(t.title, "Anderen Stand behalten");
        assert_eq!(t.sub, "Die Fassung von diesem Gerät kommt in den Papierkorb.");
        let del = c(json!({ "conflictType": "delete-change" }));
        assert_eq!(choice_text(&del, Resolution::KeepWinner, true).badge, Some("Empfohlen · Löschen gewinnt"));
    }
}
