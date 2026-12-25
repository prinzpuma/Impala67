package org.impala67.app.study.transfer

/** Eine Karte zum Importieren bzw. Exportieren. */
typealias PlainCard = uniffi.impala_ffi.PlainCard

/** Ergebnis einer gelesenen Datei: Karten, Probleme und erkanntes Format („Impala-TXT“, „CSV/TSV“, „Anki-Text“). */
typealias ParsedCards = uniffi.impala_ffi.ParsedCards

/**
 * Text-, CSV- und Anki-Text-Format der Karteikarten (web/extras.js, `CardText.swift`).
 * Reines Datenformat, delegiert an den Rust-Kern (`uniffi.impala_ffi` / `impala-model`).
 */
object CardText {
    val AI_CARD_PROMPT: String get() = uniffi.impala_ffi.cardAiPrompt()

    /** Beispiel für den Aufklappbereich „TXT-Format anzeigen“. */
    val FORMAT_EXAMPLE: String get() = uniffi.impala_ffi.cardTxtExample()

    fun exportTxt(cards: List<PlainCard>): String = uniffi.impala_ffi.cardExportTxt(cards)

    fun exportCsv(cards: List<PlainCard>): String = uniffi.impala_ffi.cardExportCsv(cards)

    fun parse(raw: String, defaultDeck: String = "Standard"): ParsedCards =
        uniffi.impala_ffi.cardParseCardText(raw, defaultDeck)
}
