import Foundation

/// Feste Texte des Konflikt-Dialogs (wie `ConflictText.kt`). Art, Erklärung, Empfehlung und die Texte
/// der Entscheidungen kommen aus dem Rust-Kern (`ConflictInfo`, `impala_model::conflict_text`).
enum ConflictText {
    static let title = "Synchronisation braucht eine Entscheidung"
    static let here = "Dieses Gerät"
    static let other = "Anderes Gerät / Drive"
    static let noText = "(Kein Text vorhanden.)"
    static let copyLabel = "Gerettete Kopie"
    static let currentLabel = "Aktuelle Seite"
    static let failed = "Die Entscheidung konnte nicht angewendet werden. Es wurde nichts geändert."
    static let bulkFailed = "Nicht alle Konflikte konnten gelöst werden."

    static func bulkButton(_ n: Int) -> String { "Alle \(n) Konflikte mit Empfehlung lösen" }

    /// Hinweis der Startseite (`hv-alert`).
    static func homeAlert(_ count: Int) -> String {
        (count == 1 ? "Ein Sync-Konflikt wartet" : "\(count) Sync-Konflikte warten") + " auf deine Entscheidung."
    }

    /// Zeitpunkt wie `fmtConflictTime` (de-DE, zweistelliges Jahr); ohne Angabe „unbekannt“.
    static func time(_ iso: String?) -> String {
        guard let iso, !iso.isEmpty else { return "unbekannt" }
        guard let date = parse(iso) else { return iso }
        return date.formatted(Date.FormatStyle()
            .day(.twoDigits).month(.twoDigits).year(.twoDigits).hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)
            .locale(Locale(identifier: "de_DE")))
    }

    private static func parse(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: iso) { return d }
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: iso)
    }
}
