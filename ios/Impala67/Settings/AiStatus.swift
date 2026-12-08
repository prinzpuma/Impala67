import Foundation

/// KI-Zustand aus dem Kern (`impala_ai::status`, gleich in PWA und Android): Status-Kopf, Übersichtskachel
/// und Zustandspunkt je Quelle. Hier wird nur hineingereicht, was das iPad weiß (Quellen, Schlüsselbund,
/// letzte Verbindungsprüfung).
// funktion: einstellungen.ki-status
enum AiStatus {
    private static func statusSource(_ s: AiSource) -> AiStatusSource {
        AiStatusSource(id: s.id, name: s.name, base: s.base, hasKey: !s.key.isEmpty)
    }

    /// Zustand einer Quelle für ihre Zeile.
    // funktion: einstellungen.ki-anbieter
    static func source(_ s: AiSource, syncKey: Bool) -> AiSourceState {
        aiSourceState(source: statusSource(s), syncKey: syncKey)
    }

    /// „KI bereit?“ der aktiven Quelle; `online` wie `S.aiOnline` (nil = wird geprüft).
    static func summary(_ s: AiSettings, online: Bool?) -> AiStatusView {
        let active = s.sources.first { $0.id == s.activeId } ?? s.sources.first
        return aiStatus(source: active.map(statusSource), model: s.model, online: online, syncKey: !s.syncKey.isEmpty)
    }
}

extension AiTone {
    /// Ton des Zustandspunkts in den Einstellungen.
    var status: StatusTone {
        switch self {
        case .ok: .ok
        case .warn: .warn
        case .bad: .danger
        case .idle: .idle
        case .busy: .syncing
        }
    }
}
