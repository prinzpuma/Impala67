import SwiftUI

/// Stapelbaum der Seitenleiste (Pille „Karten“, `deckTreeHtml` der PWA, `DeskDecks.kt`): Unterstapel
/// eingerückt und einklappbar, Zähler für heute offene Karten. Antippen lernt den
/// Stapel, Halten öffnet das Stapelmenü (`deckMenuHtml`), Halten und Ziehen ordnet (`DeckDrop.swift`).
struct DeckTree: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Namespace private var highlight
    @State private var drops = 0

    var body: some View {
        let cards = shell.cards
        let entries = cards.entries
        let activeDeck = shell.cardsOpen ? cards.view.deck : nil
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 2) {
                    Button { shell.openCards(.decks) } label: {
                        Text("Alle Stapel")
                            .font(.system(size: TextSize.xs, weight: .semibold))
                            .foregroundStyle(Impala.text2)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    Spacer(minLength: 0)
                    Button { cards.dialog = .new } label: {
                        Icon("plus", size: 14)
                            .foregroundStyle(Impala.text2)
                            .frame(width: 26, height: 26)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Neuer Stapel")

                    Menu {
                        Button { cards.dialog = .new } label: {
                            Label { Text("Neuer Stapel") } icon: { Icon("plus") }
                        }
                        Divider()
                        Button { shell.openCards(.archive) } label: {
                            Label { Text("Archivierte Karten & Stapel") } icon: { Icon("archive") }
                        }
                    } label: {
                        Icon("dots", size: 14)
                            .foregroundStyle(Impala.text2)
                            .frame(width: 26, height: 26)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Weitere Optionen")
                }
                .padding(.leading, Space.s1)
                .padding(.top, Space.s2 + Space.s1)
                .padding(.bottom, Space.s1)
                // Keine eigene „Übersicht“-Zeile (die PWA hat keine): die Pille „Karten“ öffnet die Übersicht.
                if entries.isEmpty {
                    Text("Noch keine Stapel. Mit + legst du einen an.")
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text2)
                        .padding(.leading, Space.s2)
                        .padding(.vertical, Space.s1)
                }
                ForEach(entries) { e in
                    DeckTreeRow(
                        entry: e,
                        active: activeDeck == e.name,
                        ns: highlight,
                        onOpen: { shell.openCards(.review(deck: e.name)) },
                        onToggle: { withAnimation(.snappy(duration: 0.28)) { cards.toggle(e, store: store) } }
                    ) { DeckMenuItems(name: e.name, sidebar: true) }
                        .onDrag { TreeDragItem.deck.provider(e.name) } preview: {
                            TreeDragPreview(title: e.label) { Icon("layers", size: 14) }
                        }
                        .treeDrop(.deck, enabled: true, zones: true) { moved, zone in drop(moved, onto: e.name, zone) }
                }
            }
            .animation(.snappy(duration: 0.28), value: entries.map(\.id))
            .animation(.smooth(duration: 0.3), value: activeDeck)
        }
        .scrollIndicators(.hidden)
        // Freie Fläche und Kopf: oberste Ebene. Zeilen liegen davor und nehmen ihre Ablage selbst an.
        .treeDrop(.deck, enabled: true, zones: false) { moved, _ in drop(moved, onto: nil, .into) }
        .sensoryFeedback(.impact(weight: .medium), trigger: drops)
    }

    private func drop(_ moved: String, onto target: String?, _ zone: DropZone) {
        let done = withAnimation(.snappy(duration: 0.3)) { shell.cards.drop(moved, onto: target, zone: zone, core: store.core) }
        if done { drops += 1 }
    }
}

/// Stapelzeile (`.deck-tree-row`) wie die Seitenzeilen (`TreeRowLayout`), aktiv getönt.
private struct DeckTreeRow<MenuContent: View>: View {
    let entry: DeckEntry
    let active: Bool
    let ns: Namespace.ID
    let onOpen: () -> Void
    let onToggle: () -> Void
    @ViewBuilder let menu: () -> MenuContent

    var body: some View {
        HStack(spacing: Space.s1) {
            Group {
                if entry.hasKids { Chevron(open: !entry.collapsed, action: onToggle) } else { Color.clear }
            }
            .frame(width: 20, height: 20)
            Text(entry.label)
                .font(.system(size: TextSize.sm, weight: active ? .medium : .regular))
                .foregroundStyle(active ? Impala.text : Impala.text2)
                .lineLimit(1)
            Spacer(minLength: 0)
            if entry.today > 0 { DeckCount(value: entry.today) }
        }
        .padding(.trailing, 4)
        .treeRowLayout(depth: Int(entry.depth))
        .background {
            if active {
                RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                    .fill(Impala.activeTint)
                    .matchedGeometryEffect(id: "active", in: ns)
            }
        }
        .contentShape(RoundedRectangle(cornerRadius: Radius.sm))
        .onTapGesture(perform: onOpen)
        .contextMenu { menu() }
        .transition(.opacity.combined(with: .move(edge: .top)))
        .hoverEffect(.highlight)
    }
}

/// Zähler (`.deck-count`): heute offene Karten als schlichte Zahl, zählt weich (`numericText`).
private struct DeckCount: View {
    let value: UInt64

