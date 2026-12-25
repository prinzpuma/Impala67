//! Farbiger Code in Code-Blöcken: die Farbläufe aus `impala_code` für Kotlin und Swift.

/// Farbgruppe eines Laufs; die Farben je Hell/Dunkel legt die App fest (GitHub-Farben wie in der PWA).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CodeTone {
    Keyword,
    Title,
    Constant,
    Literal,
    Builtin,
    Comment,
    Tag,
    Section,
    Bullet,
    Emphasis,
    Strong,
    Addition,
    Deletion,
}

/// Ein gefärbtes Stück Code; `start`/`end` zählen UTF-16-Einheiten wie Texte in Kotlin und Swift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct CodeSpan {
    pub start: u32,
    pub end: u32,
    pub tone: CodeTone,
}

/// Code eines Blocks in Farbläufe zerlegen: aufsteigend, ohne Überlappung. Unbekannte Sprache: leer.
#[uniffi::export]
pub fn code_spans(language: String, text: String) -> Vec<CodeSpan> {
    impala_code::code_runs(&language, &text)
        .into_iter()
        .map(|run| CodeSpan { start: run.start, end: run.end, tone: tone(run.token) })
        .collect()
}

fn tone(token: impala_code::Token) -> CodeTone {
    use impala_code::Token;
    match token {
        Token::Keyword => CodeTone::Keyword,
        Token::Title => CodeTone::Title,
        Token::Constant => CodeTone::Constant,
        Token::Text => CodeTone::Literal,
        Token::Builtin => CodeTone::Builtin,
        Token::Comment => CodeTone::Comment,
        Token::Tag => CodeTone::Tag,
        Token::Section => CodeTone::Section,
        Token::Bullet => CodeTone::Bullet,
        Token::Emphasis => CodeTone::Emphasis,
        Token::Strong => CodeTone::Strong,
        Token::Addition => CodeTone::Addition,
        Token::Deletion => CodeTone::Deletion,
    }
}
