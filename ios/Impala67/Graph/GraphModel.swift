import SwiftUI

/// Zustand des Wissensgraphen (web/graph.js, Android `GraphViewModel`): „Themen“ aus der KI-Analyse mit
/// Lernstand und „Seiten“ mit ihren Erwähnungen. Anordnung, Lernstand, Analyse und Bearbeiten liegen im Kern.
@MainActor @Observable
final class GraphModel {
    enum Mode: String, CaseIterable, Identifiable {
        case topics = "Themen", pages = "Seiten"
        var id: String { rawValue }
    }

    /// Meldung unter der Kopfzeile; `action` beschriftet den Knopf, der neu analysiert.
    struct Status: Equatable {
        var title: String
        var text = ""
        var busy = false
        var action: String?
    }

    /// Auswahl als ID, damit sie eine neue Karte übersteht.
    enum Picked: Equatable { case node(String), region(String) }

    /// Verbindungsfrage zu zwei verwandten Unterthemen.
    enum Synth: Equatable {
        case busy, failed(String), ready(GraphQuestion, saved: Bool)
    }

    private struct Loaded: Sendable {
        var map: GraphMap?
        var topics: [GraphTopicChoice] = []
        var stale = false
    }

    let camera = GraphCamera()
    private(set) var mode = Mode.topics
    private(set) var loaded = false
    private(set) var topics: [GraphTopicChoice] = []
    private(set) var picked: Picked?
    private(set) var synth: Synth?
    private(set) var status: Status?
    /// Wartende Verbindung: Der nächste Tipp wählt das Ziel.
    private(set) var linking: (from: String, prereq: Bool)?
    var filter: GraphKind?
    var query = ""
    var editing = false
    var draftTitle = ""
    var draftTopic = ""
    private var stale = false
    private var staleHidden = false
    private var analysing = false
    @ObservationIgnored private let store: ImpalaStore
    @ObservationIgnored private let chat: ChatModel

    init(store: ImpalaStore, chat: ChatModel) {
        self.store = store
        self.chat = chat
    }

    var map: GraphMap? { camera.map }
    var node: Int? {
        guard case .node(let id) = picked else { return nil }
        return map?.nodes.firstIndex { $0.id == id }
    }
    var region: Int? {
        guard case .region(let id) = picked else { return nil }
        return map?.regions.firstIndex { $0.id == id }
    }
    /// Laufende Meldung, sonst der Hinweis auf neue Lerninhalte.
    var shownStatus: Status? {
        if let status { return status }
        guard stale, !staleHidden, mode == .topics else { return nil }
        return Status(title: "Neue Lerninhalte", text: "Die Landkarte kennt sie noch nicht.", action: "Neu analysieren")
    }
    var focus: GraphFocus {
        let searching = filter != nil || !query.trimmingCharacters(in: .whitespaces).isEmpty
        return GraphFocus(node: node, region: region, hover: nil, match: searching ? { self.matches($0) } : nil)
    }

    func matches(_ n: GraphNode) -> Bool {
        let q = query.trimmingCharacters(in: .whitespaces)
        return (filter == nil || n.kind == filter)
            && (q.isEmpty || n.title.localizedCaseInsensitiveContains(q) || n.description.localizedCaseInsensitiveContains(q))
    }

    // MARK: Laden und Wählen

    func load() async {
        let mode = mode, core = store.core
        let next = await Task.detached(priority: .userInitiated) { () -> Loaded in
            if mode == .pages { return Loaded(map: core.pageMap()) }
            let now = Int64(Date.now.timeIntervalSince1970 * 1000)
            return Loaded(map: core.topicMap(nowMs: now), topics: core.graphTopics(), stale: core.graphIsStale())
        }.value
        guard !Task.isCancelled, mode == self.mode else { return }
        camera.show(next.map, keep: true)
        if mode == .topics { topics = next.topics; stale = next.stale }
        loaded = true
        // Umsortiert: Der gewählte Ort bleibt im Blick
        if let node { camera.toNode(node) } else if region == nil { picked = nil }
    }

    func show(_ next: Mode) {
        guard next != mode else { return }
        mode = next
        loaded = false
        camera.show(nil, keep: false)
        picked = nil
        synth = nil
        editing = false
        filter = nil
        query = ""
        status = nil
        linking = nil
    }

