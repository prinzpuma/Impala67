import Foundation
import Observation

/// Cloudflare Live-Sync (web/sync-cloudflare.js, `CloudSyncController.kt`): Der ganze Ablauf –
/// Abrufen, Verschlüsseln, Konflikte, Dateien – läuft im Rust-Kern (`CloudSync`); hier liegen nur
/// WebSocket (URLSession), Ping, Neuaufbau und Wiederholversuche. Läuft, solange die App sichtbar ist;
/// beim Zurückkehren holt ein Durchgang alles nach.
@MainActor @Observable
final class SyncController {
    typealias State = SyncUiState

    /// Zustand und Texte zum Stand der Verbindung (Kern, wie PWA und Android).
    private var view = syncUiView(phase: .notConfigured)
    var state: State { view.state }
    var label: String { view.label }
    var detail: String { view.detail }
    /// Fortschritt des laufenden Durchgangs (Etappe, Anteil 0…1).
    private(set) var progress: (label: String, fraction: Double)?
    private(set) var usage = ""

    /// Gekoppelt, wenn dieses Gerät einen Schlüssel hat (wie `DevicePrefs.cfSyncKey`).
    var isPaired: Bool { !deviceKey.isEmpty }
    var isActive: Bool { state != .disconnected && state != .error }

    /// Bis zu welcher lokalen seq alles hochgeladen ist; `nil`, wenn dieses Gerät nicht gekoppelt ist (backup-status.js).
    func uploadedSeq() -> UInt64? {
        guard isPaired else { return nil }
        return sync?.status().lastUploadedSeq ?? 0
    }

    @ObservationIgnored private let store: ImpalaStore
    @ObservationIgnored private var sync: CloudSync?
    @ObservationIgnored private var socket: URLSessionWebSocketTask?
    /// Der Server hat auf diesem WebSocket geantwortet; erst dann steht „Live verbunden“ da.
    @ObservationIgnored private var live = false
    /// Seit dem letzten Ping kam eine Nachricht (Pong).
    @ObservationIgnored private var heard = true
    @ObservationIgnored private var pingTask: Task<Void, Never>?
    @ObservationIgnored private var reconnectTask: Task<Void, Never>?
    @ObservationIgnored private var debounceTask: Task<Void, Never>?
    @ObservationIgnored private var reconnectAttempt: UInt32 = 0
    @ObservationIgnored private var foreground = false
    @ObservationIgnored private var running = false
    @ObservationIgnored private var pending = false
    @ObservationIgnored private var forceAll = false
    @ObservationIgnored private var listener: Listener?
    /// Zählt beendete Durchgänge (für `backgroundPass`).
    @ObservationIgnored private var passes = 0
    /// Laufender Verbindungsaufbau; gleichzeitige Aufrufe warten darauf statt einen zweiten zu starten.
    @ObservationIgnored private var connecting: Task<String?, Never>?

    private static let keyDefaults = "cfSyncKey"
    /// Zuletzt gesehener Schlüssel aus den Einstellungen (wie `DevicePrefs.cfSeenKey`).
    private static let seenKeyDefaults = "cfSeenKey"
    private static let backgroundTimeout: Duration = .seconds(25)
    private static let debounce: Duration = .milliseconds(1500)
    private static let maxRetries: UInt32 = 5

    private var deviceKey: String {
        get { UserDefaults.standard.string(forKey: Self.keyDefaults) ?? "" }
        set { UserDefaults.standard.set(newValue, forKey: Self.keyDefaults) }
    }

    /// Worker-URL und Schlüssel aus den Kern-Einstellungen (`cfUrl`, `cfSyncKey`, wie die PWA).
    var settings: (url: String, key: String) {
        let s = store.core.storedSettings()
        return (s.cfUrl, s.cfSyncKey)
    }

    init(store: ImpalaStore) {
        self.store = store
        usage = formatSyncUsage(bytes: 0)
        listener = Listener(owner: self)
        settingsChanged()
        watchSettings()
    }

    // MARK: - Lebenszyklus

    /// App sichtbar: verbinden, falls dieses Gerät gekoppelt ist.
    func onForeground() {
        foreground = true
        if isPaired { Task { await connect(key: deviceKey, url: settings.url) } }
    }

    /// App im Hintergrund: WebSocket schließen (Akku); der Kern bleibt verbunden.
    func onBackground() {
        foreground = false
        closeSocket()
    }

    // MARK: - Einstellungen

