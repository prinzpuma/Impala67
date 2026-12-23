package org.impala67.app.study

import uniffi.impala_ffi.DeckEntry

/** Eingeklappte Äste ausblenden; Reihenfolge, Tiefe und Kennzahlen bestimmt der Kern. */
fun flattenDecks(decks: List<DeckEntry>, collapsed: Set<String>): List<DeckEntry> =
    uniffi.impala_ffi.flattenDecks(decks, collapsed.toList())
