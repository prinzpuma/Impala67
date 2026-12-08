import Foundation

/// KI-Zustand für die Anzeige wie `providerState`/`aiStatusView` in settings-renderer.js: ein Satz,
/// ein Ton und – falls etwas fehlt – genau ein nächster Schritt.
// funktion: einstellungen.ki-status
enum AiStatus {
    /// Server im eigenen Netz/Gerät (LM Studio, Ollama …) und Clouds, die ohne Schlüssel nie antworten.
    private static let localBase = #"^https?://(localhost|127\.|0\.0\.0\.0|\[::1\]|10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)"#
    private static let keyRequired = #"api\.openai\.com|generativelanguage\.googleapis\.com"#

    private static func matches(_ s: String, _ pattern: String) -> Bool {
        s.range(of: pattern, options: [.regularExpression, .caseInsensitive]) != nil
    }

    enum Fix { case sync, edit }

    struct Source {
        let tone: StatusTone
        let text: String
        var fix: Fix? = nil
    }

    enum Action: Equatable {
        case setupSync
        case editSource(String)
    }

    struct Summary {
        let tone: StatusTone
        let title: String
        let detail: String
        var action: (label: String, kind: Action)? = nil
    }

    static func isLocal(_ base: String) -> Bool { matches(base, localBase) }

    /// Kurzer Zustand einer Quelle für ihre Zeile und den Status oben.
    static func source(_ s: AiSource, syncKey: Bool) -> Source {
        let base = s.base.trimmingCharacters(in: .whitespaces)
        // funktion: einstellungen.ki-anbieter
        if s.id == "cloudflare" {
            return syncKey ? Source(tone: .ok, text: "Über deinen Sync-Schlüssel")
                : Source(tone: .warn, text: "Braucht Cloudflare Live-Sync", fix: .sync)
        }
        if base.isEmpty { return Source(tone: .warn, text: "Server-URL fehlt", fix: .edit) }
        if !s.key.isEmpty { return Source(tone: .ok, text: "Schlüssel gespeichert") }
        if matches(base, keyRequired) { return Source(tone: .warn, text: "Schlüssel fehlt", fix: .edit) }
        if isLocal(base) { return Source(tone: .idle, text: "Server auf diesem Gerät oder im WLAN") }
        return Source(tone: .idle, text: "Ohne Schlüssel")
    }

    /// Was der Status „KI bereit?“ zeigt; `online` wie `S.aiOnline` (nil = wird geprüft).
    static func summary(_ s: AiSettings, online: Bool?) -> Summary {
        guard let p = s.sources.first(where: { $0.id == s.activeId }) ?? s.sources.first else {
            return Summary(tone: .warn, title: "Kein Anbieter eingerichtet", detail: "Füge unten einen Anbieter hinzu.")
        }
        let name = p.label
        let model = s.model == "impala-ai" ? "Impala AI" : s.model
        let detail = name + (model.isEmpty ? "" : " · " + model)
        let state = source(p, syncKey: !s.syncKey.isEmpty)
        switch state.fix {
        case .sync:
            return Summary(tone: .warn, title: "Impala AI braucht den Cloudflare-Sync",
                        detail: "Impala AI meldet sich mit deinem Sync-Schlüssel an.", action: ("Sync einrichten", .setupSync))
        case .edit:
            return Summary(tone: .warn, title: "\(name): \(state.text)",
                        detail: "Trag den Zugang ein – die Verbindung wird danach gleich geprüft.", action: ("Zugang eintragen", .editSource(p.id)))
        case nil: break
        }
        if s.model.isEmpty { return Summary(tone: .warn, title: "Noch kein Modell gewählt", detail: "Wähle unten ein Modell aus der Liste.") }
        switch online {
        case true?: return Summary(tone: .ok, title: "KI bereit", detail: detail)
        case false?:
            return isLocal(p.base)
                ? Summary(tone: .danger, title: "Lokaler KI-Server nicht erreichbar",
                       detail: detail + " – starte den Server (z. B. in LM Studio) und lade dort ein Modell.")
                : Summary(tone: .danger, title: "KI nicht erreichbar", detail: detail + " antwortet nicht. Server-URL und Schlüssel prüfen.",
                       action: ("Zugang prüfen", .editSource(p.id)))
        case nil: return Summary(tone: .syncing, title: "Verbindung wird geprüft …", detail: detail)
        }
    }
}