    /// „Verbinden“: prüft den Schlüssel, speichert URL und Schlüssel wie die PWA in den Einstellungen
    /// und auf dem Gerät, dann erster Durchgang. Liefert eine Fehlermeldung oder `nil`.
    func configure(url: String, key: String) async -> String? {
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        let url = url.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty else { return "Bitte gib einen Sync-Schlüssel ein oder generiere einen neuen." }
        disconnectInternal()
        if let error = await connect(key: key, url: url) { return error }
        deviceKey = key
        if let data = try? JSONSerialization.data(withJSONObject: ["cfUrl": url, "cfSyncKey": key]),
           let patch = String(data: data, encoding: .utf8) {
            attempt("updateSettings", { try store.core.updateSettings(patchJson: patch) })
        }
        return nil
    }

    /// „Trennen“: Der Schlüssel bleibt in den Einstellungen, das Gerät verbindet aber nicht mehr von selbst.
    func disconnect() {
        disconnectInternal()
        deviceKey = ""
        show(.disconnected)
    }

    /// Hauptknopf: verbindet neu, falls WebSocket oder Kern-Sync fehlen, und gleicht ab.
    func reconnectAndSync() {
        Task {
            await connect(key: deviceKey, url: settings.url)
            syncNow()
        }
    }

    /// Neuer Stand; Fortschritt gehört nur zum laufenden Durchgang.
    private func show(_ phase: SyncUiPhase) {
        view = syncUiView(phase: phase)
        progress = nil
    }

    /// Durchgang jetzt („Jetzt synchronisieren“, Server-Nachricht, lokale Änderung).
    func syncNow(all: Bool = false) {
        if all { forceAll = true }
        pending = true
        // Gekoppelt, aber der Kern-Sync läuft nicht (Start verpasst, Fehler beim Verbinden): erst
        // verbinden – `createSync` stößt danach selbst den Durchgang an.
        if sync == nil {
            if isPaired { Task { await connect(key: deviceKey, url: settings.url) } }
            return
        }
        if !running { Task { await runPasses() } }
    }

    /// „Cloud-Stand leeren“: alle Pakete und Dateien auf dem Server löschen, dann alles neu senden.
    func resetCloud() async -> String? {
        guard let sync else { return "Bitte zuerst verbinden." }
        do {
            try await Task.detached { try sync.resetCloud() }.value
            syncNow(all: true)
            return nil
        } catch {
            return Self.message(error)
        }
    }

    /// „Alles neu vom Server abrufen“: holt Events nach, die diesem Gerät fehlen (z. B. Heft-Striche,
    /// die die PWA zeigt, das iPad nicht). Löscht nichts. Liefert die Meldung für die Anzeige.
    func refetchAll() async -> String {
        guard let sync else { return "Bitte zuerst verbinden." }
        show(.syncing)
        do {
            let r = try await Task.detached { try sync.refetchAll() }.value
            show(.synced(live: live, conflicts: r.sync.conflicts))
            let message = r.added > 0
                ? "\(r.added) fehlende Änderungen nachgeholt (von \(r.fetched) abgerufenen)."
                : "Nichts gefehlt: alle \(r.fetched) Änderungen vom Server waren schon da."
            // Gehört in den Bericht: Fehlten Events, ist das ein Sync-Fehler, den man nachverfolgen muss.
            let detail = r.addedEvents.isEmpty ? "" : " Fehlend: " + r.addedEvents.joined(separator: "; ")
            Profiler.shared.error("sync-refetch", message + detail, name: r.added > 0 ? "missing-events" : "complete")
            return message
        } catch {
            fail(Self.message(error))
            return Self.message(error)
        }
    }

    /// Sync-Stand für den Profiler-Bericht.
    func diagnostics() -> [String: Any] {
        guard let s = sync?.status() else { return ["paired": isPaired, "connected": false] }
        return ["paired": isPaired, "connected": true, "state": "\(state)", "generation": s.generation,
                "lastSyncedSeq": s.lastSyncedSeq, "lastUploadedSeq": s.lastUploadedSeq, "detail": detail]
    }

    func newKey() -> String { (try? generateSyncKey()) ?? "" }

    /// Ein Durchgang aus dem Hintergrund (`BGTaskScheduler`), ohne WebSocket: nur wenn dieses Gerät
    /// gekoppelt ist. Wartet, bis der Durchgang fertig ist; `false` bei Fehler oder Zeitablauf.
    func backgroundPass() async -> Bool {
        guard isPaired else { return true }
        let before = passes
        if await connect(key: deviceKey, url: settings.url) != nil { return false }
        syncNow()
        let deadline = ContinuousClock.now + Self.backgroundTimeout
        while passes == before && ContinuousClock.now < deadline && !Task.isCancelled {
            try? await Task.sleep(for: .milliseconds(250))
        }
        return passes > before && state != .error
    }

    /// Hintergrundzeit abgelaufen: laufenden Durchgang abbrechen; im Vordergrund verbindet die App neu.
    func cancelBackgroundPass() {
        guard !foreground else { return }
        disconnectInternal()
    }

