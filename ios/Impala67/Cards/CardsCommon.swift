import Foundation
import Observation
import SwiftUI

/// Was die Karteikarten-Ansicht zeigt: Stapelübersicht, Lernen oder die Karten eines Stapels
/// (wie `S.ankiTab`/`S.ankiDeck` der PWA).
enum CardsView: Equatable {
    case decks
    /// `deck` nil = alle Stapel; `practice`: Runde außer der Reihe („Heute Gelerntes“, „Alle Karten“).
    case review(deck: String?, practice: PracticeKind? = nil)
    /// Karten eines Stapels (nil = alle), optional mit gewählter Karte.
    case browse(deck: String?, card: String? = nil)
    /// Statistik (`ankiStatsHtml`) eines Stapels oder (nil) aller.
    case stats(deck: String?)
    /// Archiv-Tab (`ankiArchiveHtml`).
    case archive

    var deck: String? {
        switch self {
        case .decks, .archive: nil
        case .stats(let d): d
        case .review(let d, _): d
        case .browse(let d, _): d
        }
    }
}

/// Leech-Pille (`render-anki.js:450`, `ReviewParts.kt:89`): roter Hintergrund, roter Text, Käfer-Icon.
struct LeechBadge: View {
    var body: some View {
        HStack(spacing: 3) {
            Icon("bug", size: 11)
            Text("Leech")
                .font(.system(size: 11, weight: .semibold))
        }
        .foregroundStyle(Impala.danger)
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .background(Impala.danger.opacity(0.12), in: Capsule())
    }
}

enum Deck {
    /// Standard-Stapel (nicht umbenennbar, nicht löschbar).
    static let standard = "Standard"
    /// Trennzeichen zwischen Eltern- und Unterstapel.
    static let sep = "::"

    /// Letzter Namensteil: „Mathe::Analysis“ → „Analysis“.
    static func label(_ name: String) -> String {
        deckLabel(name: name)
    }

    /// Eltern-Name („“ für oberste Ebene).
    static func parent(_ name: String) -> String {
        deckParent(name: name) ?? ""
    }

    /// Versatz der Ortszeit zu UTC für die Tagesgrenze des Kerns (MEZ +60, MESZ +120).
    static var utcOffset: Int32 { Int32(TimeZone.current.secondsFromGMT() / 60) }

    static func cardsText(_ n: Int) -> String { n == 1 ? "1 Karte" : "\(n) Karten" }

    /// „Noch 10“: höchstens so viele, wie noch warten.
    static func moreText(_ waiting: Int) -> String { "Noch \(min(waiting, 10))" }

    static func minutesText(_ n: UInt64) -> String { n == 1 ? "etwa 1 Minute" : "etwa \(n) Minuten" }

    static func date(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f.date(from: iso) ?? ISO8601DateFormatter().date(from: iso)
    }

    /// ISO-Zeitpunkt → „HH:mm“.
    static func time(_ iso: String) -> String? {
        guard let d = date(iso) else { return nil }
        return d.formatted(.dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits))
    }

    /// Nächster Termin: „morgen“, „in 3 Tagen“ (nil: nichts geplant).
    static func nextDay(_ days: UInt32?) -> String? {
        days.map { $0 == 1 ? "morgen" : "in \($0) Tagen" }
    }
}

/// Ortszeit für Tagesgrenzen im Kern: Versatz je Zeitpunkt (Sommer-/Winterzeit des jeweiligen Datums).
final class SystemZone: DeviceZone, @unchecked Sendable {
    static let shared = SystemZone()

    func offsetMinutes(utcMs: Int64) -> Int32 {
        Int32(TimeZone.current.secondsFromGMT(for: Date(timeIntervalSince1970: Double(utcMs) / 1000)) / 60)
    }
}

extension DeckEntry: Identifiable {
    public var id: String { name }

    /// Unterstapel direkt unter ihrem Eltern-Stapel; die Reihenfolge bestimmt der Kern.
    static func flatten(_ decks: [DeckEntry], collapsed: Set<String>) -> [DeckEntry] {
        flattenDecks(decks: decks, collapsed: Array(collapsed))
    }
}

/// Welcher Stapel-Dialog offen ist (Seitenleiste und Stapelübersicht).
enum DeckDialog: Identifiable, Equatable {
    case new
    case sub(parent: String)
    case rename(String)
    case trash(String)

