import SwiftUI

/// Alle aktiven Karten mit Lernstand und die IDs, die heute dran sind (beides aus dem Kern).
struct CardDiagramData {
    let revision: Int
    let cards: [LearnStats.Card]
    let due: Set<String>

    nonisolated static func load(core: ImpalaCore, revision: Int) -> CardDiagramData {
        let queue = core.studyQueue(deck: nil, utcOffsetMinutes: Deck.utcOffset, mix: false)
        return CardDiagramData(revision: revision, cards: LearnStats.cards(json: core.learningStatsJson()),
                               due: Set(queue.dueNow.map(\.id)))
    }
}

/// Diagramm der Startseite (web/anki-diagram.js): jede Karte ein senkrecht zentrierter Strich, länger = sitzt
/// fester, Akzentfarbe = heute dran. Je Hauptstapel eine Gruppe (feste in der Mitte) mit Name darunter.
/// Bewegt wird nur, bis alle Striche ihre Länge haben. Antippen meldet die nächstliegende Karte.
struct CardDiagram: View {
    let data: CardDiagramData
    let tops: [DeckEntry]
    let onOpen: (LearnStats.Card) -> Void

    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @State private var start = Date.distantFuture
    @State private var settled = false
    @State private var previous: [String: Double] = [:]

    /// Zuletzt gezeigte Festigkeit: nach dem Lernen wächst der Strich von dort weiter.
    @MainActor private static var known: [String: Double] = [:]
    private static let labelHeight: CGFloat = 22
    private static let hint = "Jeder Strich ist eine Karte. Je länger, desto fester sitzt sie. Farbig ist heute dran."

    /// 0,08 = neu … 1 = sitzt etwa drei Monate (`firmness` in anki-diagram.js).
    private static func firmness(_ c: LearnStats.Card) -> Double {
        c.state == "new" ? 0.08 : min(1, 0.2 + 0.8 * log1p(c.stability) / log1p(90))
    }

    private struct Place {
        let card: LearnStats.Card
        let x: CGFloat
    }
    private struct Label {
        let text: String
        let from, span: CGFloat
    }
    private struct Layout {
        var places: [Place] = []
        var labels: [Label] = []
        var width: CGFloat = 1
        var gap: CGFloat = 0
    }

    private func layout(width w: CGFloat) -> Layout {
        var out = Layout()
        let n = CGFloat(max(1, tops.count))
        let total = CGFloat(data.cards.count)
        out.gap = tops.count > 1 ? min(26, w * 0.3 / (n - 1)) : 0
        let cell = min(20, (w - out.gap * (n - 1)) / max(1, total))
        out.width = max(1, min(5, cell * 0.5))
        let byTop = Dictionary(grouping: data.cards) { $0.deck.components(separatedBy: Deck.sep).first ?? $0.deck }
        var x = (w - cell * total - out.gap * (n - 1)) / 2
        for d in tops {
            // Feste Karten in die Mitte, neue an den Rand
            var row: [LearnStats.Card] = []
            for (i, c) in (byTop[d.name] ?? []).sorted(by: { Self.firmness($0) > Self.firmness($1) }).enumerated() {
                if i % 2 == 1 { row.insert(c, at: 0) } else { row.append(c) }
            }
            let from = x
            for c in row {
                out.places.append(Place(card: c, x: x + cell / 2))
                x += cell
            }
            out.labels.append(Label(text: d.label, from: from, span: x - from))
            x += out.gap
        }
        return out
    }

    var body: some View {
        let still = systemReduceMotion || AppMotion.isReduced
        GeometryReader { geo in
            let plan = layout(width: geo.size.width)
            TimelineView(.animation(paused: settled)) { timeline in
                Canvas { context, size in
                    draw(plan, in: &context, size: size, elapsed: settled || still ? 2 : timeline.date.timeIntervalSince(start))
                }
            }
            .contentShape(Rectangle())
            .onTapGesture { location in
                let near = plan.places.min { abs($0.x - location.x) < abs($1.x - location.x) }
                if let near, abs(near.x - location.x) < 16 { onOpen(near.card) }
            }
        }
        .frame(height: density == AppDensity.compact.rawValue ? 108 : 140)
        .accessibilityElement()
        .accessibilityLabel(Self.hint)
        .task(id: data.revision) {
            previous = Self.known
            for c in data.cards { Self.known[c.id] = Self.firmness(c) }
            start = .now
            settled = still
            try? await Task.sleep(for: .seconds(1.2))
            if !Task.isCancelled { settled = true }
        }
    }

    private func draw(_ plan: Layout, in context: inout GraphicsContext, size: CGSize, elapsed: Double) {
        let h = size.height
        let mid = (h - Self.labelHeight) / 2
        let intro = previous.isEmpty
        func length(_ f: Double) -> CGFloat { max(plan.width, CGFloat((f - 0.08) / 0.92) * (h - Self.labelHeight - 8)) }
        for p in plan.places {
            let to = Self.firmness(p.card)
            let before = previous[p.card.id]
            let changed = before.map { abs($0 - to) > 0.005 } ?? false
            let wait: Double = intro
                ? Double(abs(p.x - size.width / 2) / max(1, size.width)) * 0.7
                : changed ? 0.25 + Double(p.card.id.utf8.reduce(0) { ($0 + Int($1)) % 35 }) / 100 : 0
            let t = min(1, max(0, (elapsed - wait) / 0.4))
            let eased = CGFloat(1 - pow(1 - t, 3))
            let from = intro ? 0 : length(before ?? to)
            let len = from + (length(to) - from) * eased
            let lit = data.due.contains(p.card.id) || changed
            let half = max(0, len - plan.width) / 2
            var path = Path()
            path.move(to: CGPoint(x: p.x, y: mid - half))
            path.addLine(to: CGPoint(x: p.x, y: mid + half + 0.01))
            let color = lit ? Impala.accent : Impala.text.opacity(0.32)
            context.opacity = intro ? Double(eased) : 1
            context.stroke(path, with: .color(color), style: StrokeStyle(lineWidth: plan.width, lineCap: .round))
        }
        context.opacity = 0.7
        for label in plan.labels {
            let room = label.span + plan.gap - 6
            var count = label.text.count
            var resolved = context.resolve(name(label.text))
            while count > 1 && resolved.measure(in: CGSize(width: 1000, height: 100)).width > room {
                count -= 1
                resolved = context.resolve(name(String(label.text.prefix(count)) + "…"))
            }
            if count < 2 && label.text.count > 1 { continue }
            context.draw(resolved, at: CGPoint(x: label.from + label.span / 2, y: h - 4), anchor: .bottom)
        }
    }

    private func name(_ s: String) -> Text {
        Text(s).font(.system(size: TextSize.xs, weight: .medium)).foregroundStyle(Impala.text)
    }
}