    // MARK: - Automatisch koppeln

    private func watchSettings() {
        withObservationTracking { _ = store.settingsRevision } onChange: { [weak self] in
            Task { @MainActor in
                self?.settingsChanged()
                self?.watchSettings()
            }
        }
    }

    /// Wie `autoConnect` in Android: Neuer Schlüssel in den Einstellungen (z. B. über Drive von einem
    /// anderen Gerät), dieses Gerät ist aber nicht gekoppelt → gleich verbinden. Ein schon bekannter
    /// Schlüssel (nach „Trennen“ oder beim ersten Start) verbindet nicht von selbst.
    private func settingsChanged() {
        let s = settings
        let defaults = UserDefaults.standard
        let seen = defaults.string(forKey: Self.seenKeyDefaults)
        guard seen != s.key else { return }
        defaults.set(s.key, forKey: Self.seenKeyDefaults)
        guard seen != nil, !s.key.isEmpty, !isPaired else { return }
        Task { _ = await configure(url: s.url, key: s.key) }
    }

    // MARK: - Intern

    /// Leitet den Schlüssel ab (PBKDF2, bis ~1 s, im Hintergrund), erster Durchgang, dann WebSocket.
    @discardableResult
    private func connect(key: String, url: String) async -> String? {
        if sync != nil {
            if foreground && socket == nil { openSocket() }
            return nil
        }
        if let connecting { return await connecting.value }
        let task = Task { await createSync(key: key, url: url) }
        connecting = task
        defer { if connecting == task { connecting = nil } }
        return await task.value
    }

    private func createSync(key: String, url: String) async -> String? {
        show(.connecting)
        let core = store.core
        let listener = self.listener
        do {
            let created = try await Task.detached(priority: .userInitiated) {
                try CloudSync(core: core, syncKey: key, workerUrl: url.isEmpty ? nil : url, listener: listener)
            }.value
            // „Trennen“ oder ein neuer Schlüssel kam dazwischen: Der alte darf sich nicht mehr verbinden.
            guard !Task.isCancelled else { return Self.message(SyncFailure.Stopped) }
            sync = created
            usage = created.status().usageText
            syncNow()
            if foreground { openSocket() }
            return nil
        } catch {
            let message = Self.message(error)
            guard !Task.isCancelled else { return message }
            Profiler.shared.error("sync-error", message, name: "cloudflare.configure")
            show(.setupFailed(reason: message))
            return message
        }
    }

    private func disconnectInternal() {
        closeSocket()
        reconnectTask?.cancel()
        debounceTask?.cancel()
        connecting?.cancel()
        connecting = nil
        sync?.stop()
        sync = nil
    }

    /// Ein Durchgang zur Zeit; Anfragen währenddessen werden zu einem weiteren zusammengefasst.
    // funktion: einstellungen.cloudflare-sync
    private func runPasses() async {
        running = true
        defer { running = false }
        while pending, let current = sync {
            pending = false
            show(.syncing)
            var attempt: UInt32 = 0
            // Gilt für alle Versuche dieses Durchgangs, nicht nur den ersten.
            let all = forceAll
            forceAll = false
            // Nach „Trennen“ oder neuem Schlüssel gehört ein auslaufender Durchgang nicht mehr zur Anzeige.
            while sync === current {
                do {
                    let report = try await Task.detached {
                        let done = Profiler.shared.begin("cloudflare.sync", thresholdMs: 500)
                        defer { done() }
                        return try current.sync(forceAll: all)
                    }.value
                    guard sync === current else { break }
                    show(.synced(live: live, conflicts: report.conflicts))
                    usage = current.status().usageText
                    passes += 1
                    break
                } catch SyncFailure.Stopped {
                    break
                } catch let SyncFailure.Failed(reason, status, retryable, quota) {
                    guard sync === current else { break }
                    if retryable && attempt < Self.maxRetries {
                        attempt += 1
                        let wait = syncRetryDelayMs(attempt: attempt)
                        show(.retrying(delayMs: wait))
                        try? await Task.sleep(for: .milliseconds(Int(wait)))
                        if sync === current { show(.syncing) }
                        continue
                    }
                    fail(reason, unreachable: retryable && status == nil, quota: quota)
                    passes += 1
                    break
                } catch {
                    guard sync === current else { break }
                    fail(Self.message(error))
                    passes += 1
                    break
                }
            }
        }
    }

    private func fail(_ message: String, unreachable: Bool = false, quota: Bool = false) {
        Profiler.shared.error("sync-error", message, name: "cloudflare.sync")
        show(.failed(reason: message, unreachable: unreachable, quota: quota))
    }

