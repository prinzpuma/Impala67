import SwiftUI

// funktion: lernen.karten-tabs
/// Karten eines Stapels samt Unterstapeln (`nil`: alle), web/anki-cards.js: Suche, ein Filtermenü, nach
/// Unterstapel gruppiert. Breit steht die gewählte Karte rechts daneben, schmal kommt sie als Blatt von unten.
struct DeckCardsScreen: View {
    let deck: String?
    let initialCard: String?
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @State private var query = ""
    @State private var allCards: [CardInfo]?
    /// Lernstand je Karte (Abstand, Vergessen) für Filter, Sortierung und Anzeige.
    @State private var srs: [String: LearnStats.Card] = [:]
    /// Was im Stapel heute offen ist und wie viel über der Tagesportion wartet.
    @State private var queue: StudyQueue?
    @State private var filter = CardFilter.all
    @AppStorage("impala67CardSort") private var sort = CardSort.due
    @State private var pick: String?
    @State private var wide = true
    /// Zuletzt mit einer Pfeiltaste gewählte Karte (in Sicht scrollen).
    @State private var stepped: String?

    private struct CardGroup: Identifiable {
        let deck: String
        var cards: [CardInfo]
        var id: String { deck }
    }

    var body: some View {
        let cards = shell.cards
        let entry = deck.flatMap { d in cards.overview?.decks.first { $0.name == d } }
        let now = Date()
        let q = query.trimmingCharacters(in: .whitespaces).lowercased()
        let found = (allCards ?? []).filter { q.isEmpty || ($0.front + "\n" + $0.back).lowercased().contains(q) }
        let shown = sort.apply(found.filter { filter.matches($0, srs[$0.id], now: now) }, srs: srs)
        let groups = grouped(shown)
        let picked = allCards?.first { $0.id == pick } ?? (wide ? groups.first?.cards.first : nil)
        VStack(spacing: 0) {
            header(entry)
            if allCards?.isEmpty == true {
                VStack(spacing: Space.s3) {
                    Text("Hier gibt es noch keine Karten.").foregroundStyle(Impala.text2)
                    TintButton(title: "Neue Karte", strong: true) { cards.editor = CardEditorTarget(cardId: nil, deck: deck) }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                HStack(alignment: .top, spacing: Space.s6) {
                    VStack(spacing: Space.s2) {
                        HStack(spacing: Space.s2) {
                            TextField("Suchen", text: $query)
                                .textFieldStyle(.plain)
                                .padding(.horizontal, Space.s3)
                                .frame(minHeight: 44)
                                .background(Impala.text.opacity(0.05), in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
                            filterMenu(found, now: now)
                        }
                        list(groups, picked: picked, now: now)
                            .background { if wide { arrows(groups.flatMap(\.cards), picked: picked) } }
                    }
                    if wide, let picked {
                        CardDetail(card: picked, srs: srs[picked.id]) { edit(picked) }
                            .background(Impala.text.opacity(0.05), in: RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
                            .frame(maxWidth: .infinity)
                            .padding(.bottom, Space.s4)
                    }
                }
                .padding(.horizontal, Space.s4)
            }
        }
        .background(Impala.panel)
        .onGeometryChange(for: Bool.self) { $0.size.width >= 700 } action: { wide = $0 }
        .onAppear { if pick == nil { pick = initialCard } }
        .sheet(isPresented: Binding(get: { !wide && pick != nil && picked != nil }, set: { if !$0 { pick = nil } })) {
            if let picked {
                CardDetail(card: picked, srs: srs[picked.id]) { pick = nil; edit(picked) }
                    .presentationDetents([.medium, .large])
                    .environment(store)
                    .environment(shell)
            }
        }
        // Gelöscht, archiviert oder umbenannt: zurück zur Startseite.
        .onChange(of: cards.overview?.decks.map(\.name)) { _, names in
            if let deck, let names, !names.contains(deck) { cards.view = .decks }
        }
        .task(id: "\(deck ?? "*"):\(store.cardsRevision)") {
            let core = store.core
            let deck = self.deck
            let (loaded, states, today) = await Task.detached(priority: .userInitiated) {
                let decks = deck.map { [$0] } ?? core.decks().map(\.name)
                var seen = Set<String>()
                let list = decks.flatMap { core.cardsInDeckTree(deck: $0, includeTrashed: false) }
                    .filter { !$0.archived && seen.insert($0.id).inserted }
                let byId = Dictionary(LearnStats.cards(json: core.learningStatsJson()).map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
                return (list, byId, core.studyQueue(deck: deck, utcOffsetMinutes: Deck.utcOffset, mix: false))
            }.value
            if !Task.isCancelled {
                allCards = loaded
                srs = states
                queue = today
            }
        }
    }

    private func edit(_ c: CardInfo) {
        shell.cards.editor = CardEditorTarget(cardId: c.id, deck: c.deck)
    }

    private func grouped(_ shown: [CardInfo]) -> [CardGroup] {
        let byDeck = Dictionary(grouping: shown, by: \.deck)
        return byDeck.keys.sorted { $0.localizedCompare($1) == .orderedAscending }
            .map { CardGroup(deck: $0, cards: byDeck[$0] ?? []) }
    }

    private func header(_ entry: DeckEntry?) -> some View {
        let cards = shell.cards
        let total = Deck.cardsText(entry.map { Int($0.total) } ?? allCards?.count ?? 0)
        let learned = Int(entry?.learnedToday ?? 0)
        let note = learned > 0 ? "\(total), \(learned) heute gelernt" : total
        return HStack(spacing: 2) {
            Button { withAnimation(.smooth) { cards.back() } } label: {
                Icon("chevron-left", size: 18).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
            }
            .pressable()
            .accessibilityLabel("Zurück")
            VStack(alignment: .leading, spacing: 0) {
                Text(deck.map(Deck.label) ?? "Alle Karten").font(.system(size: TextSize.lg, weight: .semibold)).foregroundStyle(Impala.text)
                Text(note).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).monospacedDigit()
            }
            .lineLimit(1)
            Spacer(minLength: Space.s2)
            Button { cards.editor = CardEditorTarget(cardId: nil, deck: deck) } label: {
                Icon("plus", size: 18).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
            }
            .pressable()
            .accessibilityLabel("Neue Karte")
            if let entry {
                Menu { DeckMenuItems(name: entry.name) } label: {
                    Icon("dots", size: 18).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .accessibilityLabel("Stapel verwalten")
                if let queue {
                    StudyButton(deck: entry.name, open: !queue.dueNow.isEmpty, learned: learned, total: Int(entry.total),
                                more: queue.done ? Int(queue.heldBack) : 0)
                        .padding(.leading, Space.s2)
                }
            }
        }
        .padding(.horizontal, Space.s3)
        .padding(.vertical, Space.s2)
    }

    /// EIN Menü für Zeigen und Sortieren.
    private func filterMenu(_ found: [CardInfo], now: Date) -> some View {
        Menu {
            Picker("Zeigen", selection: $filter) {
                ForEach(CardFilter.allCases, id: \.self) { f in
                    Text("\(f.label) (\(found.filter { f.matches($0, srs[$0.id], now: now) }.count))").tag(f)
                }
            }
            Picker("Sortieren", selection: $sort) {
                ForEach(CardSort.allCases, id: \.self) { Text($0.label).tag($0) }
            }
        } label: {
            HStack(spacing: 6) {
                Icon("sliders", size: 16)
                Text(filter == .all ? "Filter" : filter.label).font(.system(size: TextSize.base, weight: .medium))
            }
            .foregroundStyle(filter == .all ? Impala.text : Impala.accent)
            .padding(.horizontal, Space.s3)
            .frame(minHeight: 44)
            .background(filter == .all ? Impala.text.opacity(0.05) : Impala.activeTint,
                        in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        }
        .accessibilityLabel("Filtern und sortieren")
    }

    private func list(_ groups: [CardGroup], picked: CardInfo?, now: Date) -> some View {
        let cards = shell.cards
        return ScrollViewReader { proxy in
            List {
                ForEach(groups) { group in
                    if group.deck != deck {
                        Button { withAnimation(.smooth) { cards.view = .browse(deck: group.deck) } } label: {
                            Text(path(group.deck))
                                .font(.system(size: TextSize.sm, weight: .semibold))
                                .foregroundStyle(Impala.text)
                                .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                                .padding(.horizontal, Space.s3)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .cardListCell()
                    }
                    ForEach(group.cards, id: \.id) { c in
                        Button { pick = c.id } label: { CardListRow(card: c, selected: wide && c.id == picked?.id, now: now) }
                            .buttonStyle(.plain)
                            .cardListCell()
                            .id(c.id)
                            .swipeActions(edge: .trailing) {
                                Button(role: .destructive) { cards.run { try store.core.trashCard(id: c.id) } } label: {
                                    Label { Text("Löschen") } icon: { Icon("trash") }
                                }
                                Button { cards.run { try store.core.setCardSuspended(id: c.id, suspended: !c.suspended) } } label: {
                                    Label { Text(c.suspended ? "Fortsetzen" : "Aussetzen") } icon: { Icon("pause") }
                                }
                                .tint(Impala.warn)
                            }
                            .contextMenu {
                                MenuItem("Bearbeiten", icon: "pen") { edit(c) }
                                MenuItem(c.suspended ? "Fortsetzen" : "Aussetzen", icon: "pause") {
                                    cards.run { try store.core.setCardSuspended(id: c.id, suspended: !c.suspended) }
                                }
                                MenuItem("Löschen", icon: "trash", role: .destructive) { cards.run { try store.core.trashCard(id: c.id) } }
                            }
                    }
                }
                if groups.isEmpty && allCards != nil {
                    Text("Keine Karte gefunden.").font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).cardListCell()
                }
            }
            .listStyle(.plain)
            .environment(\.defaultMinListRowHeight, 44)
            .scrollContentBackground(.hidden)
            .scrollIndicators(.hidden)
            // Aus dem Diagramm gewählte Karte sichtbar machen.
            .onChange(of: stepped) { _, id in
                if let id { proxy.scrollTo(id) }
            }
            .onChange(of: allCards == nil) { _, loading in
                if !loading, let initialCard { proxy.scrollTo(initialCard, anchor: .center) }
            }
        }
    }

    /// Pfeiltasten wählen die nächste Karte (wie in der PWA).
    private func arrows(_ shown: [CardInfo], picked: CardInfo?) -> some View {
        func step(_ by: Int) {
            guard !shown.isEmpty else { return }
            let at = (shown.firstIndex { $0.id == picked?.id } ?? -1) + by
            let id = shown[min(max(at, 0), shown.count - 1)].id
            pick = id
            stepped = id
        }
        return ZStack {
            Button("") { step(1) }.keyboardShortcut(.downArrow, modifiers: [])
            Button("") { step(-1) }.keyboardShortcut(.upArrow, modifiers: [])
        }
        .hidden()
    }

    private func path(_ name: String) -> String {
        let rest = deck.map { String(name.dropFirst($0.count + Deck.sep.count)) } ?? name
        return rest.replacingOccurrences(of: Deck.sep, with: " / ")
    }
}
