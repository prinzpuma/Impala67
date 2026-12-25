import Charts
import SwiftUI

/// Statistik-Kennzahlen aus dem Rust-Kern (`learningStats` des Kerns), aufbereitet für die Oberfläche.
struct LearnStats {
    struct Card: Identifiable {
        let id, front, deck, state: String
        let stability: Double
        let lapses: Int
        let due: Date?
        let suspended: Bool
    }
    struct Day: Identifiable { let day: Date; let n: Int; var id: Date { day } }
    struct Forecast: Identifiable { let label: String; let n: Int; var id: String { label } }
    struct Stock: Identifiable { let label: String; let n: Int; var id: String { label } }

    let bestand: [Stock]
    let decks: [DeckRowRecord]
    let series: [Day]
    let forecast: [Forecast]
    /// Wiederholungen je Tag (Tagesbeginn) für die Aktivitäts-Heatmap.
    let perDay: [Date: Int]
    let hard: [HardCardRecord]
    /// Alle Sätze und Beschriftungen, fertig aus dem Kern.
    let texts: StatsTexts

    static func pct(_ x: Double) -> String { "\(Int((x * 100).rounded())) %" }

    private static func date(_ s: Any?) -> Date? {
        guard let s = s as? String, !s.isEmpty else { return nil }
        return ISODate.parse(s)
    }

    /// Lernstand je Karte aus `cardStatsJson` (für Kartenliste und Diagramm).
    static func cards(_ o: [String: Any]) -> [Card] {
        ((o["cards"] as? [[String: Any]]) ?? []).map {
            Card(id: $0["id"] as? String ?? "", front: $0["front"] as? String ?? "",
                 deck: ($0["deck"] as? String).flatMap { $0.isEmpty ? nil : $0 } ?? Deck.standard,
                 state: $0["state"] as? String ?? "new", stability: ($0["stability"] as? NSNumber)?.doubleValue ?? 0,
                 lapses: ($0["lapses"] as? NSNumber)?.intValue ?? 0, due: Self.date($0["due"]),
                 suspended: $0["suspended"] as? Bool ?? false)
        }
    }

    static func cards(json: String) -> [Card] {
        cards((try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] ?? [:])
    }

    init(stats: LearningStats, calendar cal: Calendar = .current) {
        texts = stats.texts
        bestand = [
            Stock(label: "Neu", n: Int(stats.bestand.neu)),
            Stock(label: "Lernen", n: Int(stats.bestand.lernen)),
            Stock(label: "Wiederholen", n: Int(stats.bestand.wiederholen)),
            Stock(label: "Ausgesetzt", n: Int(stats.bestand.ausgesetzt)),
        ]
        decks = stats.decks
        hard = stats.hard
        forecast = zip(stats.forecast, stats.texts.forecastDays).map { Forecast(label: $1, n: Int($0.n)) }

        let dateFmt = DateFormatter()
        dateFmt.dateFormat = "yyyy-MM-dd"
        dateFmt.timeZone = cal.timeZone
        series = stats.series.compactMap { s in
            guard let d = dateFmt.date(from: s.date) else { return nil }
            return Day(day: d, n: Int(s.n))
        }
        var perDayMap: [Date: Int] = [:]
        for cell in stats.heatmap {
            if let d = dateFmt.date(from: cell.date) {
                let day = cal.startOfDay(for: d)
                perDayMap[day, default: 0] += Int(cell.n)
            }
        }
        perDay = perDayMap
    }
}

/// Statistik-Tab der Karteikarten (`ankiStatsHtml`): Satz vorn, Kennzahlen, Verlauf der letzten 30 Tage,
/// Prognose, Lernbestand, Behalten nach Abstand, Stapel, die schwierigsten Karten und die Lern-Analyse.
struct StatsScreen: View {
    /// nil = alle Stapel.
    let deck: String?
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @State private var stats: LearnStats?
    @State private var patterns: LearnPatterns?

    var body: some View {
        Group {
            if let d = stats {
                content(d)
            } else {
                Impala.panel
            }
        }
        .task(id: store.cardsRevision) {
            let core = store.core, deck = self.deck
            let loaded = await Task.detached(priority: .userInitiated) {
                LearnStats(stats: core.learningStats(deck: deck, nowMs: nil, zone: SystemZone.shared))
            }.value
            if !Task.isCancelled { stats = loaded }
        }
        .task(id: [store.cardsRevision, store.pageMetaRevision]) {
            let core = store.core
            let loaded = await Task.detached(priority: .userInitiated) { LearnPatterns.load(core) }.value
            if !Task.isCancelled { patterns = loaded }
        }
    }

