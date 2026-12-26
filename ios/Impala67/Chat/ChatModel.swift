import Foundation
import Observation
import UIKit

/// Fehler eines Laufs. Ein Stopp ist keiner: Den vermerkt der Kern als Antwort im Verlauf.
struct ChatRunError: Equatable {
    let message: String
}

/// Wie viel vom Seitentext zuletzt mitging („Kontext: x von y Zeichen“).
struct ContextSent: Equatable {
    let pageId: String
    let sent: Int
    let total: Int
}

/// Zuletzt angezeigte Heftseite je Heft (Öffnen springt dorthin; Kontext und `view_heft_page` der KI).
/// Gerätewahl wie in der PWA (`impala67HeftPos`), bleibt über Neustarts erhalten.
@MainActor
// funktion: heft.letzte-seite
enum HeftLastPage {
    private static let key = "impala67HeftPos"
    static var index: [String: Int] = UserDefaults.standard.dictionary(forKey: key) as? [String: Int] ?? [:] {
        didSet { if index != oldValue { UserDefaults.standard.set(index, forKey: key) } }
    }
    /// Genaue Ansicht je Heft wie `impala67HeftView` der PWA: [Seitenindex, Mitte x und y als Bruchteil der
    /// Seite, Zoom relativ zur Passbreite]. Eigener Schlüssel, damit `index` eine reine Seitenzahl bleibt.
    // funktion: heft.letzte-ansicht
    private static let viewKey = "impala67HeftView"
    static var view: [String: [Double]] = UserDefaults.standard.dictionary(forKey: viewKey) as? [String: [Double]] ?? [:] {
        didSet { if view != oldValue { UserDefaults.standard.set(view, forKey: viewKey) } }
    }
    /// Zuletzt geöffnetes Heft (Seiten-ID), für den Profiler-Bericht.
    static var open: String?
}

/// KI-Chat (wie `AiChatViewModel.kt`): eins fürs KI-Panel (`ShellModel.chat`), eins je Chat-Tab
/// (`ShellModel.tabChat`), damit Panel und Tabs sich nicht gegenseitig den Verlauf überschreiben. Der Rust-Assistent (`AiAssistant.runAsync`) fährt die
/// Agent-Schleife mit Werkzeugen und speichert den Chat; hier landen nur seine Rückrufe im Zustand
/// (Entwurf, Gedankengang, Werkzeug, neue Einträge). Ein Lauf zur Zeit.
@MainActor @Observable
final class ChatModel {
    @ObservationIgnored private let core: ImpalaCore

    /// Offener Chat. Ein neuer Chat bekommt seine ID gleich (`startNewChat` der PWA); der Kern legt ihn mit der
    /// ersten Nachricht unter dieser ID an – auch wenn der erste Lauf scheitert, bleibt der Verlauf so erreichbar.
    private(set) var chatId = ChatModel.newId()
    private(set) var messages: [ChatMessage] = []
    /// Antwortentwurf des laufenden Laufs (ganzer bisheriger Text).
    private(set) var draft = ""
    private(set) var thinking = ""
    private(set) var tool: String?
    private(set) var running = false
    /// Antwort, die gerade umformuliert wird (sie wird bis zum neuen Text durch den Entwurf ersetzt).
    private(set) var refining: String?
    private(set) var error: ChatRunError?
    private(set) var contextSent: ContextSent?
    /// Seiten, deren Inhalt nicht mitgeht (✕ am Seitenkontext-Chip, `S.contextOff`).
    var contextOff: Set<String> = []
    /// Kurzer Hinweis („Antwort kopiert.“), verschwindet von selbst.
    var notice: String?
    /// Anhang der nächsten Nachricht (Bild, Datei, PDF, Heftseite).
    var attachment: ChatAttachment?
    /// Entwurf der Benutzereingabe (bleibt beim Tabwechsel erhalten).
    var inputDraft = ""
    /// ⌥Leertaste gedrückt: die sichtbare Eingabeleiste startet bzw. beendet das Diktat.
    var dictationRequest = false

    /// Live-Modelle aller Quellen (`S.availableModels`), 30 s zwischengespeichert wie in ai.js.
    private(set) var models: [AiModel] = []
    private(set) var modelsLoading = false
    private(set) var modelsChecked = false
    @ObservationIgnored private var modelsAt = Date.distantPast

