package org.impala67.app.sync

import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

/**
 * Feste Texte des Konflikt-Dialogs. Art, Erklärung, Empfehlung und die Texte der Entscheidungen
 * kommen aus dem Rust-Kern (`ConflictInfo`, `impala_model::conflict_text`).
 */
object ConflictText {
    const val TITLE = "Synchronisation braucht eine Entscheidung"
    const val HERE = "Dieses Gerät"
    const val OTHER = "Anderes Gerät / Drive"
    const val NO_TEXT = "(Kein Text vorhanden.)"
    const val BULK_BUTTON_PREFIX = "Alle "
    const val BULK_BUTTON_SUFFIX = " Konflikte mit Empfehlung lösen"
    const val COPY_LABEL = "Gerettete Kopie"
    const val CURRENT_LABEL = "Aktuelle Seite"
    const val FAILED = "Die Entscheidung konnte nicht angewendet werden. Es wurde nichts geändert."
    const val BULK_FAILED = "Nicht alle Konflikte konnten gelöst werden."

    private val timeFormat = DateTimeFormatter.ofPattern("dd.MM.yy, HH:mm", Locale.GERMANY)
        .withZone(ZoneId.systemDefault())

    /** Zeitpunkt wie `fmtConflictTime` (de-DE, zweistelliges Jahr); ohne Angabe „unbekannt“. */
    fun time(iso: String?): String = when {
        iso.isNullOrBlank() -> "unbekannt"
        else -> runCatching { timeFormat.format(Instant.parse(iso)) }.getOrDefault(iso)
    }

}
