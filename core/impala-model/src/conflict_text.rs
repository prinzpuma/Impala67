//! Texte des Sync-Konflikt-Dialogs (früher `conflict-ui.js` und `ConflictText` der Apps): Art,
//! Erklärung und Beschriftung jeder Entscheidung. Welche Entscheidungen es gibt und welche empfohlen
//! ist, steht in [`Conflict::choices`].
//!
//! Abweichung von der PWA: Jede Art hat für jede Entscheidung einen Text (Lösch-Konflikt „Beide
//! behalten“), auch wenn der Kern sie heute nicht anbietet.

use crate::conflict::{Conflict, ConflictKind, Resolution};

/// Beschriftung einer Entscheidung; `badge` nur an der Empfehlung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChoiceText {
    pub title: &'static str,
    pub sub: &'static str,
    pub badge: Option<&'static str>,
}

/// Kurze Art für Liste und Kopf („Beide geändert“, „Gelöscht vs. geändert“).
pub fn kind_label(c: &Conflict) -> String {
    match c.kind() {
        ConflictKind::Both => "Beide geändert".into(),
        ConflictKind::Delete => "Gelöscht vs. geändert".into(),
    }
}

/// Ein Satz, was passiert ist.
pub fn explain(c: &Conflict) -> String {
    match c.kind() {
        ConflictKind::Both => "Auf diesem Gerät und auf Drive wurde die Seite unterschiedlich geändert.".into(),
        ConflictKind::Delete => {
            "Auf einem Gerät wurde die Seite gelöscht, auf dem anderen geändert oder verschoben.".into()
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
        // Ein vorgemerkter Alt-Eintrag älterer Versionen gilt als gewöhnlicher Konflikt.
        assert_eq!(kind_label(&c(json!({ "legacy": true, "pageId": "p" }))), "Beide geändert");
        assert!(explain(&c(json!({ "conflictType": "delete-change" }))).contains("gelöscht"));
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
