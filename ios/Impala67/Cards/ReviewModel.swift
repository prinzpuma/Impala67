import Foundation
import Observation

/// Lernmodus wie `ReviewViewModel.kt` (`ankiStudyHtml`/app-click-anki.js der PWA). Planung, Intervalle
/// und FSRS liegen im Kern (`studyQueue`, `reviewPreview`, `reviewCard`); hier nur, welche Karte gerade
/// liegt und ob sie umgedreht ist. Die Karte bleibt bis zur Bewertung festgepinnt, auch wenn sich die
/// Warteschlange ändert (kein Wechsel mitten im Nachdenken).
@MainActor @Observable
final class ReviewModel {
    let deck: String?
    let mix: Bool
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
    /// Größte offene Kartenzahl dieser Sitzung (für den Fortschritt).
    private(set) var total = 0
    private(set) var canUndo = false
    /// Zählt jede Bewertung (Haptik); `lastGrade` sagt, welche.
    private(set) var graded = 0
    private(set) var lastGrade = 0
    var error: String?
    /// Selbsteinschätzung vor dem Aufdecken („sure“, „unsure“, „guess“).
    var confidence: String?
    /// Feynman-Modus: eigene Erklärung, Prüfung läuft, Rubrik der KI (gilt nur für die angezeigte Karte).
    var feynText = ""
    private(set) var checking = false
    private(set) var verdict: FeynmanVerdict?
    /// Lern-Hinweis nach einer Bewertung (Ehrlichkeit/Pause), Regeln im Kern (`StudyHints`).
    // funktion: lernen.lern-hinweise
    var hint: String?
    @ObservationIgnored private let hints = StudyHints()

    /// Zuletzt gemessene Denkzeit (Frage → Aufdecken) in Millisekunden.
    private(set) var thinkMs: Int64 = 0
    /// Zuletzt gemessene Bewertungszeit (Aufdecken → Bewertung) in Millisekunden.
    private(set) var gradeMs: Int64 = 0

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

    init(core: ImpalaCore, deck: String?, mix: Bool) {
        self.core = core
        self.deck = deck
        self.mix = mix
        refresh()
    }

    var remaining: Int { queue.map { Int($0.new + $0.learn + $0.review) } ?? 0 }
    var progress: Double { total == 0 ? 1 : min(1, max(0, 1 - Double(remaining) / Double(total))) }

