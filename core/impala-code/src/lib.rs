//! Code-Färbung für Codeblöcke der nativen Apps: Text in farbige Läufe zerlegen.
//!
//! Vorbild ist die PWA (highlight.js mit dem GitHub-Thema): dieselben Sprachen samt Kurznamen und
//! dieselben Farbgruppen. Statt der vielen Klassen von highlight.js gibt es nur die Gruppen, die im
//! Thema wirklich verschieden aussehen ([`Token`]); die Farbwerte stehen in den Apps.
//!
//! Der Zerleger ist nachsichtig: Unfertiger oder falscher Code bricht nie ab, jedes Zeichen gehört zu
//! höchstens einem Lauf, und Läufe liegen immer auf Zeichengrenzen.

mod data;
mod jsx;
mod langs;
mod lexer;
mod markup;
mod painter;
mod strings;
#[cfg(test)]
mod tests;
mod words;

use langs::Syntax;
use painter::Painter;

/// Farbgruppe eines Laufs (Gruppen des GitHub-Themas von highlight.js).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// Schlüsselwörter und Typen.
    Keyword,
    /// Namen von Funktionen und Klassen.
    Title,
    /// Zahlen, `true`/`null`, Variablen, Attribute, Anmerkungen.
    Constant,
    /// Zeichenketten und reguläre Ausdrücke.
    Text,
    /// Eingebaute Funktionen und Symbole.
    Builtin,
    Comment,
    /// Tag-Namen (HTML), CSS-Elemente, Zitate.
    Tag,
    /// Überschriften (Markdown) und INI-Abschnitte.
    Section,
    Bullet,
    Emphasis,
    Strong,
    /// Hinzugefügte und entfernte Zeilen (Diff).
    Addition,
    Deletion,
}

/// Ein farbiger Lauf; `start`/`end` in UTF-16 (Kotlin-/Swift-Indizes). Text dazwischen bleibt ungefärbt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeRun {
    pub start: u32,
    pub end: u32,
    pub token: Token,
}

/// Farbige Läufe von `text`, aufsteigend und ohne Überschneidung. Unbekannte oder fehlende Sprache:
/// keine Läufe (auch die PWA zeigt solchen Code einfarbig).
pub fn code_runs(language: &str, text: &str) -> Vec<CodeRun> {
    let Some(syntax) = langs::find(language) else { return Vec::new() };
    let mut p = Painter::new(text);
    paint(syntax, &mut p, 0, text.len());
    p.finish()
}

/// Abschnitt `from..to` nach den Regeln von `syntax` färben (auch für eingebettetes CSS/JS in HTML).
fn paint(syntax: Syntax, p: &mut Painter, from: usize, to: usize) {
    match syntax {
        Syntax::Generic(lang) => lexer::paint(lang, p, from, to),
        Syntax::Markup => markup::xml(p, from, to),
        Syntax::Markdown => markup::markdown(p, from, to),
        Syntax::Diff => markup::diff(p, from, to),
        Syntax::Session { input, marks } => markup::session(input, marks, p, from, to),
        Syntax::Css => data::css(p, from, to),
        Syntax::Yaml => data::yaml(p, from, to),
        Syntax::Ini => data::ini(p, from, to),
    }
}
