import SwiftUI

/// Startseite der Karteikarten (`ankiOverviewHtml` in web/anki-overview.js): der heutige Tag, das Diagramm
/// und je Hauptstapel eine ruhige Fläche. Alle Zahlen liefert `cardsOverview` im Kern.
struct DeckOverviewScreen: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @State private var diagram: CardDiagramData?

    var body: some View {
        let cards = shell.cards
        let compact = density == AppDensity.compact.rawValue
        let decks = cards.overview?.decks ?? []
        let tops = decks.filter { $0.depth == 0 && $0.total > 0 }
        // Ein leerer Stapel „Standard“ wird ausgeblendet.
        let entries = DeckEntry.flatten(decks.filter { $0.name != Deck.standard || $0.total > 0 }, collapsed: cards.collapsed)
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let today = cards.overview?.today {
                    DayHeader(today: today, hasDecks: !decks.isEmpty, total: tops.reduce(0) { $0 + Int($1.total) }).riseIn(0)
                    if let diagram, !tops.isEmpty {
                        CardDiagram(data: diagram, tops: tops) { card in
                            let top = card.deck.components(separatedBy: Deck.sep).first ?? card.deck
                            withAnimation(.smooth) {
                                cards.view = .browse(deck: decks.contains { $0.name == top } ? top : card.deck, card: card.id)
                            }
                        }
                        .padding(.top, compact ? Space.s2 : Space.s5)
                    }
                    bar.padding(.top, compact ? Space.s3 : Space.s6).padding(.bottom, Space.s1)
                    VStack(spacing: compact ? Space.s1 : Space.s2) {
                        ForEach(DeckGroup.byRoot(entries)) { group in
                            VStack(spacing: 0) {
                                ForEach(Array(group.rows.enumerated()), id: \.element.name) { i, e in
                                    if i == 1 { Divider().overlay(Impala.edgeSoft).padding(.leading, Space.s4) }
                                    DeckRow(entry: e)
                                }
                            }
                            .background(Impala.text.opacity(0.05))
                            .clipShape(RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
                        }
                    }
                    .riseIn(1)
                    .animation(.snappy(duration: 0.28), value: entries.map(\.id))
                }
            }
            .padding(compact ? Space.s4 : Space.s6)
            .frame(maxWidth: 768, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .scrollIndicators(.hidden)
        .task(id: store.cardsRevision) {
            let core = store.core
            let revision = store.cardsRevision
            let loaded = await Task.detached(priority: .userInitiated) {
                CardDiagramData.load(core: core, revision: revision)
            }.value
            if !Task.isCancelled { diagram = loaded }
        }
    }

    private var bar: some View {
        let cards = shell.cards
        return HStack(spacing: 2) {
            Text("Stapel").font(.system(size: TextSize.md, weight: .semibold)).foregroundStyle(Impala.text)
            Spacer()
            Button { withAnimation(.smooth) { cards.view = .browse(deck: nil) } } label: { barIcon("search") }
                .pressable()
                .accessibilityLabel("Alle Karten durchsuchen")
            Button { cards.editor = CardEditorTarget(cardId: nil, deck: nil) } label: { barIcon("plus") }
                .pressable()
                .accessibilityLabel("Neue Karte")
            Menu {
                MenuItem("Neuer Stapel", icon: "layers") { cards.dialog = .new }
                MenuItem("Lernoptionen", icon: "sliders") { cards.options = DeckOptionsTarget(deck: nil) }
                MenuItem("Importieren", icon: "download") { cards.io = .importing }
                MenuItem("Exportieren", icon: "upload") { cards.io = .exporting }
                Divider()
                MenuItem("Statistik", icon: "chart") { withAnimation(.smooth) { cards.view = .stats(deck: nil) } }
                MenuItem("Archiv", icon: "archive") { withAnimation(.smooth) { cards.view = .archive } }
            } label: {
                barIcon("dots")
            }
            .accessibilityLabel("Mehr")
        }
    }

    private func barIcon(_ name: String) -> some View {
        Icon(name, size: 19).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
    }
}

