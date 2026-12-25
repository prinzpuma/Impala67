import Foundation

/// Text-, CSV- und Anki-Text-Format der Karteikarten (web/extras.js, `CardText.kt`).
/// Reines Datenformat, delegiert an den Rust-Kern (`impala-ffi` / `impala-model`).
enum CardText {
    static var aiPrompt: String { cardAiPrompt() }

    /// Beispiel für „TXT-Format anzeigen“.
    static var formatExample: String { cardTxtExample() }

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
}