    var id: String {
        switch self {
        case .new: "new"
        case .sub(let p): "sub:\(p)"
        case .rename(let n): "rename:\(n)"
        case .trash(let n): "trash:\(n)"
        }
    }
}

/// Karten-Zustand der Shell: Ansicht des Karten-Tabs, eingeklappte Stapel, offene Dialoge und der
/// Karten-Editor. Geteilt von Seitenleiste, Karten-Tab und Startseite.
@MainActor @Observable
final class CardsModel {
    var view: CardsView = .decks
    /// Wohin „Lernen beenden“ zurückführt: dorthin, wo es begonnen hat.
    var reviewReturn: CardsView = .decks
    /// Aufklapp-Zustand wie `S.treeOpen` (synchronisiert, Schlüssel `deck:NAME`, Standard: eingeklappt).
    private var treeOpen: [String: Bool] = [:]
    var dialog: DeckDialog?
    /// Karten-Editor: `.some(nil)` = neue Karte.
    var editor: CardEditorTarget?
    /// Stapel-Optionen offen (`deck` nil = Standardwerte aller Stapel).
    var options: DeckOptionsTarget?
    /// Import- bzw. Export-Blatt offen.
    var io: CardIoMode?
    /// Lernen im Feynman-Modus (beim Start gewählt, wie `S.ankiFeyn`).
    var feynman = false
    /// Fehlertext des Kerns (z. B. Name schon vergeben).
    var error: String?
    /// Der heutige Tag und alle Stapel mit fertigen Kennzahlen aus dem Kern. Einmal je Kartenänderung
    /// im Hintergrund gelesen ([refresh]) und von Stapelbaum, Übersicht und Suche geteilt.
    private(set) var overview: CardsOverview?

    var collapsed: Set<String> {
        Set((overview?.decks ?? []).filter { $0.hasKids && treeOpen["deck:\($0.name)"] != true }.map(\.name))
    }

    /// Sichtbare Stapelzeilen (eingeklappte Äste entfallen).
    var entries: [DeckEntry] { DeckEntry.flatten(overview?.decks ?? [], collapsed: collapsed) }

    /// Übersicht neu lesen, ohne den Hauptthread auf die Kern-Sperre warten zu lassen.
    func refresh(core: ImpalaCore) async {
        let (overview, open) = await Task.detached(priority: .userInitiated) {
            (core.cardsOverview(utcOffsetMinutes: Deck.utcOffset), core.treeOpen())
        }.value
        guard !Task.isCancelled else { return }
        self.overview = overview
        self.treeOpen = open
    }

    func toggle(_ e: DeckEntry, store: ImpalaStore) {
        let key = "deck:\(e.name)", open = e.collapsed
        treeOpen[key] = open
        store.write("setTreeOpen") { try $0.setTreeOpen(key: key, open: open) }
    }

    /// Eine Ebene zurück: vom Lernen zum Ausgangspunkt, vom Unterstapel zum Elternstapel.
    func back() {
        switch view {
        case .review:
            view = reviewReturn
        case .browse(let d?, _):
            let parent = Deck.parent(d)
            view = parent.isEmpty ? .decks : .browse(deck: parent)
        default:
            view = .decks
        }
    }

    /// Kern-Aufruf; ein Fehler landet als Text in `error`.
    func run(_ block: () throws -> Void) {
        do { try block() } catch { self.error = Self.reason(error) }
    }

    static func reason(_ e: Error) -> String {
        switch e as? CoreError {
        case .Invalid(let r)?, .Storage(let r)?, .NotFound(_, _, let r)?, .Rule(_, let r)?: r
        case nil: e.localizedDescription
        }
    }
}

/// Stapel für die Stapel-Optionen (`deck` nil = „*“, alle Stapel).
struct DeckOptionsTarget: Identifiable {
    let deck: String?
    var id: String { deck ?? "*" }
}

/// Karte zum Bearbeiten (`id` nil = neue Karte, Stapel-Vorgabe `deck`).
struct CardEditorTarget: Identifiable, Equatable {
    var id: String { cardId ?? "new:\(deck ?? "")" }
    let cardId: String?
    let deck: String?
}
