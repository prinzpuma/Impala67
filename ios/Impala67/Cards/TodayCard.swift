import SwiftUI

/// Teil eines Balkens samt Legende: Bezeichnung, Anzahl, Farbe.
struct StackPart: Identifiable {
    let label: String
    let count: UInt64
    let color: Color
    var id: String { label }

    /// Kenntnisstand eines Stapels (`stockParts` in anki-overview.js).
    static func stock(_ d: DeckEntry) -> [StackPart] {
        stock(mature: d.stockMature, young: d.stockYoung, learning: d.stockLearning, new: d.stockNew)
    }

    static var stockLegend: [StackPart] { stock(mature: 0, young: 0, learning: 0, new: 0) }

    private static func stock(mature: UInt64, young: UInt64, learning: UInt64, new: UInt64) -> [StackPart] {
        [
            StackPart(label: "sicher", count: mature, color: Impala.success),
            StackPart(label: "im Aufbau", count: young, color: Impala.accent),
            StackPart(label: "in Lernschritten", count: learning, color: Impala.warn),
            StackPart(label: "neu", count: new, color: Impala.accent.opacity(0.35)),
        ]
    }

    static func day(_ t: CardsToday) -> [StackPart] {
        [
            StackPart(label: "gelernt", count: t.learned, color: Impala.success),
            StackPart(label: "wiederholen", count: t.review, color: Impala.accent),
            StackPart(label: t.learn == 1 ? "Lernschritt" : "Lernschritte", count: t.learn, color: Impala.warn),
            StackPart(label: "neu", count: t.new, color: Impala.accent.opacity(0.35)),
        ]
    }
}

/// Gestapelter Balken (`.anki-stack`).
struct StackBar: View {
    let parts: [StackPart]
    let height: CGFloat

    var body: some View {
        let shown = parts.filter { $0.count > 0 }
        let total = CGFloat(shown.reduce(0) { $0 + $1.count })
        GeometryReader { geo in
            let free = max(0, geo.size.width - CGFloat(max(0, shown.count - 1)) * 2)
            HStack(spacing: 2) {
                ForEach(shown) { p in p.color.frame(width: free * CGFloat(p.count) / max(1, total)) }
            }
        }
        .frame(height: height)
        .background(Impala.surfaceHover)
        .clipShape(Capsule())
        .accessibilityElement()
        .accessibilityLabel(shown.map { "\($0.count) \($0.label)" }.joined(separator: ", "))
    }
}

/// Legende zu `StackBar` (`.anki-legend`).
struct StackLegend: View {
    let parts: [StackPart]
    let counts: Bool

    var body: some View {
        HStack(spacing: Space.s4) {
            ForEach(parts) { p in
                HStack(spacing: 6) {
                    Circle().fill(p.color).frame(width: 8, height: 8)
                    if counts { Text("\(p.count)").fontWeight(.semibold).monospacedDigit().foregroundStyle(Impala.text) }
                    Text(p.label).foregroundStyle(Impala.text2)
                }
                .font(.system(size: counts ? TextSize.sm : TextSize.xs))
                .lineLimit(1)
            }
        }
    }
}

// funktion: lernen.karten-uebersicht
/// Der heutige Tag (`todayHtml` in anki-overview.js): ein Satz, Lernarten und der Tag als Balken.
struct TodayCard: View {
    let today: CardsToday
    let hasDecks: Bool
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let parts = StackPart.day(today).filter { $0.count > 0 }
        VStack(alignment: .leading, spacing: Space.s5) {
            // Schmal (Split View) rutschen die Knöpfe unter den Satz.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Space.s4) { heading; Spacer(minLength: Space.s4); actions }
                VStack(alignment: .leading, spacing: Space.s4) { heading; actions }
            }
            if !parts.isEmpty {
                VStack(alignment: .leading, spacing: Space.s3) {
                    StackBar(parts: parts, height: 10)
                    StackLegend(parts: parts, counts: true)
                }
            }
        }
        .padding(Space.s6)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(today.phase == .done ? Impala.success.opacity(0.12) : Impala.panel, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(Impala.edgeSoft, lineWidth: 1))
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: Space.s1) {
            Text(title).font(.system(size: 26, weight: .semibold)).foregroundStyle(Impala.text)
            if let note { Text(note).font(.system(size: TextSize.md)).foregroundStyle(Impala.text2) }
        }
        .monospacedDigit()
    }

    private var title: String {
        switch today.phase {
        case .empty: hasDecks ? "Noch keine Karten" : "Leg deinen ersten Stapel an"
        case .open: Deck.cardsText(Int(today.open)) + (today.open == 1 ? " wartet auf dich" : " warten auf dich")
        case .waiting: "Kurze Pause"
        case .done: "Für heute ist alles gelernt"
        }
    }

    private var note: String? {
        switch today.phase {
        case .empty:
            return hasDecks ? "Leg die erste an oder importiere einen Stapel." : "Oder importiere einen aus Anki, TXT oder CSV."
        case .open:
            return today.minutes == 1 ? "etwa 1 Minute" : "etwa \(today.minutes) Minuten"
        case .waiting:
            let steps = today.learn == 1 ? "1 Lernschritt heute noch" : "\(today.learn) Lernschritte heute noch"
            return steps + (today.nextLearnAt.flatMap(Deck.time).map { ", weiter um \($0) Uhr" } ?? "")
        case .done:
            return Deck.nextDay(today.nextInDays).map { "Weiter geht es \($0)." }
        }
    }

    @ViewBuilder private var actions: some View {
        let cards = shell.cards
        HStack(spacing: Space.s2) {
            switch today.phase {
            case .open:
                TintButton(title: "Lernen", strong: true) { shell.openCards(.review(deck: nil, mix: false)) }
                TintButton(title: "Gemischt") { shell.openCards(.review(deck: nil, mix: true)) }
                TintButton(title: "Feynman") { shell.openCards(.review(deck: nil, mix: false), feynman: true) }
            case .empty:
                TintButton(title: hasDecks ? "Neue Karte" : "Neuer Stapel", strong: true) {
                    if hasDecks { cards.editor = CardEditorTarget(cardId: nil, deck: nil) } else { cards.dialog = .new }
                }
                TintButton(title: "Import") { cards.io = .importing }
            case .waiting, .done:
                EmptyView()
            }
        }
    }
}
