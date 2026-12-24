import SwiftUI

/// Lernmuster für den Statistik-Tab: Auswertung des Kerns (`patternData`) und die Titel der Seiten dazu.
struct LearnPatterns {
    let data: PatternData
    /// Titel aller lebenden Seiten (für die Problemzonen).
    let titles: [String: String]

    static func load(_ core: ImpalaCore) -> LearnPatterns {
        let pages = core.recentPages(limit: .max)
        return LearnPatterns(
            data: core.patternData(livePages: pages.map(\.id)),
            titles: Dictionary(pages.map { ($0.id, $0.title) }, uniquingKeysWith: { first, _ in first })
        )
    }

    /// „＋ Karte“ (lernmuster.js `cardFromPage`): Die KI schreibt eine Abruf-Karte zur schwierigsten Kernidee, ohne
    /// KI entsteht eine Standardkarte; sie landet im Stapel „Problemzonen“.
    @MainActor
    static func makeCard(pageId: String, core: ImpalaCore, chat: ChatModel) async throws {
        guard let page = core.page(id: pageId) else { return }
        let title = page.summary.title
        var front = "Erkläre die Kernaussagen von „\(title)“ aus dem Gedächtnis."
        var back = "Selbst prüfen: Seite öffnen und mit der eigenen Erklärung vergleichen."
        let raw = try? await chat.complete(
            "Erstelle aus dieser Notiz GENAU EINE Karteikarte zur schwierigsten Kernidee. Antworte NUR als JSON "
                + #"{"front":"…","back":"…"}."# + "\n\n\(title)\n\n\(page.content.prefix(6000))",
            system: "Du bist ein präziser Karteikarten-Autor. Antworte NUR mit gültigem JSON."
        )
        let json = AiJson.object(in: raw ?? "")
        if let f = json["front"] as? String, let b = json["back"] as? String, !f.isEmpty, !b.isEmpty { front = f; back = b }
        _ = try core.createCard(front: front, back: back, deck: "Problemzonen", pageId: pageId)
    }
}

/// „Lern-Analyse“ unten im Statistik-Tab (lernmuster.js `statsHtml`): Beobachtungen, keine Regeln.
struct LearnPatternsView: View {
    let patterns: LearnPatterns
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    /// Seite, für die gerade eine Karte entsteht.
    @State private var making: String?
    @State private var made: Set<String> = []

    var body: some View {
        let p = patterns.data
        VStack(alignment: .leading, spacing: Space.s6) {
            VStack(alignment: .leading, spacing: Space.s1) {
                Text("Lern-Analyse").font(.system(size: TextSize.lg, weight: .semibold)).foregroundStyle(Impala.text)
                    .accessibilityAddTraits(.isHeader)
                note(p.empty
                     ? "Noch zu wenig Telemetrie — nach ein paar Lerntagen erscheinen hier Sitzungsverlauf × Erfolg, die Tageszeit-Analyse, Experimente × Bewertung und Problemzonen mit 1-Klick-Kartenerstellung."
                     : "Beobachtungen aus deinem Lernverlauf: Muster zum Prüfen, keine Regeln.")
            }
            if p.position.count >= 2 || !p.timer.isEmpty { course(p) }
            if let hours = p.hours, !hours.isEmpty { daytime(hours) }
            if !p.experiments.isEmpty { experiments(p.experiments) }
            if !problems.isEmpty { problemPages }
        }
    }

    private func course(_ p: PatternData) -> some View {
        StatsSection(title: "Sitzungsverlauf × Erfolg") {
            table(["Abschnitt", "Reviews", "richtig"],
                  p.position.map { Row(label: $0.label, icon: nil, n: $0.n, value: LearnStats.pct($0.rate)) }
                    + p.timer.map { Row(label: $0.label, icon: "timer", n: $0.n, value: LearnStats.pct($0.rate)) })
            note("Beobachtung, keine Regel — Tageszeit, Fach und Schwierigkeit sind nicht herausgerechnet.")
        }
    }