    /// Ergebnis eines Hintergrund-Lesens (Warteschlange, anzuzeigende Karte, Intervall-Texte, Undo).
    private struct Loaded: Sendable {
        let queue: StudyQueue
        let next: CardInfo?
        let preview: [String]
        let canUndo: Bool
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
        let core = self.core, deck = self.deck, mix = self.mix, pin = pinned, offset = Deck.utcOffset
        Task {
            let loaded = await Task.detached(priority: .userInitiated) {
                Self.load(core: core, deck: deck, mix: mix, pin: pin, offset: offset)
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

    nonisolated private static func load(core: ImpalaCore, deck: String?, mix: Bool, pin: String?, offset: Int32) -> Loaded {
        let q = core.studyQueue(deck: deck, utcOffsetMinutes: offset, mix: mix)
        let keep = pin.flatMap { core.card(id: $0) }.flatMap { $0.trashed || $0.suspended || $0.archived ? nil : $0 }
        let next = keep ?? q.dueNow.first
        let preview = next.flatMap { card in attempt("reviewPreview", { try core.reviewPreview(cardId: card.id) }) } ?? []
        return Loaded(queue: q, next: next, preview: preview, canUndo: core.canUndoReview())
    }

    private func apply(_ loaded: Loaded) {
        let unpin = unpinWanted
        unpinWanted = false
        let next = loaded.next
        if unpin || next?.id != shownCardId {
            shownCardId = next?.id
            shownAt = Date().timeIntervalSince1970
            revealedAt = 0
            showBack = false
            feynText = ""
            verdict = nil
            confidence = nil
        }
        pinned = next?.id
        queue = loaded.queue
        card = next
        preview = loaded.preview
        total = max(total, remaining)
        canUndo = loaded.canUndo
    }

    /// Karte aufdecken („Antwort zeigen“); stoppt die Denkzeit (`thinkMs`).
    func flip() {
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
        let now = Date().timeIntervalSince1970
        let revealed = revealedAt > 0 ? revealedAt : now
        let think = max(0, min(300_000, Int64(((revealed - shownAt) * 1000).rounded())))
        let gradeTime = max(0, min(300_000, Int64(((now - revealed) * 1000).rounded())))
        self.thinkMs = think
        self.gradeMs = gradeTime
        let tele = reviewTelemetry(card: card, grade: grade, thinkMs: think, gradeMs: gradeTime)
        let id = card.id
        let signal = StudyReviewSignal(
            grade: UInt8(grade), thinkMs: think, pos: UInt32(graded),
            typed: !feynText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, distracted: false,
            helpers: verdict?.cardId == id, unsure: confidence == "unsure" || confidence == "guess")
        let hints = self.hints
        perform {
            try $0.reviewCard(cardId: id, grade: UInt8(grade))
            if let tele { _ = try? $0.dispatch(kind: "teleEvent", payloadJson: tele) }
            if let h = hints.onReview(core: $0, signal: signal) {
                Task { @MainActor [weak self] in self?.hint = h }
            }
            return nil
        } done: { [weak self] _ in
            self?.lastGrade = grade
            self?.graded += 1
        }
    }

    /// Kern-Aufruf im Hintergrund, danach neu lesen. `work` liefert optional die Karte, die danach
    /// liegen soll (Rückgängig); sonst kommt mit `unpin` die nächste fällige, ohne bleibt die angezeigte.
    private func perform(unpin: Bool = true, _ work: @escaping @Sendable (ImpalaCore) throws -> String?,
                         done: @escaping (String?) -> Void = { _ in }) {
        guard !busy else { return }
        busy = true
        loading = true
        let core = self.core
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try work(core) } }.value
            busy = false
            switch result {
            case .success(let pin):
                done(pin)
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

    /// Telemetrie für Lernstatistiken wie `TELE` in der PWA und `ReviewViewModel.kt` auf Android (JSON
    /// für `teleEvent`); auf dem Hauptthread gebaut, weil sie den Zustand der Sitzung liest.
    private func reviewTelemetry(card: CardInfo, grade: Int, thinkMs: Int64, gradeMs: Int64) -> String? {
        let cal = Calendar.current
        let now = Date()
        let hour = cal.component(.hour, from: now)
        let dow = cal.component(.weekday, from: now) - 1
        let typed = !feynText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        var data: [String: Any] = [
            "reviewId": UUID().uuidString.lowercased(),
            "cardId": card.id,
            "deck": card.deck,
            "grade": grade,
            "thinkMs": thinkMs,
            "gradeMs": gradeMs,
            "pos": graded,
            "hour": hour,
            "dow": dow,
            "typed": typed,
            "distracted": false,
            "timer": false,
        ]
        if verdict?.cardId == card.id {
            data["exp"] = ["feynman"]
        }
        if let conf = confidence {
            data["confidence"] = conf
        }
        let payload: [String: Any] = [
            "id": UUID().uuidString.lowercased(),
            "kind": "review",
            "data": data,
        ]
        guard let json = try? JSONSerialization.data(withJSONObject: payload) else { return nil }
        return String(data: json, encoding: .utf8)
    }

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
                let v = try await feynmanCheck(chat: chat, card: card, explanation: text)
                guard self.card?.id == card.id else { return }
                verdict = v
                flip()
            } catch {
                self.error = "KI nicht erreichbar — später erneut versuchen."
            }
        }
    }

    func suspend() {
        guard let card, !loading else { return }
        let id = card.id
        perform { try $0.setCardSuspended(id: id, suspended: true); return nil }
    }

    /// Letzte Bewertung zurücknehmen; die Karte kommt verdeckt wieder.
    func undo() {
        guard !loading else { return }
        // Nichts zurückzunehmen (`nil`): nur neu lesen, die angezeigte Karte bleibt.
        perform(unpin: false) { try $0.undoReview() }
    }
}