    @ObservationIgnored private var assistant: AiAssistant?
    @ObservationIgnored private var assistantKey = ""
    @ObservationIgnored private lazy var listener = RunListener(self)
    @ObservationIgnored private lazy var platform = RunPlatform(core: core)
    @ObservationIgnored private var runPageId: String?
    /// Nachricht, die gerade bearbeitet wird: Sie und alles danach ist ausgeblendet und fällt erst mit dem Senden weg
    /// (wie in der PWA) – sonst wäre der Verlauf schon nach dem Antippen des Stifts auf allen Geräten verloren.
    @ObservationIgnored private var editing: String?
    private static let draftInterval: TimeInterval = 0.08
    @ObservationIgnored private var pendingDraft: String?
    @ObservationIgnored private var draftFlush: Task<Void, Never>?
    @ObservationIgnored private var draftPublishedAt = Date.distantPast

    init(core: ImpalaCore) {
        self.core = core
    }

    var settings: AiSettings { AiSettings.read(core) }

    // MARK: Senden

    /// Schickt eine Nachricht in den offenen (oder einen neuen) Chat; `activePageId`: geöffnete Seite als Kontext.
    func send(_ text: String, activePageId: String?) {
        let prompt = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !prompt.isEmpty || attachment != nil, !running else { return }
        error = nil
        let att = attachment
        attachment = nil
        var image: String?, textFile: AiFile?, pdfFile: AiFile?
        switch att?.kind {
        case .image(let url)?: image = url
        case .text(let f)?: textFile = f
        case .pdf(let f)?: pdfFile = f
        case nil: break
        }
        var mine = Self.message(role: "user", content: prompt)
        mine.image = image
        if let att { mine.extraJson = att.extraJson }
        messages.append(mine)
        resetLive()
        running = true
        runPageId = activePageId
        platform.begin()
        let request = AiRunRequest(
            chatId: chatId,
            text: prompt,
            image: image,
            textFile: textFile,
            pdfFile: pdfFile,
            activePageId: activePageId,
            heftPageIndex: activePageId.flatMap { HeftLastPage.index[$0] }.map { UInt32($0) },
            sendPageContext: activePageId.map { !contextOff.contains($0) } ?? false,
            anki: nil,
            useRag: false,
            utcOffsetMinutes: Int32(TimeZone.current.secondsFromGMT() / 60)
        )
        let assistant = makeAssistant()
        if let cut = editing {
            editing = nil
            save { Self.before($0, cut) }
            // Die Zusammenfassung kennt noch die alten Nachrichten.
            assistant.forgetChatState(chatId: chatId)
        }
        assistant.runAsync(request: request, listener: listener)
    }

    /// Stopp-Knopf: bricht den Lauf ab; eine offene Rückfrage endet ohne Antwort.
    func stop() {
        assistant?.cancel()
        _ = platform.respond(nil)
    }

    /// Antwort auf eine Rückfrage (blockiert den Lauf-Thread bis hierher).
    func answer(_ mid: String, option: String) {
        guard platform.respond(option) else { return }
        if let i = messages.firstIndex(where: { $0.mid == mid }) {
            messages[i].answered = true
            messages[i].answer = option
        }
    }

    /// Eine KI-Änderung (Karte `edit`) zurücknehmen.
    func undo(_ mid: String) {
        guard !running, !chatId.isEmpty else { return }
        do { try core.undoAiChange(chatId: chatId, messageId: mid) } catch { show("Rückgängig machen fehlgeschlagen: \(error.localizedDescription)") }
        reload()
    }

    /// Stift an einer Nutzernachricht: ihr Text und ihr Anhang kommen zurück ins Feld, sie und alles danach fällt mit dem Senden weg.
    /// Gesperrt, solange spätere KI-Änderungen nicht rückgängig gemacht sind.
    func editFrom(_ mid: String) -> String? {
        guard !running, let i = messages.firstIndex(where: { $0.mid == mid }) else { return nil }
        if messages[i...].contains(where: { $0.role == "edit" && $0.undone != true }) {
            show("Erst die späteren Seitenänderungen rückgängig machen, dann bearbeiten.")
            return nil
        }
        let text = messages[i].content ?? ""
        if let back = ChatAttachment.restored(from: messages[i]) { attachment = back }
        editing = mid
        messages = Array(messages[..<i])
        error = nil
        return text
    }