    /// Wählt aus und fliegt mit `fly` hin, sobald die Details aufgeklappt sind (erst dann stimmen die Ränder).
    func pick(_ next: Picked?, fly: Bool = false) {
        if let linking, let next {
            if case .node(let target) = next { finishLink(linking, target) }
            return
        }
        if next != picked { editing = false; synth = nil }
        picked = next
        guard fly else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(30))
            if let node { camera.toNode(node) } else if let region { camera.toRegion(region) }
        }
    }

    /// Schließt die Meldung und bricht dabei ein begonnenes Verbinden ab.
    func dismissStatus() {
        if status == nil { staleHidden = true }
        status = nil
        linking = nil
    }

    // MARK: KI

    func analyse() {
        guard !analysing else { return }
        analysing = true
        status = Status(title: "Analyse startet", busy: true)
        let progress = Progress { [weak self] title, text in
            Task { @MainActor in
                guard let self, self.analysing else { return }
                self.status = Status(title: title, text: text, busy: true)
            }
        }
        Task {
            defer { analysing = false }
            do {
                let done = try await chat.background { try $0.analyseGraph(listener: progress) }
                picked = nil
                let gaps = done.gaps > 0 ? ", " + count(done.gaps, "mögliche Lücke", "mögliche Lücken") : ""
                status = Status(title: "Landkarte aktualisiert", text: "\(count(done.skills, "Unterthema", "Unterthemen")) aus \(done.cards) Karten\(gaps).")
            } catch {
                status = Status(title: "Analyse fehlgeschlagen", text: ChatModel.describe(error), action: "Erneut versuchen")
            }
        }
    }

    /// Frage, die `a` und `b` verbindet, von der KI.
    func ask(_ a: GraphNode, _ b: GraphNode) {
        synth = .busy
        let first = a.title, second = b.title, from = Picked.node(a.id)
        Task {
            var answer: Synth
            do {
                answer = .ready(try await chat.background { try $0.graphQuestion(skillA: first, skillB: second) }, saved: false)
            } catch {
                answer = .failed("Fehlgeschlagen: " + ChatModel.describe(error))
            }
            if picked == from { synth = answer }
        }
    }

    // MARK: Bearbeiten

    func keepQuestion() {
        guard case .ready(let q, saved: false) = synth else { return }
        Task {
            let saved = await change("createCard") { try $0.createCard(front: "🧩 " + q.frage, back: q.antwort, deck: "Synthese", pageId: nil) }
            guard saved != nil else { return }
            if case .ready(q, saved: _) = synth { synth = .ready(q, saved: true) }
        }
    }

    func edit(_ n: GraphNode, topic: String) {
        draftTitle = n.title
        draftTopic = topic
        editing = true
    }

    func saveSkill(_ id: String) {
        let title = draftTitle, topic = draftTopic
        Task {
            if await change("graphSaveSkill", { try $0.graphSaveSkill(id: id, title: title, topicId: topic) }) != nil { editing = false }
        }
    }

    func startLink(prereq: Bool) {
        guard case .node(let id) = picked else { return }
        linking = (id, prereq)
        picked = nil
        editing = false
        status = Status(title: "Ziel antippen", text: prereq ? "Wofür ist das die Voraussetzung?" : "Womit ist das verwandt?")
    }

    private func finishLink(_ link: (from: String, prereq: Bool), _ target: String) {
        guard target != link.from else { return }
        linking = nil
        status = nil
        let from = link.from, prereq = link.prereq
        Task {
            guard let linked = await change("graphLink", { try $0.graphLink(from: from, to: target, prereq: prereq) }) else { return }
            picked = .node(linked ? target : from)
            if !linked { status = Status(title: "Verbindung nicht möglich", text: "Die beiden setzen sich sonst gegenseitig voraus.") }
        }
    }

    /// Änderung über die Schreib-Warteschlange; `nil` nach einem Fehler, der dann als Meldung steht.
    private func change<T: Sendable>(_ op: String, _ body: @escaping @Sendable (ImpalaCore) throws -> T) async -> T? {
        let core = store.core
        let result: T? = await withCheckedContinuation { done in
            ImpalaStore.writer.async { done.resume(returning: attempt(op, { try body(core) })) }
        }
        if result == nil { status = Status(title: "Speichern fehlgeschlagen") }
        return result
    }

    /// Fortschritt der Analyse; kommt aus dem Hintergrund.
    private final class Progress: GraphListener, @unchecked Sendable {
        private let handler: @Sendable (String, String) -> Void
        init(_ handler: @escaping @Sendable (String, String) -> Void) { self.handler = handler }
        func onStatus(title: String, text: String) { handler(title, text) }
    }
}

func count(_ n: UInt32, _ one: String, _ many: String) -> String { "\(n) " + (n == 1 ? one : many) }
