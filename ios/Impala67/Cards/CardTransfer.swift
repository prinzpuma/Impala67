import SwiftUI
import UniformTypeIdentifiers

/// Stapel-Optionen (extras.js `openDeckConf`): Tageslimits und Leech-Verhalten. `deck` nil = Standardwerte
/// aller Stapel („*“); Unterstapel erben von ihrem Eltern-Stapel. Vererbung und Speichern macht der Kern.
struct DeckOptionsSheet: View {
    let deck: String?
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var portion = 10
    @State private var newPerDay = 20
    @State private var revPerDay = 200
    @State private var leech = 8
    @State private var action = LeechAction.suspend
    @State private var error: String?

    var body: some View {
        NavigationStack {
            Form {
                // Die Tagesportion gilt für alle Stapel zusammen (synchronisierte Einstellung).
                if deck == nil {
                    Section {
                        Stepper(value: $portion, in: 0...9999) { row("Karten am Tag", portion) }
                    } footer: {
                        Text("Mehr zeigt die App nicht an. 0 heißt ohne Grenze.")
                    }
                }
                Section {
                    Stepper(value: $newPerDay, in: 0...9999) { row("Neue Karten pro Tag", newPerDay) }
                    Stepper(value: $revPerDay, in: 0...99999, step: 10) { row("Wiederholungen pro Tag", revPerDay) }
                } header: { Text("Tageslimits") }
                Section {
                    Stepper(value: $leech, in: 1...99) { row("Leech-Schwelle (Fehler bis zur Markierung)", leech) }
                    Picker("Leech-Aktion", selection: $action) {
                        Text("Karte aussetzen").tag(LeechAction.suspend)
                        Text("Nur markieren").tag(LeechAction.mark)
                    }
                } footer: {
                    Text("Unterstapel erben die Einstellungen ihres Eltern-Stapels; „*“ gilt für alle.")
                }
                if deck != nil {
                    Section {
                        Button("Auf geerbte Werte zurücksetzen", role: .destructive) {
                            run { try store.core.resetDeckConfig(deck: deck) }
                        }
                    }
                }
            }
            .navigationTitle("Stapel-Optionen — " + (deck ?? "Standardwerte (alle Stapel)"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Speichern") {
                        run {
                            try store.core.setDeckConfig(deck: deck, conf: DeckConfig(
                                newPerDay: UInt32(newPerDay), revPerDay: UInt32(revPerDay),
                                leechThreshold: UInt32(max(1, leech)), leechAction: action))
                            if deck == nil { try store.core.setDailyPortion(cards: UInt32(portion)) }
                        }
                    }
                }
            }
            .alert("Das hat nicht geklappt", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {
                Button("OK", role: .cancel) {}
            } message: { Text(error ?? "") }
        }
        .onAppear {
            let c = store.core.deckConfig(deck: deck)
            portion = Int(store.core.dailyPortion())
            newPerDay = Int(c.newPerDay)
            revPerDay = Int(c.revPerDay)
            leech = Int(c.leechThreshold)
            action = c.leechAction
        }
    }

    private func row(_ label: String, _ value: Int) -> some View {
        HStack {
            Text(label)
            Spacer()
            Text("\(value)").monospacedDigit().foregroundStyle(Impala.text2)
        }
    }

    private func run(_ block: () throws -> Void) {
        do {
            try block()
            dismiss()
        } catch {
            self.error = CardsModel.reason(error)
        }
    }
}

/// Import bzw. Export der Karteikarten (extras.js `openAnkiIo`): Textdatei (empfohlen) oder CSV/TSV
/// bzw. Anki-Text. Ein Anki-Paket (.apkg) gibt es auf dem iPad noch nicht.
struct CardIoSheet: View {
    let mode: CardIoMode
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var picking = false
    /// Geprüfte Datei; `known` = Karten daraus, die es schon gibt.
    @State private var parsed: (name: String, result: ParsedCards, known: Int)?
    /// Einlesen bzw. Anlegen läuft im Hintergrund.
    @State private var busy = false
    @State private var duplicates = false
    @State private var share: SharedFile?
    @State private var message: String?
    /// Karten für den Export; nil = wird noch gelesen.
    @State private var exportable: [PlainCard]?

    var body: some View {
        NavigationStack {
            Form {
                switch mode {
                case .exporting: exportSection
                case .importing: importSection
                }
            }
            // Einmal im Hintergrund lesen: Im `body` las jedes Neuzeichnen alle Karten auf dem Hauptthread.
            .task {
                guard mode == .exporting else { return }
                let core = store.core
                exportable = await Task.detached(priority: .userInitiated) { Self.activeCards(core) }.value
            }
            .navigationTitle(mode == .exporting ? "Karten exportieren" : "Karten importieren")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Schließen") { dismiss() } } }
            .fileImporter(isPresented: $picking, allowedContentTypes: [.plainText, .commaSeparatedText, .tabSeparatedText, .text]) { result in
                guard case .success(let url) = result else { return }
                read(url)
            }
            .sheet(item: $share) { ShareSheet(items: [$0.url]) }
            .alert("Karten", isPresented: Binding(get: { message != nil }, set: { if !$0 { message = nil } })) {
                Button("OK", role: .cancel) {}
            } message: { Text(message ?? "") }
        }
    }

