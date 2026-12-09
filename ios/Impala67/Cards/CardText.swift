import Foundation

/// Text-, CSV- und Anki-Text-Format der Karteikarten (web/extras.js, `CardText.kt`).
/// Reines Datenformat, delegiert an den Rust-Kern (`impala-ffi` / `impala-model`).
enum CardText {
    /// Anweisung für eine beliebige KI, Karten im TXT-Format zu schreiben (aus dem Kern).
    static var aiPrompt: String { cardAiPrompt() }

    /// Beispiel des TXT-Formats („TXT-Format anzeigen“).
    static var formatExample: String { cardFormatExample() }

    // MARK: Export

    static func exportTxt(_ cards: [PlainCard]) -> String {
        cardExportTxt(cards: cards)
    }

    static func exportCsv(_ cards: [PlainCard]) -> String {
        cardExportCsv(cards: cards)
    }

    // MARK: Import

    static func parse(_ raw: String, defaultDeck: String = Deck.standard) -> ParsedCards {
        cardParseCardText(text: raw, defaultDeck: defaultDeck)
    }

    /// Gleiche Karte = gleicher Stapel, gleiche Vorder- und Rückseite (`cardKey`).
    static func key(_ c: PlainCard) -> String {
        cardKey(front: c.front, back: c.back, deck: c.deck)
    }
}