    /// „Anpassen“ einer Antwort: ersetzt sie an ihrer Stelle (Text kommt gestreamt als Entwurf).
    func refine(_ mid: String, _ mode: RefineOption) {
        guard !running, let idx = messages.firstIndex(where: { $0.mid == mid && $0.role == "assistant" }) else { return }
        let history: [[String: String]] = messages[...idx]
            .filter { $0.role == "user" || $0.role == "assistant" }
            .map { ["role": $0.role, "content": $0.content ?? ""] }
        let json = String(decoding: (try? JSONSerialization.data(withJSONObject: history)) ?? Data("[]".utf8), as: UTF8.self)
        running = true
        refining = mid
        clearDraft()
        let assistant = makeAssistant()
        let listener = listener
        let offset = Int32(TimeZone.current.secondsFromGMT() / 60)
        Task.detached {
            let result = Result<String, Error>(catching: { try assistant.refine(historyJson: json, instruction: mode.prompt, utcOffsetMinutes: offset, listener: listener) })
            await MainActor.run { self.finishRefine(mid, result) }
        }
    }

    private func finishRefine(_ mid: String, _ result: Result<String, Error>) {
        switch result {
        case .success(let text):
            let refined: ([ChatMessage]) -> [ChatMessage] = { all in
                var all = all
                if let i = all.firstIndex(where: { $0.mid == mid }) {
                    all[i].content = text
                    all[i].reasoning = nil
                }
                return all
            }
            messages = refined(messages)
            save(refined)
        case .failure(let e):
            if let f = e as? AiFailure, case .Aborted = f {} else { show("Anpassen fehlgeschlagen: \(Self.describe(e))") }
        }
        refining = nil
        finishRun()
    }

    // MARK: Chats

    /// Vorhandenen Chat öffnen (nicht während eines Laufs).
    func open(_ id: String) {
        guard !running else { return }
        if id != chatId || editing != nil { messages = core.chat(id: id)?.messages ?? [] }
        editing = nil
        chatId = id
        error = nil
    }

    /// Leeren Chat beginnen (nicht während eines Laufs).
    func newChat() {
        guard !running else { return }
        chatId = Self.newId()
        messages = []
        editing = nil
        error = nil
    }

    /// Chats löschen; den laufenden Chat nicht während seiner Antwort.
    func delete(_ ids: Set<String>) {
        let gone = ids.subtracting(running ? [chatId] : [])
        for id in gone { attempt("deleteChat", { try core.deleteChat(id: id) }) }
        if gone.contains(chatId) { chatId = Self.newId(); messages = []; editing = nil; error = nil }
    }

    /// Umbenennen; leerer Titel bleibt beim alten.
    func rename(_ id: String, _ title: String) {
        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !t.isEmpty, var chat = core.chat(id: id) else { return }
        chat.title = t
        _ = attempt("saveChat", { try core.saveChat(chat: chat) })
    }

    /// Fremde Änderung am offenen Chat (Sync) nachladen.
    func reloadIfIdle() {
        if !running { reload() }
    }

    // MARK: Modelle

    /// Modell-Liste neu holen, wenn sie älter als 30 s ist (Menü, Status-Chip, Einstellungen).
    func refreshModels(force: Bool = false) {
        guard !modelsLoading, force || Date().timeIntervalSince(modelsAt) > 30 else { return }
        modelsLoading = true
        let core = core
        let json = settings.providersJson
        Task.detached {
            let list = attempt("aiListModelsWith", { try core.aiListModelsWith(providersJson: json) })
            await MainActor.run {
                if let list { self.models = list; self.modelsAt = Date() }
                self.modelsLoading = false
                self.modelsChecked = true
            }
        }
    }

    /// Erreichbar, wenn die gewählte Quelle Modelle liefert (render.js `KI online`).
    var online: Bool? {
        guard modelsChecked, !modelsLoading else { return nil }
        let active = settings.activeId
        return models.contains { $0.providerId == active }
    }

    func select(_ m: AiModel) { AiSettings.select(core, providerId: m.providerId, model: m.id) }

    func setThinking(_ on: Bool) { AiSettings.patch(core, ["thinkingEnabled": on]) }

    func setThinkingMode(enabled: Bool, level: String? = nil) {
        var values: [String: Any] = ["thinkingEnabled": enabled]
        if let level { values["thinkingLevel"] = level }
        AiSettings.patch(core, values)
    }

    func toggleFavorite(_ model: AiModel) {
        AiSettings.toggleFavorite(model)
    }

    func show(_ text: String) {
        notice = text
        Task { try? await Task.sleep(for: .seconds(2.2)); if notice == text { notice = nil } }
    }

    // MARK: Rückrufe des Laufs (Hauptthread)

