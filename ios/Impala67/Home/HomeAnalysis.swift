import SwiftUI

// funktion: lernen.lernanalyse
/// Lernanalyse der Startseite (web/lernanalyse.js): zugeklappt die wichtigste Aussage mit Aktion, aufgeklappt vier
/// Fragen mit je einer Antwort und einer kleinen Grafik. Zahlen und Texte liefert der Kern (`homeAnalysis`).
struct HomeAnalysisFold: View {
    let analysis: HomeAnalysis
    let m: HomeMetrics
    let open: Bool
    let onToggle: () -> Void
    /// Stapel lernen (nil: alle).
    let onStudy: (String?) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            summary
            if open { questions.transition(.opacity.combined(with: .move(edge: .top))) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var summary: some View {
        HStack(spacing: Space.s4) {
            Button(action: onToggle) {
                Text(analysis.headline)
                    .font(.system(size: TextSize.md))
                    .foregroundStyle(Impala.text)
                    .multilineTextAlignment(.leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(minHeight: 48)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint(open ? "Lernanalyse einklappen" : "Lernanalyse aufklappen")
            if let action = analysis.action {
                Button { onStudy(analysis.actionDeck) } label: { TonalLabel(action).lineLimit(1) }.pressable()
            }
            Spacer(minLength: 0)
            Button(action: onToggle) {
                HStack(spacing: 6) {
                    Text("Lernanalyse").font(.system(size: TextSize.xs)).fixedSize()
                    Icon("chevron-right", size: 14).rotationEffect(.degrees(open ? 90 : 0))
                }
                .foregroundStyle(Impala.text2)
                .frame(minHeight: 48)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? "Aufgeklappt" : "Zugeklappt")
        }
        // Rechts Platz für den KI-Knopf.
        .padding(.trailing, 60)
    }

    @ViewBuilder private var questions: some View {
        if m.narrow {
            VStack(spacing: m.gap) { goal; subjects; time; forecast }
        } else {
            VStack(spacing: m.gap) {
                HStack(alignment: .top, spacing: m.gap) { goal; subjects }.fixedSize(horizontal: false, vertical: true)
                HStack(alignment: .top, spacing: m.gap) { time; forecast }.fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private var goal: some View {
        AnalysisBlock(question: "Schaffe ich das Wochenziel?", answer: analysis.goal.text, warn: analysis.goal.warn, compact: m.compact) {
            GoalChart(goal: analysis.goal)
        }
    }

    private var subjects: some View {
        AnalysisBlock(question: "Welche Fächer lassen nach?", answer: analysis.subjects.text, warn: analysis.subjects.worst != nil, compact: m.compact) {
            VStack(spacing: 2) {
                ForEach(analysis.subjects.rows, id: \.subject) { r in
                    let falling = r.delta <= -8
                    Button { onStudy(r.deck.isEmpty ? nil : r.deck) } label: {
                        MeterRow(
                            label: r.subject, value: r.now, mark: r.before, color: falling ? Impala.warn : Impala.text2,
                            number: LearnStats.pct(r.now), note: (r.delta > 0 ? "+" : "") + "\(r.delta)", strong: falling
                        )
                    }
                    .buttonStyle(.plain)
                    .hoverEffect(.highlight)
                    .accessibilityLabel("\(r.subject): \(LearnStats.pct(r.now)) richtig, vorher \(LearnStats.pct(r.before))")
                    .accessibilityHint("\(r.subject) lernen")
                }
            }
        }
    }

    private var time: some View {
        AnalysisBlock(question: "Wann lerne ich am besten?", answer: analysis.time.text, warn: false, compact: m.compact) {
            VStack(spacing: 2) {
                ForEach(analysis.time.slots, id: \.label) { s in
                    let rate = s.n >= 20 ? s.rate : nil
                    MeterRow(
                        label: s.label, value: rate ?? 0, mark: nil,
                        color: analysis.time.best?.label == s.label ? Impala.accent : Impala.text2,
                        number: rate.map(LearnStats.pct) ?? "–", note: "\(s.n)×", strong: false
                    )
                    .opacity(rate == nil ? 0.5 : 1)
                    .help(s.hint)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("\(s.label), \(s.hint): " + (rate.map { LearnStats.pct($0) + " richtig" } ?? "zu wenig Daten"))
                }
            }
        }
    }

    private var forecast: some View {
        let f = analysis.forecast
        let most = Double(max(f.counts.max() ?? 0, 1))
        return AnalysisBlock(question: "Was kommt auf mich zu?", answer: f.text, warn: f.peak > 0, compact: m.compact) {
            BarColumns(columns: f.counts.enumerated().map { i, n in
                let label = i < f.labels.count ? f.labels[i] : ""
                return BarColumns.Column(
                    id: i, label: label, number: n > 0 ? "\(n)" : "", share: Double(n) / most,
                    color: i == Int(f.peak) ? Impala.warn : i == 0 ? Impala.accent : Impala.text2.opacity(0.5),
                    spoken: "\(label): \(n) fällig"
                )
            }, height: 104, barWidth: 20)
        }
    }
}

/// Eine Frage mit Antwort und Grafik (`.la-block`); ein gelber Punkt markiert, was Aufmerksamkeit braucht.
private struct AnalysisBlock<Visual: View>: View {
    let question: String
    let answer: String
    let warn: Bool
    let compact: Bool
    @ViewBuilder let visual: Visual

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.xl, style: .continuous)
        VStack(alignment: .leading, spacing: Space.s2) {
            Text(question).font(.system(size: TextSize.xs, weight: .medium)).foregroundStyle(Impala.text2)
                .accessibilityAddTraits(.isHeader)
            HStack(alignment: .firstTextBaseline, spacing: Space.s2) {
                if warn { Circle().fill(Impala.warn).frame(width: 7, height: 7).alignmentGuide(.firstTextBaseline) { $0[.bottom] + 2 } }
                Text(answer).font(.system(size: TextSize.md)).lineSpacing(3).foregroundStyle(Impala.text)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.bottom, Space.s2)
            visual
        }
        .padding(compact ? Space.s4 : 18)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Impala.panel, in: shape)
        .overlay(shape.stroke(Impala.edgeSoft, lineWidth: 1))
    }
}

/// Zeile mit Balken (`.la-row`): Name, Balken mit Marke für den früheren Wert, Zahl und Zusatz.
private struct MeterRow: View {
    let label: String
    let value: Double
    let mark: Double?
    let color: Color
    let number: String
    let note: String
    let strong: Bool

    var body: some View {
        HStack(spacing: Space.s3) {
            Text(label).lineLimit(1).frame(width: 96, alignment: .leading)
            meter
            Text(number).monospacedDigit().lineLimit(1).frame(width: 44, alignment: .trailing)
            Text(note).font(.system(size: TextSize.xs)).monospacedDigit().lineLimit(1)
                .foregroundStyle(strong ? Impala.text : Impala.text2)
                .frame(width: 40, alignment: .trailing)
        }
        .font(.system(size: TextSize.sm))
        .foregroundStyle(Impala.text)
        .frame(minHeight: 32)
        .contentShape(Rectangle())
    }

    private var meter: some View {
        GeometryReader { geo in
            let w = geo.size.width
            ZStack(alignment: .leading) {
                Capsule().fill(Impala.text.opacity(0.08)).frame(height: 6)
                Capsule().fill(color).frame(width: w * min(max(value, 0), 1), height: 6)
                if let mark {
                    Capsule().fill(Impala.text.opacity(0.5)).frame(width: 2, height: 12).offset(x: w * min(max(mark, 0), 1) - 1)
                }
            }
            .frame(maxHeight: .infinity)
        }
        .frame(height: 12)
    }
}

/// Säulen mit Zahl darüber und Beschriftung darunter (`.la-cols`, `.bar-chart`).
struct BarColumns: View {
    struct Column: Identifiable {
        let id: Int
        let label: String
        let number: String
        /// Höhe 0…1; 0 zeichnet nichts, kleine Werte bleiben sichtbar.
        let share: Double
        let color: Color
        let spoken: String
    }

    let columns: [Column]
    let height: CGFloat
    var barWidth: CGFloat = .infinity
    var spacing: CGFloat = Space.s1

    var body: some View {
        HStack(alignment: .bottom, spacing: spacing) {
            ForEach(columns) { c in
                VStack(spacing: Space.s1) {
                    GeometryReader { geo in
                        let room = max(0, geo.size.height - (c.number.isEmpty ? 0 : 16))
                        VStack(spacing: 2) {
                            Spacer(minLength: 0)
                            if !c.number.isEmpty { Text(c.number).monospacedDigit().lineLimit(1).fixedSize().frame(height: 14) }
                            if c.share > 0 {
                                UnevenRoundedRectangle(topLeadingRadius: Radius.xs, topTrailingRadius: Radius.xs, style: .continuous)
                                    .fill(c.color)
                                    .frame(maxWidth: barWidth)
                                    .frame(height: room * min(max(c.share, 0.04), 1))
                            }
                        }
                        .frame(maxWidth: .infinity)
                    }
                    Text(c.label).lineLimit(1).fixedSize().frame(height: 14)
                }
                .frame(maxWidth: .infinity)
                .help(c.spoken)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(c.spoken)
            }
        }
        .font(.system(size: TextSize.xxs))
        .foregroundStyle(Impala.text2)
        .frame(height: height)
    }
}

/// Aufsummierte Lernzeit der Woche, Ziellinie und gestrichelte Prognose (`goalChart` in lernanalyse.js).
private struct GoalChart: View {
    let goal: Goal
    private static let days = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"]

    var body: some View {
        Canvas { ctx, size in
            let pad: CGFloat = 8
            let bottom = size.height - 20
            let top = max(Double(goal.goalMin), goal.done + goal.pace * Double(goal.left)) * 1.08
            let limit = top > 0 ? top : 1
            let today = min(max(Int(goal.today), 0), 6)
            func point(_ day: Int, _ minutes: Double) -> CGPoint {
                CGPoint(x: pad + CGFloat(day) * (size.width - 2 * pad) / 6,
                        y: bottom - pad - CGFloat(minutes / limit) * (bottom - 2 * pad))
            }

            let level = point(0, Double(goal.goalMin)).y
            var target = Path()
            target.move(to: CGPoint(x: pad, y: level))
            target.addLine(to: CGPoint(x: size.width - pad, y: level))
            ctx.stroke(target, with: .color(Impala.text2.opacity(0.5)), style: StrokeStyle(lineWidth: 1, dash: [2, 4]))

            var sum = 0.0
            var points: [CGPoint] = []
            for (i, minutes) in goal.days.prefix(today + 1).enumerated() {
                sum += minutes
                points.append(point(i, sum))
            }
            if goal.need > 0, today < 6 {
                var ahead = Path()
                ahead.move(to: point(today, sum))
                for k in 1...(6 - today) { ahead.addLine(to: point(today + k, sum + goal.pace * Double(k))) }
                ctx.stroke(ahead, with: .color(Impala.accent.opacity(0.45)), style: StrokeStyle(lineWidth: 1.5, dash: [4, 4]))
            }
            var line = Path()
            line.addLines(points)
            ctx.stroke(line, with: .color(Impala.accent), style: StrokeStyle(lineWidth: 2.25, lineCap: .round, lineJoin: .round))
            if let end = points.last {
                ctx.fill(Path(ellipseIn: CGRect(x: end.x - 3.5, y: end.y - 3.5, width: 7, height: 7)), with: .color(Impala.accent))
            }
            for (i, day) in Self.days.enumerated() {
                let label = Text(day).font(.system(size: TextSize.xxs, weight: i == today ? .semibold : .regular))
                    .foregroundStyle(i == today ? Impala.text : Impala.text2)
                ctx.draw(label, at: CGPoint(x: point(i, 0).x, y: size.height - 7))
            }
        }
        .frame(height: 124)
        .accessibilityLabel("Lernzeit dieser Woche gegen das Wochenziel")
    }
}