    private func daytime(_ hours: [HourRate]) -> some View {
        StatsSection(title: "Erfolgsquote nach Tageszeit") {
            BarColumns(columns: hours.map { h in
                let known = h.n >= 8
                return BarColumns.Column(
                    id: Int(h.hour), label: h.hour % 6 == 0 ? "\(h.hour)" : "", number: "", share: known ? max(h.rate, 0.04) : 0,
                    color: Impala.accent.opacity(0.85),
                    spoken: "\(h.hour) Uhr: " + (known ? "\(LearnStats.pct(h.rate)) richtig (\(h.n) Reviews)" : "zu wenig Daten")
                )
            }, height: 140)
            note("Höhe = Anteil richtiger Antworten. Stunden mit unter 8 Reviews bleiben leer. Als Tendenz lesen, nicht als Stundenplan.")
        }
    }

    private static let base = "ohne Experimente"
    private static let icons = ["Feynman": "explain", "Hinweise": "bulb", "Variation": "shuffle", "Quiz": "target"]

    private func experiments(_ rows: [ExpRow]) -> some View {
        // Der Vergleichswert steht wie in der PWA zuletzt.
        let sorted = rows.filter { $0.label != Self.base } + rows.filter { $0.label == Self.base }
        return StatsSection(title: "Experimente × Bewertung") {
            table(["Experiment", "Reviews", "Ø Bewertung"], sorted.map {
                Row(label: $0.label, icon: Self.icons[$0.label], n: $0.n,
                    value: String(format: "%.2f", $0.average).replacingOccurrences(of: ".", with: ","))
            })
            note("Skala: 1 = Nochmal, 2 = Schwer, 3 = Gut, 4 = Einfach. Vorsicht bei der Deutung: Hinweise & Co. laufen eher auf schweren Karten — Unterschiede sind Beobachtungen, keine Wirkungsnachweise.")
        }
    }

    // MARK: Problemzonen

    private var problems: [ProblemPage] { patterns.data.problems.filter { patterns.titles[$0.pageId] != nil } }

    private var problemPages: some View {
        StatsSection(title: "Problemzonen (viel Lesezeit)") {
            ForEach(problems, id: \.pageId) { x in
                HStack(spacing: Space.s3) {
                    Button { shell.open(x.pageId) } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(title(x)).font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.text).lineLimit(1)
                            Text("\(x.minutes) min gelesen · \(x.lost)× App gewechselt").font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
                        }
                        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint("Seite öffnen")
                    if made.contains(x.pageId) {
                        Label { Text("Angelegt") } icon: { Icon("check", size: 14) }
                            .font(.system(size: TextSize.sm)).foregroundStyle(Impala.success)
                            .transition(.opacity)
                    } else {
                        TintButton(title: making == x.pageId ? "…" : "＋ Karte") { makeCard(x.pageId) }
                            .disabled(making != nil)
                            .accessibilityLabel("Karte aus „\(title(x))“ anlegen")
                    }
                }
            }
            note("Viel Wiederlesen + häufige App-Wechsel = Kandidat für aktives Abrufen. ＋ legt eine Abruf-Karte im Stapel „Problemzonen“ an.")
        }
        .animation(.smooth, value: made)
    }

    private func title(_ x: ProblemPage) -> String {
        let t = patterns.titles[x.pageId] ?? ""
        return t.isEmpty ? "Ohne Titel" : t
    }

    private func makeCard(_ pageId: String) {
        guard making == nil else { return }
        making = pageId
        let core = store.core, chat = shell.chat, cards = shell.cards
        Task {
            do {
                try await LearnPatterns.makeCard(pageId: pageId, core: core, chat: chat)
                made.insert(pageId)
            } catch {
                cards.error = CardsModel.reason(error)
            }
            making = nil
        }
    }

    // MARK: Bausteine

    private struct Row: Identifiable {
        let label: String
        let icon: String?
        let n: Int32
        let value: String
        var id: String { label }
    }

    private func table(_ head: [String], _ rows: [Row]) -> some View {
        Grid(alignment: .leading, horizontalSpacing: Space.s6, verticalSpacing: Space.s2) {
            GridRow {
                ForEach(head, id: \.self) { Text($0).font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2) }
            }
            ForEach(rows) { r in
                GridRow {
                    HStack(spacing: 6) {
                        if let icon = r.icon { Icon(icon, size: 14).foregroundStyle(Impala.text2) }
                        Text(r.label).lineLimit(1)
                    }
                    Text("\(r.n)").monospacedDigit()
                    Text(r.value).monospacedDigit()
                }
                .font(.system(size: TextSize.sm))
                .foregroundStyle(Impala.text)
            }
        }
    }

    private func note(_ s: String) -> some View {
        Text(s).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2).lineSpacing(2).fixedSize(horizontal: false, vertical: true)
    }
}