    private func content(_ d: LearnStats) -> some View {
        let t = d.texts
        return ScrollView {
            VStack(alignment: .leading, spacing: Space.s6) {
                HStack(spacing: Space.s2) {
                    Button { withAnimation(.smooth) { shell.cards.view = .decks } } label: {
                        Icon("chevron-left", size: 18).foregroundStyle(Impala.text2).frame(width: 36, height: 36).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Zurück zu den Stapeln")
                    Icon("chart", size: 24).foregroundStyle(Impala.text2)
                    Text(deck.map { "Statistik: " + Deck.label($0) } ?? "Statistik").font(.system(size: TextSize.xl, weight: .bold, design: .rounded)).foregroundStyle(Impala.text)
                }
                Text(t.lead).font(.system(size: TextSize.lg)).foregroundStyle(Impala.text)
                HStack(alignment: .top, spacing: Space.s3) {
                    ForEach(t.tiles, id: \.label) {
                        StatCard(label: $0.label, value: $0.value, note: $0.note, tone: .plain, action: nil)
                    }
                }
                section(t.activity.title) {
                    note(t.activity)
                    Chart(d.series) { day in
                        BarMark(x: .value("Tag", day.day, unit: .day), y: .value("Wiederholungen", day.n))
                            .foregroundStyle(Impala.accent)
                    }
                    .chartYAxis {
                        AxisMarks(position: .leading) { _ in
                            AxisGridLine().foregroundStyle(Impala.edgeSoft)
                            AxisTick().foregroundStyle(Impala.edge)
                            AxisValueLabel().foregroundStyle(Impala.text2)
                        }
                    }
                    .chartXAxis {
                        AxisMarks(values: .stride(by: .day, count: 5)) { _ in
                            AxisGridLine().foregroundStyle(Color.clear)
                            AxisValueLabel(format: .dateTime.day().month()).foregroundStyle(Impala.text2)
                        }
                    }
                    .frame(height: 180)
                }
                section(t.forecast.title) {
                    note(t.forecast)
                    Chart(d.forecast) { f in
                        BarMark(x: .value("Tag", f.label), y: .value("Fällig", f.n))
                            .foregroundStyle(Impala.accent.opacity(0.85))
                            .cornerRadius(3)
                            .annotation(position: .top) {
                                if f.n > 0 { Text("\(f.n)").font(.system(size: 11)).foregroundStyle(Impala.text2) }
                            }
                    }
                    .frame(height: 140)
                }
                section(t.stock.title) {
                    Chart(d.bestand) { b in
                        BarMark(x: .value("Karten", b.n), y: .value("Bestand", "Karten"), stacking: .normalized)
                            .foregroundStyle(by: .value("Stand", b.label))
                    }
                    .chartYAxis(.hidden)
                    .chartLegend(.hidden)
                    .chartForegroundStyleScale(["Neu": Impala.accent, "Lernen": Impala.warn, "Wiederholen": Impala.success, "Ausgesetzt": Impala.text2.opacity(0.4)])
                    .chartXAxis(.hidden)
                    .frame(height: 56)
                    HStack(spacing: Space.s4) {
                        ForEach(d.bestand) { b in
                            Text("\(b.label) \(b.n)").font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2)
                        }
                    }
                }
                section(t.retention.title) {
                    note(t.retention)
                    HStack(alignment: .top, spacing: Space.s3) {
                        ForEach(t.retentionRows, id: \.label) {
                            StatCard(label: $0.label, value: $0.correct, note: $0.reviews == "1" ? "1 Wiederholung" : "\($0.reviews) Wiederholungen",
                                     tone: .plain, action: nil)
                        }
                    }
                }
                section(t.year.title) {
                    note(t.year)
                    ActivityHeatmap(perDay: d.perDay)
                }
                if d.decks.count >= 2 {
                    section(t.decks.title) {
                        note(t.decks)
                        Grid(alignment: .leading, horizontalSpacing: Space.s4, verticalSpacing: Space.s2) {
                            GridRow {
                                ForEach(["Stapel", "Karten", "Fällig", "Sicher", "Trefferquote"], id: \.self) {
                                    Text($0).font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2)
                                }
                            }
                            ForEach(Array(zip(d.decks, t.deckRows).enumerated()), id: \.offset) { _, row in
                                GridRow {
                                    Text(row.1.name).lineLimit(1)
                                    Text("\(row.0.n)").monospacedDigit()
                                    Text("\(row.0.due)").monospacedDigit()
                                    Text(row.1.mature).monospacedDigit()
                                    Text(row.1.rate).monospacedDigit()
                                }
                                .font(.system(size: TextSize.sm))
                                .foregroundStyle(Impala.text)
                            }
                        }
                    }
                }
                if !d.hard.isEmpty {
                    section(t.hard.title) {
                        note(t.hard)
                        ForEach(Array(zip(d.hard, t.hardCards)), id: \.0.id) { c, text in
                            Button { shell.cards.editor = CardEditorTarget(cardId: c.id, deck: c.deck) } label: {
                                VStack(alignment: .leading, spacing: 2) {
                                    Text(markdownCardLine(markdown: text.title)).lineLimit(1).foregroundStyle(Impala.text)
                                    Text(text.note).lineLimit(1).foregroundStyle(Impala.text2)
                                }
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .font(.system(size: TextSize.sm))
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
                // Gilt immer für alle Stapel, wie in der PWA.
                if let patterns { LearnPatternsView(patterns: patterns) }
            }
            .padding(Space.s6)
            .frame(maxWidth: 860, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
    }

    @ViewBuilder
    private func note(_ h: StatsHeading) -> some View {
        if !h.note.isEmpty { Text(h.note).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2) }
    }

    private func section(_ title: String, @ViewBuilder _ content: () -> some View) -> some View {
        StatsSection(title: title, content: content)
    }
}

/// Abschnitt der Statistik: kleine Überschrift, darunter der Inhalt.
struct StatsSection<Content: View>: View {
    let title: String
    let content: Content

    init(title: String, @ViewBuilder content: () -> Content) {
        self.title = title
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            Text(title).font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2)
            content
        }
    }
}

/// Aktivitäts-Heatmap wie `heatmapHtml` (anki-stats.js): 53 Wochen × 7 Tage ab Montag, Farbstufe nach
/// Wiederholungen pro Tag (0, < 5, < 15, < 30, ab 30). Startet am rechten Ende (heute).
struct ActivityHeatmap: View {
    let perDay: [Date: Int]
    private let cell: CGFloat = 12
    private let gap: CGFloat = 3

    var body: some View {
        let weeks = Self.weeks(Date())
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(alignment: .top, spacing: gap) {
                ForEach(weeks.indices, id: \.self) { w in
                    VStack(spacing: gap) {
                        ForEach(weeks[w], id: \.self) { day in
                            let n = perDay[day] ?? 0
                            RoundedRectangle(cornerRadius: 2.5, style: .continuous)
                                .fill(Self.color(n))
                                .frame(width: cell, height: cell)
                                .help("\(day.formatted(.dateTime.day().month().year())): \(n) Wiederholungen")
                        }
                    }
                }
            }
            .padding(.vertical, 2)
        }
        .defaultScrollAnchor(.trailing)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Aktivität der letzten 12 Monate: an \(perDay.values.filter { $0 > 0 }.count) Tagen gelernt")
    }

    /// Spalten je Woche (Montag oben); die letzte Woche endet heute.
    static func weeks(_ now: Date, calendar cal: Calendar = .current) -> [[Date]] {
        let end = cal.startOfDay(for: now)
        let weekday = (cal.component(.weekday, from: end) + 5) % 7 // Montag = 0
        guard let start = cal.date(byAdding: .day, value: -364 - weekday, to: end) else { return [] }
        var out: [[Date]] = []
        var d = start
        while d <= end {
            if out.isEmpty || out[out.count - 1].count == 7 { out.append([]) }
            out[out.count - 1].append(d)
            guard let next = cal.date(byAdding: .day, value: 1, to: d) else { break }
            d = next
        }
        return out
    }

    static func color(_ n: Int) -> Color {
        switch n {
        case 0: Impala.edgeSoft
        case ..<5: Impala.accent.opacity(0.3)
        case ..<15: Impala.accent.opacity(0.55)
        case ..<30: Impala.accent.opacity(0.8)
        default: Impala.accent
        }
    }
}