    private func openSocket() {
        guard let current = sync, let url = URL(string: current.wsUrl()) else { return }
        let task = URLSession.shared.webSocketTask(with: url)
        socket = task
        heard = true
        task.resume()
        task.send(.string(current.wsAuthMessage())) { _ in }
        if state != .syncing, state != .error { show(.connecting) }
        pingTask?.cancel()
        pingTask = Task { [weak self, weak task] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(Int(wsPingIntervalMs())))
                guard let self, let task, self.socket === task else { return }
                // Kein Pong seit dem letzten Ping (WLAN-Wechsel): Die Leitung ist tot, URLSession meldet das oft
                // erst nach Minuten. Während eines Durchgangs kann eine Antwort dagegen einfach warten.
                if !self.heard && self.state != .syncing { return self.lost(task) }
                self.heard = false
                task.send(.string(wsPingMessage())) { _ in }
            }
        }
        receive(task, current)
    }

    private func receive(_ task: URLSessionWebSocketTask, _ current: CloudSync) {
        task.receive { [weak self] result in
            Task { @MainActor in
                guard let self, self.socket === task else { return }
                // Erst eine Antwort heißt „Verbindung steht“. Schon beim Öffnen zurückgesetzt, wuchs die Pause
                // ohne Netz nie: alle 1–2 s ein neuer Versuch samt Durchgang.
                if case .success = result { self.reconnectAttempt = 0; self.heard = true }
                switch result {
                case .success(.string(let text)):
                    await self.handle(text, current)
                    // „Live verbunden“ erst mit der Antwort des Servers; vorher stand es auch ohne Netz da.
                    if self.socket === task, !self.live {
                        self.live = true
                        if self.state != .syncing { self.show(.live) }
                    }
                    self.receive(task, current)
                case .success:
                    self.receive(task, current)
                case .failure:
                    self.lost(task)
                }
            }
        }
    }

    private func handle(_ text: String, _ current: CloudSync) async {
        let action = try? await Task.detached { try current.handleServerMessage(text: text) }.value
        switch action {
        case .sync(let all): syncNow(all: all)
        case .rejected(let message):
            show(.rejected(reason: message))
            closeSocket()
        case .nothing, nil: break
        }
    }

    /// Verbindung weg (Netz, Server): mit wachsender Pause neu aufbauen, solange die App sichtbar ist.
    private func lost(_ task: URLSessionWebSocketTask) {
        guard socket === task else { return }
        closeSocket()
        guard foreground, sync != nil else { return }
        if state != .error, state != .syncing { show(.connecting) }
        reconnectAttempt += 1
        let delay = syncReconnectDelayMs(attempt: reconnectAttempt)
        reconnectTask?.cancel()
        reconnectTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(Int(delay)))
            guard let self, !Task.isCancelled, self.foreground, self.sync != nil, self.socket == nil else { return }
            self.openSocket()
            self.syncNow()
        }
    }

    private func closeSocket() {
        pingTask?.cancel()
        socket?.cancel(with: .normalClosure, reason: nil)
        socket = nil
        live = false
    }

    fileprivate func progressed(_ label: String, _ current: UInt64, _ total: UInt64) {
        progress = (label, total > 0 ? min(1, Double(current) / Double(total)) : 0)
    }

    /// Lokale Änderung: kurz bündeln, damit Tippen nicht jeden Buchstaben einzeln sendet. Solange im Heft
    /// geschrieben wird, wartet der Sync auf 3,5 s Ruhe (wie `sync-cloudflare.js` der PWA), damit er nicht
    /// mitten im Schreiben die Kern-Sperre belegt.
    fileprivate func changed() {
        debounceTask?.cancel()
        debounceTask = Task { [weak self] in
            try? await Task.sleep(for: Self.debounce)
            while !Task.isCancelled, HeftActivity.isWriting(within: Self.heftQuiet) {
                try? await Task.sleep(for: .milliseconds(500))
            }
            if !Task.isCancelled { self?.syncNow() }
        }
    }

    private static let heftQuiet: TimeInterval = 3.5

    private static func message(_ error: Error) -> String {
        switch error {
        case SyncFailure.InvalidKey(let reason): reason
        case let SyncFailure.Failed(reason, _, _, _): reason
        case SyncFailure.Stopped: "Sync abgebrochen."
        default: String(describing: error)
        }
    }
}

/// Rückrufe des Sync-Threads; reicht sie an den Hauptthread weiter und kehrt sofort zurück.
private final class Listener: SyncListener, @unchecked Sendable {
    private weak var owner: SyncController?
    init(owner: SyncController) { self.owner = owner }

    func onProgress(label: String, current: UInt64, total: UInt64) {
        Task { @MainActor [weak owner] in owner?.progressed(label, current, total) }
    }

    func onSyncNeeded() {
        Task { @MainActor [weak owner] in owner?.changed() }
    }
}
