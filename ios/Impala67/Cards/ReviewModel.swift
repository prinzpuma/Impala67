import Foundation
import Observation

/// Lernmodus wie `ReviewViewModel.kt` (`ankiStudyHtml`/app-click-anki.js der PWA). Planung, Intervalle
/// und FSRS liegen im Kern (`studyQueue`, `reviewPreview`, `reviewCard`); hier nur, welche Karte gerade
/// liegt und ob sie umgedreht ist. Die Karte bleibt bis zur Bewertung festgepinnt, auch wenn sich die
/// Warteschlange ändert (kein Wechsel mitten im Nachdenken).
@MainActor @Observable
final class ReviewModel {
    let deck: String?
    /// Runde außer der Reihe (nil: normales Lernen) und mit wie vielen Karten sie begann.
    private(set) var practice: PracticeKind?
    private(set) var roundSize = 0
    /// Übrige Karten der Runde (`S.ankiCustomQueue`); nil = noch nicht geladen.
    private var round: [String]?
    /// Heute gelernt und nächster Termin, sobald keine Karte mehr liegt.
    private(set) var learned = 0
    private(set) var nextInDays: UInt32?
    @ObservationIgnored private let core: ImpalaCore

    private(set) var queue: StudyQueue?
    private(set) var card: CardInfo?
    /// Intervall-Texte der vier Knöpfe (Nochmal, Schwer, Gut, Einfach).
    private(set) var preview: [String] = []
    var showBack = false {
        didSet {
            if showBack && revealedAt == 0 {
                revealedAt = Date().timeIntervalSince1970
            }
        }
    }
    private(set) var canUndo = false
    /// Zählt jede Bewertung (Haptik); `lastGrade` sagt, welche.
    private(set) var graded = 0
    private(set) var lastGrade = 0
    var error: String?
    /// Feynman-Modus: eigene Erklärung, Prüfung läuft, Rubrik der KI (gilt nur für die angezeigte Karte).
    var feynText = ""
    private(set) var checking = false
    private(set) var verdict: FeynmanVerdict?

    /// Hinweis des Kerns zur letzten Bewertung (ehrlich bewerten, Pause); blendet sich selbst aus.
    private(set) var hint: String?
    @ObservationIgnored private var hintTask: Task<Void, Never>?
    /// Wievielte Karte der Sitzung (Rückgängig zählt zurück).
    @ObservationIgnored private var position = 0
    @ObservationIgnored private var leftApp = false

    @ObservationIgnored private var pinned: String?
    @ObservationIgnored private var busy = false
    /// Ob gerade im Hintergrund gelesen wird (Bewerten/Rückgängig gesperrt, alte Karte bleibt stehen).
    private(set) var loading = false
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var unpinWanted = false
    @ObservationIgnored private var debounce: Task<Void, Never>?
    @ObservationIgnored private var shownCardId: String?
    @ObservationIgnored private var shownAt: TimeInterval = 0
    @ObservationIgnored private var revealedAt: TimeInterval = 0

    init(core: ImpalaCore, deck: String?, practice: PracticeKind? = nil) {
        self.core = core
        self.deck = deck
        self.practice = practice
        refresh()
    }

    var remaining: Int { round?.count ?? queue.map { Int($0.new + $0.learn + $0.review) } ?? 0 }

    /// Ergebnis eines Hintergrund-Lesens (Warteschlange, anzuzeigende Karte, Intervall-Texte, Undo).
    private struct Loaded: Sendable {
        let queue: StudyQueue
        let next: CardInfo?
        let preview: [String]
        let canUndo: Bool
        let round: [String]?
        let learned: Int
        let nextInDays: UInt32?
    }

    /// Warteschlange im Hintergrund neu lesen (der Kern hat nur eine Sperre; auf dem Hauptthread würde
    /// jedes Lesen auf Sync/Checkpoint warten). `unpin` nimmt die nächste fällige statt der angezeigten
    /// Karte. Bleibt dieselbe Karte liegen, bleibt sie umgedreht (z. B. nach dem Bearbeiten). Bis das
    /// Ergebnis da ist, bleibt die alte Karte stehen; `loading` sperrt in der Zeit Bewerten und Rückgängig.
    func refresh(unpin: Bool = false) {
        if unpin {
            pinned = nil
            unpinWanted = true
        }
        debounce?.cancel()
        debounce = nil
        generation += 1
        let gen = generation
        // Nur eigene Aktionen (Bewerten, Aussetzen, Rückgängig) sperren; ein Lesen durch Sync soll die Knöpfe
        // nicht aufblitzen lassen (eine Bewertung währenddessen verwirft das laufende Lesen über `generation`).
        if unpin { loading = true }
        let core = self.core, deck = self.deck, pin = pinned, offset = Deck.utcOffset, practice = self.practice, round = self.round
        Task {
            let loaded = await Task.detached(priority: .userInitiated) {
                Self.load(core: core, deck: deck, pin: pin, offset: offset, practice: practice, round: round)
            }.value
            // Ein neueres Lesen hat dieses überholt: Ergebnis verwerfen.
            guard gen == generation else { return }
            loading = false
            apply(loaded)
        }
    }