    /// Entwurf höchstens alle 80 ms an die Ansicht geben (ai.js: Stream-Render alle 80 ms); der letzte Stand
    /// kommt immer an (verzögert nachgereicht, vor einem Fehler/Abbruch sofort).
    fileprivate func onDraft(_ text: String) {
        let wait = Self.draftInterval - Date().timeIntervalSince(draftPublishedAt)
        if wait <= 0 {
            publishDraft(text)
            return
        }
        pendingDraft = text
        if draftFlush == nil {
            draftFlush = Task {
                try? await Task.sleep(for: .seconds(wait))
                if Task.isCancelled { return }
                flushDraft()
            }
        }
    }

    private func publishDraft(_ text: String) {
        pendingDraft = nil
        draftFlush?.cancel()
        draftFlush = nil
        draftPublishedAt = Date()
        draft = text
    }

    /// Wartenden Entwurf sofort veröffentlichen.
    private func flushDraft() {
        if let text = pendingDraft { publishDraft(text) }
    }

    /// Entwurf verwerfen (Antwort fertig oder neuer Lauf): kein nachgereichter Stand darf ihn wieder füllen.
    private func clearDraft() {
        pendingDraft = nil
        draftFlush?.cancel()
        draftFlush = nil
        draft = ""
    }
    fileprivate func onThinking(_ text: String) { thinking = text }
    fileprivate func onTool(_ name: String) { tool = name }

    fileprivate func onMessage(_ m: ChatMessage) {
        switch m.role {
        case "assistant": clearDraft(); thinking = ""
        case "thought": thinking = ""
        case "tool": tool = nil
        default: break
        }
        messages.append(m)
    }

    fileprivate func onFinished(_ o: AiOutcome) {
        chatId = o.chatId
        if let page = runPageId, let total = o.contextTotal {
            contextSent = ContextSent(pageId: page, sent: Int(o.contextSent ?? 0), total: Int(total))
        }
        finishRun()
        reload()
    }

    fileprivate func onFailed(_ message: String, aborted: Bool) {
        if !aborted {
            Profiler.shared.error("ai-error", message, name: "ai.chat")
            error = ChatRunError(message: message)
        }
        finishRun()
        reload()
    }

    // MARK: Intern

    private func resetLive() {
        clearDraft()
        thinking = ""
        tool = nil
    }

    private func finishRun() {
        resetLive()
        running = false
    }

    private func reload() {
        guard !chatId.isEmpty, let chat = core.chat(id: chatId) else { return }
        messages = editing.map { Self.before(chat.messages, $0) } ?? chat.messages
    }

    private static func before(_ list: [ChatMessage], _ mid: String) -> [ChatMessage] {
        Array(list.prefix { $0.mid != mid })
    }

    /// Gekürzten bzw. umformulierten Verlauf im Kern speichern, ausgehend vom dort gespeicherten Stand.
    private func save(_ change: ([ChatMessage]) -> [ChatMessage]) {
        guard !chatId.isEmpty, var chat = core.chat(id: chatId) else { return }
        chat.messages = change(chat.messages)
        _ = attempt("saveChat", { try core.saveChat(chat: chat) })
    }

    /// Einfache Antwort ohne Werkzeuge und Chat (`AI.complete` der PWA: Tagesartikel); läuft im Hintergrund.
    func complete(_ prompt: String, system: String?) async throws -> String {
        try await background { try $0.complete(prompt: prompt, system: system) }
    }

    /// KI-Aufgabe des Kerns außerhalb des Chats (z. B. Analyse des Wissensgraphen), im Hintergrund.
    func background<T: Sendable>(_ task: @escaping @Sendable (AiAssistant) throws -> T) async throws -> T {
        let a = makeAssistant()
        return try await Task.detached { try task(a) }.value
    }

    /// Der Assistent hält Zustand je Chat (Zusammenfassung, Werkzeuge); neu gebaut wird er nur, wenn sich
    /// Quellen, Schlüssel oder der Sync-Schlüssel ändern. Modell und Verhalten liest der Kern bei jedem Lauf.
    private func makeAssistant() -> AiAssistant {
        let s = settings
        let key = s.providersJson + "|" + s.syncKey
        if let assistant, key == assistantKey { return assistant }
        let options = AiOptions(
            providersJson: s.providersJson,
            providerId: nil,
            model: nil,
            thinkingEnabled: nil,
            customInstructions: nil,
            alwaysSendTools: nil,
            syncKey: s.syncKey.isEmpty ? nil : s.syncKey,
            workerUrl: nil
        )
        let a = AiAssistant(core: core, options: options, platform: platform, search: nil)
        assistant = a
        assistantKey = key
        return a
    }

    nonisolated static func newId() -> String { UUID().uuidString.lowercased() }

