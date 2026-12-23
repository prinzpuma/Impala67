import SwiftUI

extension View {
    /// Listenzeile ohne eigene Ränder und Trennlinien.
    func cardListCell() -> some View {
        listRowInsets(EdgeInsets()).listRowBackground(Color.clear).listRowSeparator(.hidden)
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

    func matches(_ c: CardInfo, _ srs: LearnStats.Card?, now: Date) -> Bool {
        switch self {
        case .all: true
        case .due: !c.suspended && c.stage != .new && (Deck.date(c.due).map { $0 <= now } ?? true)
        case .new: !c.suspended && c.stage == .new
        case .hard: (srs?.lapses ?? 0) >= 3 || c.leech
        case .off: c.suspended
        }
    }
}

/// „Sortieren“ im Filtermenü („Neueste zuerst“ fehlt, die Brücke liefert kein Anlagedatum).
enum CardSort: String, CaseIterable {
    case due, front, lapses, interval, state

    var label: String {
        switch self {
        case .due: "Nächster Termin"
        case .front: "Alphabetisch"
        case .lapses: "Am häufigsten vergessen"
        case .interval: "Größter Abstand"
        case .state: "Status"
        }
    }

    func apply(_ cards: [CardInfo], srs: [String: LearnStats.Card], reversed: Bool) -> [CardInfo] {
        func less(_ a: CardInfo, _ b: CardInfo) -> Bool? {
            switch self {
            case .due:
                return a.due == b.due ? nil : a.due < b.due
            case .front:
                let r = markdownPlainText(markdown: a.front).localizedCompare(markdownPlainText(markdown: b.front))
                return r == .orderedSame ? nil : r == .orderedAscending
            case .lapses:
                let x = srs[a.id]?.lapses ?? 0, y = srs[b.id]?.lapses ?? 0
                return x == y ? nil : x > y
            case .interval:
                let x = srs[a.id]?.stability ?? 0, y = srs[b.id]?.stability ?? 0
                return x == y ? nil : x > y
            case .state:
                let x = Self.rank(a), y = Self.rank(b)
                return x == y ? nil : x < y
            }
        }
        // Stabil: Gleichstand behält die Reihenfolge des Kerns.
        return cards.enumerated().sorted { l, r in
            guard let lt = less(l.element, r.element) else { return l.offset < r.offset }
            return reversed ? !lt : lt
        }.map(\.element)
    }

    private static func rank(_ c: CardInfo) -> Int {
        if c.suspended { return 4 }
        switch c.stage {
        case .new: return 0
        case .learning: return 1
        case .relearning: return 2
        case .review: return 3
        }
    }
}

/// Eine Zeile (`.kk-row`): Frage in einer Zeile, rechts der nächste Termin.
struct CardListRow: View {
    let card: CardInfo
    let selected: Bool
    let now: Date
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let text = markdownPlainText(markdown: card.front).trimmingCharacters(in: .whitespacesAndNewlines)
        HStack(spacing: Space.s3) {
            Text(text.isEmpty ? "(leer)" : text)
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
        if card.suspended { return "ausgesetzt" }
        if card.stage == .new { return "neu" }
        guard let due = Deck.date(card.due), due > now else { return "heute" }
        let cal = Calendar.current
        let days = cal.dateComponents([.day], from: cal.startOfDay(for: now), to: cal.startOfDay(for: due)).day ?? 0
        return days <= 0 ? "später heute" : days == 1 ? "morgen" : "in \(days) Tagen"
    }
}
