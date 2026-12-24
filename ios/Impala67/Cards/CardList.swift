import SwiftUI

extension View {
    /// Listenzeile ohne eigene Ränder und Trennlinien.
    func cardListCell() -> some View {
        listRowInsets(EdgeInsets()).listRowBackground(Color.clear).listRowSeparator(.hidden)
    }
}

/// Eine Karte der Liste mit allem, was Suche, Filter und Sortierung brauchen. Einmal beim Laden im Hintergrund
/// berechnet: Die Liste zeichnet bei jedem Buchstaben und jedem Antippen neu.
struct CardRow: Identifiable, Sendable {
    let card: CardInfo
    let srs: LearnStats.Card?
    /// Frage als eine Zeile ohne Markdown.
    let line: String
    let search: String
    let due: Date?
    /// Platz in alphabetischer Reihenfolge.
    let rank: Int
    var id: String { card.id }

    static func rows(_ cards: [CardInfo], srs: [String: LearnStats.Card]) -> [CardRow] {
        let lines = cards.map { markdownCardLine(markdown: $0.front).trimmingCharacters(in: .whitespacesAndNewlines) }
        var ranks = [Int](repeating: 0, count: cards.count)
        let sorted = lines.indices.sorted {
            let r = lines[$0].localizedCompare(lines[$1])
            return r == .orderedSame ? $0 < $1 : r == .orderedAscending
        }
        for (rank, index) in sorted.enumerated() { ranks[index] = rank }
        return cards.indices.map { i in
            let c = cards[i]
            return CardRow(card: c, srs: srs[c.id], line: lines[i], search: (c.front + "\n" + c.back).lowercased(),
                           due: Deck.date(c.due), rank: ranks[i])
        }
    }
}

/// „Zeigen“ im Filtermenü (`FILTERS` in anki-cards.js).
enum CardFilter: CaseIterable {
    case all, due, new, hard, off

    var label: String {
        switch self {
        case .all: "Alle"
        case .due: "Fällig"
        case .new: "Neu"
        case .hard: "Oft vergessen"
        case .off: "Ausgesetzt"
        }
    }

    func matches(_ row: CardRow, now: Date) -> Bool {
        let c = row.card
        return switch self {
        case .all: true
        case .due: !c.suspended && c.stage != .new && (row.due.map { $0 <= now } ?? true)
        case .new: !c.suspended && c.stage == .new
        case .hard: (row.srs?.lapses ?? 0) >= 3 || c.leech
        case .off: c.suspended
        }
    }
}

/// „Sortieren“ im Filtermenü (`SORTS` in anki-cards.js).
enum CardSort: String, CaseIterable {
    case due, created, lapses, front

    var label: String {
        switch self {
        case .due: "Nächster Termin"
        case .created: "Neueste zuerst"
        case .lapses: "Am häufigsten vergessen"
        case .front: "Alphabetisch"
        }
    }

    func apply(_ rows: [CardRow]) -> [CardRow] {
        func less(_ a: CardRow, _ b: CardRow) -> Bool? {
            switch self {
            case .due:
                return a.card.due == b.card.due ? nil : a.card.due < b.card.due
            case .created:
                return a.card.created == b.card.created ? nil : a.card.created > b.card.created
            case .front:
                return a.rank == b.rank ? nil : a.rank < b.rank
            case .lapses:
                let x = a.srs?.lapses ?? 0, y = b.srs?.lapses ?? 0
                return x == y ? nil : x > y
            }
        }
        // Stabil: Gleichstand behält die Reihenfolge des Kerns.
        return rows.enumerated().sorted { l, r in
            less(l.element, r.element) ?? (l.offset < r.offset)
        }.map(\.element)
    }
}

/// Eine Zeile (`.kk-row`): Frage in einer Zeile, rechts der nächste Termin.
struct CardListRow: View {
    let row: CardRow
    let selected: Bool
    let now: Date
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        HStack(spacing: Space.s3) {
            Text(row.line.isEmpty ? "(leer)" : row.line)
                .font(Impala.readFont(size: TextSize.md))
                .foregroundStyle(Impala.text)
                .lineLimit(1)
            Spacer(minLength: Space.s2)
            Text(when).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).lineLimit(1)
        }
        .padding(.horizontal, Space.s3)
        .frame(minHeight: density == AppDensity.compact.rawValue ? 44 : 50)
        .background(selected ? Impala.text.opacity(0.09) : Color.clear,
                    in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .contentShape(Rectangle())
    }

    /// Wann die Karte wieder kommt (`whenText`).
    private var when: String {
        if row.card.suspended { return "ausgesetzt" }
        if row.card.stage == .new { return "neu" }
        guard let due = row.due, due > now else { return "heute" }
        let cal = Calendar.current
        let days = cal.dateComponents([.day], from: cal.startOfDay(for: now), to: cal.startOfDay(for: due)).day ?? 0
        return days <= 0 ? "später heute" : days == 1 ? "morgen" : "in \(days) Tagen"
    }
}