    static func describe(_ e: Error) -> String {
        guard let f = e as? AiFailure else { return e.localizedDescription }
        switch f {
        case .Busy: return "Eine KI-Antwort läuft bereits."
        case .Aborted: return "Abgebrochen."
        case .Timeout(let r), .Network(let r), .Other(let r): return r
        case .Http(_, let r, _): return r
        }
    }

    static func message(role: String, content: String?) -> ChatMessage {
        ChatMessage(
            mid: nil, role: role, content: content, model: nil, reasoning: nil, name: nil, detail: nil,
            error: nil, summary: nil, undone: nil, question: nil, options: nil, answered: nil,
            answer: nil, image: nil, extraJson: "{}"
        )
    }
}

/// Rückrufe des Kerns aus dem Lauf-Thread → Hauptthread (FIFO über die Haupt-Queue). Entwurf und
/// Gedankengang kommen bei jedem Token; sie werden je Durchlauf der Haupt-Queue zusammengefasst.
private final class RunListener: AiListener, @unchecked Sendable {
    private weak var model: ChatModel?
    private let lock = NSLock()
    private var draft: String?
    private var thinking: String?

    init(_ model: ChatModel) { self.model = model }

    private func main(_ f: @escaping @MainActor (ChatModel) -> Void) {
        let target = model
        DispatchQueue.main.async {
            MainActor.assumeIsolated { if let target { f(target) } }
        }
    }

    func onDraft(text: String) {
        let first = lock.withLock { () -> Bool in defer { draft = text }; return draft == nil }
        if first { main { m in if let t = self.lock.withLock({ () -> String? in defer { self.draft = nil }; return self.draft }) { m.onDraft(t) } } }
    }

    func onThinking(text: String) {
        let first = lock.withLock { () -> Bool in defer { thinking = text }; return thinking == nil }
        if first { main { m in if let t = self.lock.withLock({ () -> String? in defer { self.thinking = nil }; return self.thinking }) { m.onThinking(t) } } }
    }

    func onToolStarted(name: String) { main { $0.onTool(name) } }
    func onMessage(message: ChatMessage) { main { $0.onMessage(message) } }
    func onFinished(outcome: AiOutcome) { main { $0.onFinished(outcome) } }
    func onFailed(message: String, aborted: Bool) { main { $0.onFailed(message, aborted: aborted) } }
}

/// Was nur die App kann (`AiPlatform`): Rückfragen beantworten lassen (blockiert den Lauf-Thread bis
/// zur Antwort), Heftseiten als Bild liefern und Arbeitsblätter zeichnen.
private final class RunPlatform: AiPlatform, @unchecked Sendable {
    private let core: ImpalaCore
    private let lock = NSLock()
    private var waiting: DispatchSemaphore?
    private var reply: String?
    /// Stopp kam, bevor die Rückfrage wartete: Sie endet dann sofort, statt den Lauf-Thread ewig zu blockieren.
    private var cancelled = false

    init(core: ImpalaCore) { self.core = core }

    /// Vor jedem Lauf: ein Stopp aus dem vorigen Lauf gilt nicht mehr.
    func begin() { lock.withLock { cancelled = false } }

    func ask(question: String, options: [String]) -> String? {
        let sem = DispatchSemaphore(value: 0)
        let stopped = lock.withLock { () -> Bool in
            if cancelled { return true }
            waiting = sem
            reply = nil
            return false
        }
        if stopped { return nil }
        sem.wait()
        return lock.withLock { reply }
    }

    /// Beantwortet die offene Rückfrage (`nil` = abgebrochen); `false`, wenn keine offen ist.
    /// `nil` ohne offene Rückfrage merkt sich den Stopp für eine gleich folgende.
    func respond(_ answer: String?) -> Bool {
        lock.withLock {
            guard let w = waiting else {
                if answer == nil { cancelled = true }
                return false
            }
            reply = answer
            waiting = nil
            w.signal()
            return true
        }
    }

    func heftPageImage(pageId: String, pageIndex: UInt32) -> String? {
        let core = core
        let render = { () -> String? in
            MainActor.assumeIsolated {
                let ids = core.heftPageIds(pageId: pageId)
                guard ids.indices.contains(Int(pageIndex)),
                      let img = HeftThumbnail.render(core: core, pageId: pageId, heftPageId: ids[Int(pageIndex)], width: 1000, scale: 1),
                      let jpeg = img.jpegData(compressionQuality: 0.85) else { return nil }
                return "data:image/jpeg;base64," + jpeg.base64EncodedString()
            }
        }
        return Thread.isMainThread ? render() : DispatchQueue.main.sync(execute: render)
    }

    func runPage(html: String) -> String? { PageRunner.run(html) }
}
