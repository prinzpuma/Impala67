//! Tagesartikel auf der Startseite (home-article.js `write`): Anfrage an die KI bauen und die Antwort
//! in Überschrift und Text zerlegen. Thema und Notizen wählt `impala_model::kleinteile`.

/// System-Prompt des Tagesartikels.
pub const ARTICLE_SYSTEM: &str =
    "Du schreibst kurze, gut lesbare Wissensartikel auf Deutsch für Lernende. Sachlich, anschaulich, ohne Floskeln.";

/// Eine Notiz als Grundlage (Text schon auf das Budget gekürzt).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ArticleNote {
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub archived: bool,
}

/// Anfrage an die KI (mit [`ARTICLE_SYSTEM`]). `subject`: Thema („Physik – Wechselstrom“),
/// `earlier_titles`: Titel der bisherigen Artikel, neueste zuerst (die ersten fünf zählen).
pub fn article_prompt(subject: &str, notes: &[ArticleNote], earlier_titles: &[String]) -> String {
    let mut p = format!("Schreibe einen kurzen Artikel (250–400 Wörter) über: {subject}.\n");
    p += if notes.is_empty() {
        "Zu diesem Thema gibt es noch keine Notizen — schreibe aus allgemeinem Wissen.\n"
    } else {
        "Grundlage sind meine Notizen unten: Fasse ihre Kernaussagen verständlich zusammen und verknüpfe sie. \
         Was nicht aus den Notizen stammt (Hintergrund, Beispiele, Zusammenhänge), schreibst du in einen eigenen Abschnitt „## Hintergrund“ am Ende. \
         Widerspricht eine Notiz gesichertem Wissen, weise im Hintergrund kurz darauf hin. \
         Archivierte Notizen sind älterer Stoff: höchstens am Rand als Verweis oder Zusammenhang erwähnen, nie zum Hauptthema machen.\n"
    };
    let earlier: Vec<String> = earlier_titles.iter().take(5).map(|t| format!("„{t}“")).collect();
    if !earlier.is_empty() {
        p += &format!(
            "Frühere Artikel hießen {} — wähle einen anderen Schwerpunkt oder Blickwinkel.\n",
            earlier.join(", ")
        );
    }
    p += "Format: Erste Zeile „# Überschrift“ — sie nennt das konkrete Thema (z. B. „Wechselstrom mit komplexen Zeigern“), nicht nur das Fach. \
          Danach Markdown-Fließtext. Keine Einleitung wie „Hier ist dein Artikel“.";
    for n in notes {
        let kind = if n.archived { "Archivierte Notiz" } else { "Notiz" };
        p += &format!("\n\n--- {kind}: {} ---\n{}", n.title, n.text);
    }
    p
}

/// KI-Antwort in Überschrift und Text zerlegen (`/^\s*#\s+(.+)\n?/`); ohne Überschrift gilt `fallback_title`.
/// `None`, wenn die KI keinen Text geliefert hat.
pub fn split_article(raw: &str, fallback_title: &str) -> Option<(String, String)> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let heading = raw.strip_prefix('#').and_then(|rest| {
        let after = rest.trim_start();
        (after.len() < rest.len()).then_some(after)
    });
    if let Some(after) = heading {
        let (line, body) = after.split_once('\n').unwrap_or((after, ""));
        if !line.is_empty() {
            return Some((line.trim().to_owned(), body.trim().to_owned()));
        }
    }
    Some((fallback_title.to_owned(), raw.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(title: &str, archived: bool) -> ArticleNote {
        ArticleNote { title: title.into(), text: "Inhalt".into(), archived }
    }

    #[test]
    fn prompt_mit_notizen_und_frueheren_artikeln() {
        let earlier: Vec<String> = (1..=7).map(|i| format!("A{i}")).collect();
        let p = article_prompt("Physik – Wechselstrom", &[note("Zeiger", false), note("Alt", true)], &earlier);
        assert!(
            p.starts_with("Schreibe einen kurzen Artikel (250–400 Wörter) über: Physik – Wechselstrom.\nGrundlage")
        );
        assert!(p.contains("Frühere Artikel hießen „A1“, „A2“, „A3“, „A4“, „A5“ — wähle"));
        assert!(!p.contains("A6"));
        assert!(p.ends_with("\n\n--- Notiz: Zeiger ---\nInhalt\n\n--- Archivierte Notiz: Alt ---\nInhalt"));
    }

    #[test]
    fn prompt_ohne_notizen() {
        let p = article_prompt("Rom", &[], &[]);
        assert!(p.contains("noch keine Notizen — schreibe aus allgemeinem Wissen.\nFormat:"));
        assert!(p.ends_with("„Hier ist dein Artikel“."));
    }

    #[test]
    fn antwort_zerlegen() {
        let s = split_article;
        assert_eq!(s("  # Titel \n\nText\n", "x"), Some(("Titel".into(), "Text".into())));
        assert_eq!(s("Nur Text", "Notiz"), Some(("Notiz".into(), "Nur Text".into())));
        assert_eq!(s("## Unter\nText", "fb"), Some(("fb".into(), "## Unter\nText".into())));
        assert_eq!(s("#Titel\nText", "fb"), Some(("fb".into(), "#Titel\nText".into())));
        assert_eq!(s("# Nur Titel", "fb"), Some(("Nur Titel".into(), String::new())));
        assert_eq!(s("   ", "fb"), None);
    }
}