    /// Kartenänderung von außen (Bearbeiten, Sync): höchstens alle 300 ms neu lesen.
    func cardsChanged() {
        debounce?.cancel()
        debounce = Task {
            try? await Task.sleep(for: .milliseconds(300))
            if Task.isCancelled { return }
            refresh()
        }
    }

    nonisolated private static func load(core: ImpalaCore, deck: String?, pin: String?, offset: Int32,
                                         practice: PracticeKind?, round: [String]?) -> Loaded {
        let q = core.studyQueue(deck: deck, utcOffsetMinutes: offset, mix: false)
        // Eigene Runden zeigen auch ausgesetzte Karten.
        func usable(_ id: String) -> CardInfo? {
            core.card(id: id).flatMap { $0.trashed || $0.archived || ($0.suspended && practice == nil) ? nil : $0 }
        }
        var ids = practice.map { round ?? core.practiceRound(deck: deck, kind: $0, utcOffsetMinutes: offset) }
        let keep = pin.flatMap(usable)
        if keep == nil {
            while let first = ids?.first, usable(first) == nil { ids?.removeFirst() }
        }
        let next = keep ?? (practice == nil ? q.dueNow.first : ids?.first.flatMap(usable))
        // Nur für die Fertig-Ansicht: heute gelernt und nächster Termin.
        let overview = next == nil ? core.cardsOverview(utcOffsetMinutes: offset) : nil
        let entry = overview?.decks.first { $0.name == deck }
        let preview = next.flatMap { card in attempt("reviewPreview", { try core.reviewPreview(cardId: card.id) }) } ?? []
        return Loaded(queue: q, next: next, preview: preview, canUndo: core.canUndoReview(), round: ids,
                      learned: Int(entry?.learnedToday ?? overview?.today.learned ?? 0),
                      nextInDays: entry == nil ? overview?.today.nextInDays : entry?.nextInDays)
    }

    private func apply(_ loaded: Loaded) {
        let unpin = unpinWanted
        unpinWanted = false
        let next = loaded.next
        if unpin || next?.id != shownCardId {
            shownCardId = next?.id
            shownAt = Date().timeIntervalSince1970
            leftApp = false
            revealedAt = 0
            showBack = false
            feynText = ""
            verdict = nil
        }
        pinned = next?.id
        queue = loaded.queue
        card = next
        preview = loaded.preview
        canUndo = loaded.canUndo
        if round == nil { roundSize = loaded.round?.count ?? 0 }
        round = loaded.round
        learned = loaded.learned
        nextInDays = loaded.nextInDays
    }

    /// Karte aufdecken („Antwort zeigen“); stoppt die Denkzeit.
    func flip() {
        LearningTracker.shared.poke() // auch per Tastatur eine Eingabe
        if !showBack {
            if revealedAt == 0 {
                revealedAt = Date().timeIntervalSince1970
            }
            showBack = true
        }
    }

    /// Bewertung 1 = Nochmal … 4 = Einfach. Speichert im Hintergrund: Der Kern hat eine Sperre, an der
    /// der Hauptthread sonst während eines Syncs wartet. Bis die nächste Karte da ist, sperrt `loading`.
    func grade(_ grade: Int) {
        guard let card, showBack, !busy, !loading else { return }
        let measured = measure(card), record = recording, offset = Deck.utcOffset
        let id = card.id
        perform {
            Outcome(hint: try $0.reviewCard(cardId: id, grade: UInt8(grade), measure: measured, record: record, utcOffsetMinutes: offset))
        } done: { [weak self] _ in
            self?.lastGrade = grade
            self?.graded += 1
            self?.position += 1
            // „Nochmal“ kommt am Ende der Runde wieder.
            self?.round?.removeAll { $0 == id }
            if grade == 1 { self?.round?.append(id) }
        }
    }

    /// Ergebnis eines Kern-Aufrufs: Karte, die danach liegen soll (Rückgängig), und ein Hinweis zum Anzeigen.
    private struct Outcome: Sendable {
        var pin: String?
        var hint: String?
    }