/// Hauptstapel mit seinen sichtbaren Unterstapeln.
private struct DeckGroup: Identifiable {
    var rows: [DeckEntry]
    var id: String { rows[0].name }

    static func byRoot(_ entries: [DeckEntry]) -> [DeckGroup] {
        var groups: [DeckGroup] = []
        for e in entries {
            if e.depth == 0 || groups.isEmpty { groups.append(DeckGroup(rows: [e])) } else { groups[groups.count - 1].rows.append(e) }
        }
        return groups
    }
}

/// Stapel-Zeile (`deckRow`): Name, Unterzeile, Zahl heute, Startknopf mit Ring, ⋯-Menü.
/// Antippen öffnet die Karten des Stapels, der Ring startet das Lernen.
private struct DeckRow: View {
    let entry: DeckEntry
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let sub = entry.depth > 0
        let compact = density == AppDensity.compact.rawValue
        HStack(spacing: Space.s1) {
            if entry.hasKids {
                Chevron(open: !entry.collapsed) {
                    withAnimation(.snappy(duration: 0.28)) { shell.cards.toggle(entry, store: store) }
                }
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
                .onTapGesture { withAnimation(.snappy(duration: 0.28)) { shell.cards.toggle(entry, store: store) } }
            } else {
                Color.clear.frame(width: sub ? 44 : Space.s3, height: 1)
            }
            Button(action: open) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(entry.label)
                        .font(.system(size: sub ? TextSize.md : 17, weight: sub ? .regular : .semibold))
                        .foregroundStyle(Impala.text)
                        .lineLimit(1)
                    if !sub {
                        Text(note).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).lineLimit(1)
                    }
                }
                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Karten ansehen")
            Text(entry.today > 0 ? "\(entry.today)" : "")
                .font(.system(size: sub ? TextSize.md : 19, weight: sub ? .regular : .semibold))
                .monospacedDigit()
                .foregroundStyle(Impala.text)
                .padding(.trailing, Space.s1)
            ring.frame(width: 48, height: 44)
            Menu { DeckMenuItems(name: entry.name) } label: {
                Icon("dots", size: 18).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
            }
            .accessibilityLabel("Stapel verwalten")
        }
        .padding(.leading, Space.s1 + CGFloat(entry.depth) * 20)
        .padding(.trailing, Space.s1)
        .frame(minHeight: sub ? 46 : compact ? 48 : 62)
        .contextMenu { DeckMenuItems(name: entry.name) }
        .transition(.opacity)
    }

    private func open() {
        withAnimation(.smooth) { shell.cards.view = .browse(deck: entry.name) }
    }

    private var note: String {
        if entry.total == 0 { return "Noch leer" }
        if entry.today > 0 { return entry.open ? Deck.minutesText(entry.minutes) : "später heute weiter" }
        if entry.open { return Deck.cardsText(Int(entry.total)) }
        return Deck.nextDay(entry.nextInDays).map { "weiter \($0)" } ?? "fertig"
    }

    /// Startknopf; der Ring füllt sich mit dem, was heute schon gelernt ist (`ringHtml`).
    @ViewBuilder private var ring: some View {
        if entry.total == 0 {
            Color.clear
        } else if !entry.open {
            Icon(entry.today > 0 ? "clock" : "check", size: 16)
                .foregroundStyle(Impala.accent)
                .accessibilityLabel(entry.today > 0 ? "Später heute weiter" : "Für heute fertig")
        } else {
            let done = Double(entry.learnedToday)
            let part = done / max(1, done + Double(entry.today))
            Button { shell.openCards(.review(deck: entry.name)) } label: {
                ZStack {
                    Circle().stroke(Impala.text.opacity(0.09), lineWidth: 2.5)
                    Circle().trim(from: 0, to: part)
                        .stroke(Impala.accent, style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
                        .rotationEffect(.degrees(-90))
                    Icon("play", size: 13).foregroundStyle(Impala.accent)
                }
                .frame(width: 34, height: 34)
                .frame(width: 44, height: 44)
                .contentShape(Circle())
            }
            .pressable()
            .accessibilityLabel("\(entry.label) lernen")
        }
    }
}