    // MARK: Export

    @ViewBuilder private var exportSection: some View {
        let cards = exportable ?? []
        Section {
            Button("Textdatei") { export("impala67-karten.txt") { CardText.exportTxt(cards) } }
            Button("CSV") { export("impala67-karten.csv") { CardText.exportCsv(cards) } }
        } footer: {
            Text((exportable.map { Deck.cardsText($0.count) } ?? "Karten") + " ohne Papierkorb und Archiv. Die Textdatei lässt sich bearbeiten und wieder importieren.")
        }
        .disabled(exportable == nil || busy)
    }

    private func export(_ name: String, _ text: @escaping @Sendable () -> String) {
        busy = true
        Task {
            let data = await Task.detached(priority: .userInitiated) { Data(text().utf8) }.value
            busy = false
            guard let url = HeftExport.write(data, name: name) else {
                message = "Export fehlgeschlagen."
                return
            }
            share = SharedFile(url: url)
        }
    }

    /// Alle Karten ohne Papierkorb und Archiv.
    nonisolated static func activeCards(_ core: ImpalaCore) -> [PlainCard] {
        core.activePlainCards()
    }

    // MARK: Import

    @ViewBuilder private var importSection: some View {
        if let parsed {
            let r = parsed.result
            let decks = Set(r.cards.map(\.deck))
            let dup = parsed.known
            Section {
                LabeledContent("Datei", value: parsed.name)
                LabeledContent("Format", value: r.format)
                LabeledContent("Karten", value: "\(r.cards.count)")
                LabeledContent("Stapel", value: "\(decks.count)")
                LabeledContent("Duplikate", value: "\(dup)")
                if dup > 0 { Toggle("Duplikate ebenfalls importieren", isOn: $duplicates) }
            } header: { Text("Import prüfen") }
            if !r.errors.isEmpty {
                Section {
                    ForEach(r.errors.prefix(4), id: \.self) { Text($0).font(.system(size: TextSize.sm)) }
                } header: { Text("\(r.errors.count) Problem(e)") }
            }
            if !r.cards.isEmpty {
                Section {
                    ForEach(Array(r.cards.prefix(5).enumerated()), id: \.offset) { _, c in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(c.front).font(.system(size: TextSize.sm, weight: .semibold)).lineLimit(2)
                            Text(c.deck).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
                        }
                    }
                } header: { Text("Vorschau") }
            }
            Section {
                Button(busy ? "Importiere …" : "Importieren") { importCards(r.cards) }.disabled(r.cards.isEmpty || busy)
                Button("Andere Datei wählen …") { picking = true }.disabled(busy)
            }
        } else {
            Section {
                Button(busy ? "Lese …" : "Datei wählen …") { picking = true }.disabled(busy)
                Button("KI-Anweisung kopieren") {
                    UIPasteboard.general.string = CardText.aiPrompt
                    message = "KI-Anweisung kopiert."
                }
            } footer: {
                Text("Textdatei (empfohlen) oder CSV/TSV bzw. Anki-Text.")
            }
            Section {
                Text(CardText.formatExample).font(.system(size: TextSize.xs, design: .monospaced)).textSelection(.enabled)
            } header: { Text("TXT-Format") }
        }
    }

    /// Lesen und Prüfen im Hintergrund: Große Stapel hielten die Oberfläche sonst sekundenlang an.
    private func read(_ url: URL) {
        let core = store.core
        busy = true
        Task {
            let found = await Task.detached(priority: .userInitiated) { () -> (result: ParsedCards, known: Int)? in
                let scoped = url.startAccessingSecurityScopedResource()
                defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                guard let data = try? Data(contentsOf: url),
                      let text = String(data: data, encoding: .utf8) ?? String(data: data, encoding: .isoLatin1) else { return nil }
                let result = CardText.parse(text)
                return (result, Int(core.duplicateCount(cards: result.cards)))
            }.value
            busy = false
            guard let found else {
                message = "Datei konnte nicht gelesen werden."
                return
            }
            parsed = (url.lastPathComponent, found.result, found.known)
            duplicates = false
        }
    }

    private func importCards(_ cards: [PlainCard]) {
        let core = store.core
        let all = duplicates
        busy = true
        Task {
            let result = await Task.detached(priority: .userInitiated) {
                Result { try core.importCards(cards: cards, includeDuplicates: all) }
            }.value
            busy = false
            switch result {
            case .success(let n):
                parsed = nil
                message = "\(n) Karten in \(Set(cards.map(\.deck)).count) Stapel importiert."
            case .failure(let error):
                message = "Import fehlgeschlagen: " + CardsModel.reason(error)
            }
        }
    }
}

enum CardIoMode: String, Identifiable {
    case importing, exporting
    var id: String { rawValue }
}