    var body: some View {
        Text("\(value)")
            .font(.system(size: TextSize.xs, weight: .semibold))
            .monospacedDigit()
            .contentTransition(.numericText(value: Double(value)))
            .foregroundStyle(Impala.accent)
            .padding(.horizontal, 6)
            .animation(.snappy, value: value)
    }
}

/// Stapelmenü (`deckMenuHtml` in anki-overview.js); „Standard“ lässt sich weder umbenennen noch löschen.
struct DeckMenuItems: View {
    let name: String
    /// In der Seitenleiste startet Antippen das Lernen; dort führt zusätzlich „Karten ansehen“ zur Liste.
    var sidebar = false
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let cards = shell.cards
        let standard = name == Deck.standard
        if sidebar { MenuItem("Karten ansehen", icon: "search") { shell.openCards(.browse(deck: name)) } }
        MenuItem("Neue Karte", icon: "plus") { cards.editor = CardEditorTarget(cardId: nil, deck: name) }
        MenuItem("Neuer Unterstapel", icon: "layers") { cards.dialog = .sub(parent: name) }
        Divider()
        if !standard { MenuItem("Umbenennen", icon: "pen") { cards.dialog = .rename(name) } }
        MenuItem("Lernoptionen", icon: "sliders") { cards.options = DeckOptionsTarget(deck: name) }
        MenuItem("Statistik", icon: "chart") { shell.openCards(.stats(deck: name)) }
        Divider()
        MenuItem("Archivieren", icon: "archive") {
            cards.run { try store.core.archiveDeck(name: name) }
            leave(name)
        }
        if !standard {
            MenuItem("In den Papierkorb", icon: "trash", role: .destructive) { cards.dialog = .trash(name) }
        }
    }

    /// Zeigt der Karten-Tab gerade diesen Stapel (oder einen Unterstapel), zurück zur Übersicht.
    private func leave(_ name: String) {
        if let d = shell.cards.view.deck, d == name || d.hasPrefix(name + Deck.sep) { shell.cards.view = .decks }
    }
}

/// Dialoge rund um Stapel (Name eingeben, Papierkorb) und Fehler des Kerns; einmal an der Shell.
struct DeckDialogsModifier: ViewModifier {
    let cards: CardsModel
    let core: ImpalaCore
    @State private var text = ""

    func body(content: Content) -> some View {
        content
            .alert(nameTitle, isPresented: binding(isName)) {
                TextField("Name", text: $text)
                Button("Abbrechen", role: .cancel) {}
                Button(confirmTitle) { commitName() }
                    .disabled(text.trimmingCharacters(in: .whitespaces).isEmpty)
            } message: {
                if cards.dialog == .new { Text("Unterstapel per „Eltern::Kind“") }
            }
            .alert("Stapel in den Papierkorb?", isPresented: binding(isTrash)) {
                Button("Abbrechen", role: .cancel) {}
                Button("In Papierkorb", role: .destructive) { commitTrash() }
            } message: {
                if case .trash(let n) = cards.dialog { Text("„\(n)“ samt Unterstapeln und allen Karten wandert in den Papierkorb.") }
            }
            .alert("Das hat nicht geklappt", isPresented: Binding(get: { cards.error != nil }, set: { if !$0 { cards.error = nil } })) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(cards.error ?? "")
            }
            .sheet(item: Binding(get: { cards.options }, set: { cards.options = $0 })) { t in
                DeckOptionsSheet(deck: t.deck).presentationSizing(.form)
            }
            .sheet(item: Binding(get: { cards.io }, set: { cards.io = $0 })) { mode in
                CardIoSheet(mode: mode).presentationSizing(.form)
            }
            .onChange(of: cards.dialog) {
                if case .rename(let n) = cards.dialog { text = Deck.label(n) } else { text = "" }
            }
    }

    private var isName: Bool {
        switch cards.dialog {
        case .new, .sub, .rename: true
        default: false
        }
    }

    private var isTrash: Bool {
        if case .trash = cards.dialog { true } else { false }
    }

    private func binding(_ on: Bool) -> Binding<Bool> {
        Binding(get: { on }, set: { if !$0 { cards.dialog = nil } })
    }

    private var nameTitle: String {
        switch cards.dialog {
        case .sub(let p): "Unterstapel von „\(Deck.label(p))“"
        case .rename: "Stapel umbenennen"
        default: "Neuer Stapel"
        }
    }

    private var confirmTitle: String {
        if case .rename = cards.dialog { "Umbenennen" } else { "Anlegen" }
    }

    private func commitName() {
        let name = text.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty, let dialog = cards.dialog else { return }
        cards.run {
            switch dialog {
            case .new: _ = try core.createDeck(name: name)
            case .sub(let p): _ = try core.createDeck(name: p + Deck.sep + name)
            case .rename(let from):
                let parent = Deck.parent(from)
                let to = try core.renameDeck(from: from, to: parent.isEmpty ? name : parent + Deck.sep + name)
                cards.follow(from: from, to: to)
            case .trash: break
            }
        }
        cards.dialog = nil
    }

    private func commitTrash() {
        guard case .trash(let name) = cards.dialog else { return }
        cards.run { try core.trashDeck(name: name) }
        if let d = cards.view.deck, d == name || d.hasPrefix(name + Deck.sep) { cards.view = .decks }
        cards.dialog = nil
    }
}