    private func show(_ text: String) {
        hint = text
        hintTask?.cancel()
        hintTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(5))
            if !Task.isCancelled { self?.hint = nil }
        }
    }

    /// Kern-Aufruf im Hintergrund, danach neu lesen. `work` liefert optional die Karte, die danach
    /// liegen soll (Rückgängig); sonst kommt mit `unpin` die nächste fällige, ohne bleibt die angezeigte.
    private func perform(unpin: Bool = true, _ work: @escaping @Sendable (ImpalaCore) throws -> Outcome,
                         done: @escaping (String?) -> Void = { _ in }) {
        guard !busy else { return }
        LearningTracker.shared.poke()
        busy = true
        loading = true
        let core = self.core
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try work(core) } }.value
            busy = false
            switch result {
            case .success(let outcome):
                let pin = outcome.pin
                done(pin)
                if let text = outcome.hint { show(text) }
                if let pin {
                    // Alte Karte bleibt bis zum Ergebnis stehen; `shownCardId = nil` setzt die Seite beim Anwenden zurück.
                    pinned = pin
                    shownCardId = nil
                }
                // `loading` bleibt bis zum Ergebnis gesetzt.
                refresh(unpin: unpin && pin == nil)
            case .failure(let e):
                loading = false
                self.error = CardsModel.reason(e)
            }
        }
    }

    /// Zeiten und Lernhilfen zur angezeigten Karte; Auswertung, Telemetrie und Hinweise macht der Kern.
    private func measure(_ card: CardInfo) -> CardMeasure {
        let now = Date().timeIntervalSince1970
        let revealed = revealedAt > 0 ? revealedAt : now
        return CardMeasure(
            thinkMs: Int64(((revealed - shownAt) * 1000).rounded()), gradeMs: Int64(((now - revealed) * 1000).rounded()),
            pos: UInt32(position), typed: !feynText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
            distracted: leftApp, exp: verdict?.cardId == card.id ? ["feynman"] : [])
    }

    /// App während der Karte verlassen: Die Denkzeit zählt dann nicht.
    func leaveApp() { leftApp = true }

    /// „Lernanalyse aufzeichnen“ (Einstellungen, Lernen); aus: nichts speichern, wie `TELE.log` der PWA.
    private var recording: Bool { UserDefaults.standard.object(forKey: "impala67Telemetry") as? Bool ?? true }

    /// Erklärung von der KI prüfen lassen, danach aufdecken (die Note wählt weiter der Lernende).
    func checkFeynman(chat: ChatModel) {
        guard let card, !checking else { return }
        guard !feynText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            error = "Erst erklären — tippen oder diktieren."
            return
        }
        checking = true
        let text = feynText
        Task {
            defer { checking = false }
            do {
                let v = try await FeynmanVerdict.check(chat: chat, card: card, explanation: text)
                logFeynman(v)
                guard self.card?.id == card.id else { return }
                verdict = v
                flip()
            } catch {
                self.error = "KI nicht erreichbar — später erneut versuchen."
            }
        }
    }

    /// `TELE.log("expEvent", …)` wie experimente.js `trackCard("feynman", …)`.
    private func logFeynman(_ v: FeynmanVerdict) {
        guard recording, let json = try? JSONSerialization.data(withJSONObject: [
            "feature": "feynman", "cardId": v.cardId, "note": Int(v.result.grade),
        ] as [String: Any]) else { return }
        let core = self.core, text = String(decoding: json, as: UTF8.self)
        Task.detached(priority: .utility) { try? core.logTelemetry(kind: "expEvent", dataJson: text) }
    }

    func suspend() {
        guard let card, !loading else { return }
        let id = card.id
        perform { try $0.setCardSuspended(id: id, suspended: true); return Outcome() } done: { [weak self] _ in
            self?.round?.removeAll { $0 == id }
        }
    }

    /// Letzte Bewertung zurücknehmen; die Karte kommt verdeckt wieder.
    func undo() {
        guard !loading else { return }
        // Nichts zurückzunehmen (`nil`): nur neu lesen, die angezeigte Karte bleibt.
        perform(unpin: false) { Outcome(pin: try $0.undoReview()) } done: { [weak self] id in
            guard let self, let id else { return }
            position = max(0, position - 1)
            guard round != nil else { return }
            round?.removeAll { $0 == id }
            round?.insert(id, at: 0)
        }
    }

    /// Neue Runde außer der Reihe („Heute Gelerntes“, „Alle Karten“).
    func startRound(_ kind: PracticeKind) {
        practice = kind
        round = nil
        refresh(unpin: true)
    }

    /// „Noch 10“: Ziel für heute erhöhen und weiterlernen.
    func more() {
        let deck = self.deck, offset = Deck.utcOffset
        perform { try $0.studyMore(deck: deck, utcOffsetMinutes: offset); return Outcome() }
    }
}
