import Foundation
import Observation
import UIKit

/// Ergebnis- oder Fehlermeldung eines Drive-Durchgangs für Toasts in der UI.
struct DriveNotice: Equatable {
    let id = UUID()
    let text: String
    let isError: Bool
}

/// Google-Drive-Backup (web/drive.js, `DriveController.kt`): Ablauf, Formate und Konflikte im Rust-Kern
/// (`DriveSync`); hier nur Anmeldung (`GoogleOAuth`), Token-Erneuerung und Timer. Wie Android erneuert
/// das iPad das Token still über das Refresh-Token im Schlüsselbund, solange die Zustimmung besteht.
@MainActor @Observable
final class DriveController {
    private(set) var connected = false
    /// Angemeldet gewesen, Google verlangt aber eine neue Zustimmung.
    private(set) var needsLogin = false
    private(set) var running = false
    private(set) var progress = ""
    /// Anteil 0…1 der laufenden Etappe; `nil`: unbestimmter Balken.
    private(set) var fraction: Double?
    /// Im laufenden Durchgang empfangene Bytes.
    private(set) var loadedBytes: UInt64 = 0
    private(set) var email = ""
    /// ISO-Zeit des letzten erfolgreichen Syncs.
    private(set) var lastOk: String?
    /// Letzte Meldung (Fehler oder Ergebnis), sonst leer.
    private(set) var message = ""
    /// Letzte Toast-Meldung (Fehler oder Abschluss eines bewussten Durchgangs).
    private(set) var lastNotice: DriveNotice?
    private(set) var storage: DriveStorage?

    /// Ohne iOS-Client-ID in `project.yml` lässt sich nicht anmelden.
    var hasClient: Bool { !GoogleOAuth.clientId.isEmpty }

    @ObservationIgnored private let store: ImpalaStore
    @ObservationIgnored private var drive: DriveSync?
    @ObservationIgnored private var intervalTask: Task<Void, Never>?
    @ObservationIgnored private var intervalUsed: UInt64 = 0
    @ObservationIgnored private let changeTimer = DriveChangeTimer()
    @ObservationIgnored private var changeTask: Task<Void, Never>?
    /// Während eines Durchgangs kam eine Änderung: danach erneut sichern.
    @ObservationIgnored private var syncAgain = false
    @ObservationIgnored private var foreground = false
    @ObservationIgnored private var tokens: DriveTokenStore!
    @ObservationIgnored private var listener: Progress?

    private static let connectedDefaults = "driveConnected"
    private static let emailDefaults = "driveEmail"

    init(store: ImpalaStore) {
        self.store = store
        tokens = DriveTokenStore { [weak self] in
            Task { @MainActor in self?.needsLogin = true }
        }
        listener = Progress(owner: self)
        email = UserDefaults.standard.string(forKey: Self.emailDefaults) ?? ""
        if UserDefaults.standard.bool(forKey: Self.connectedDefaults) {
            ensureDrive()
            refreshStatus()
        }
        store.onChanges = { [weak self] in self?.changed($0) }
    }

    // MARK: - Lebenszyklus

    /// App sichtbar: einmal syncen und den Intervall-Timer starten.
    func onForeground() {
        foreground = true
        guard connected else { return }
        Task { await sync(userInitiated: false) }
        startInterval()
    }

    /// Hintergrund: Timer anhalten, eigenes Änderungspaket noch hochladen (mit etwas Hintergrundzeit).
    func onBackground() {
        foreground = false
        intervalTask?.cancel()
        changeTask?.cancel()
        syncAgain = false
        guard let current = drive else { return }
        // Läuft die Zeit ab, bricht `stop` das Hochladen ab. Die Aufgabe endet dann sofort: Wer erst auf das
        // Hochladen wartet, dessen App beendet iOS.
        let time = BackgroundTime.begin("drive-flush") { current.stop() }
        Task.detached(priority: .utility) {
            _ = try? current.flushUpload()
            await time.end()
        }
    }

    // MARK: - Anmeldung

    /// Startet einen Anmeldeversuch; `nil`, wenn keine Client-ID hinterlegt ist.
    func loginAttempt() -> GoogleOAuth.Attempt? { GoogleOAuth.attempt() }

    /// Rücksprung von Google: Code tauschen, Konto lesen, erster Durchgang. Liefert eine Meldung bei Fehler.
    func finishLogin(callback: URL, attempt: GoogleOAuth.Attempt) async -> String? {
        do {
            let t = try await GoogleOAuth.exchange(callback: callback, attempt: attempt)
            tokens.remember(t)
        } catch GoogleOAuth.Failure.cancelled {
            let reason = "Anmeldung abgebrochen."
            emitNotice(reason, isError: true)
            return reason
        } catch GoogleOAuth.Failure.invalid(let reason) {
            emitNotice("Google Drive: \(reason)", isError: true)
            return reason
        } catch {
            let reason = error.localizedDescription
            emitNotice("Google Drive: \(reason)", isError: true)
            return reason
        }
        guard let current = ensureDrive(force: true) else {
            let reason = "Google-Anmeldung fehlgeschlagen."
            emitNotice(reason, isError: true)
            return reason
        }
        let fetched = (try? await Task.detached { try current.accountEmail() }.value) ?? nil
        let newEmail = fetched ?? ""
        // Anderes Konto: sonst gälte alles als schon hochgeladen (siehe `reset_state`).
        // Auch bei unbekanntem Konto: Später ließe sich der Wechsel nicht mehr erkennen, das Backup bliebe unvollständig.
        if !email.isEmpty && newEmail != email {
            _ = try? await Task.detached { try current.resetState() }.value
        }
        email = newEmail
        UserDefaults.standard.set(newEmail, forKey: Self.emailDefaults)
        UserDefaults.standard.set(true, forKey: Self.connectedDefaults)
        needsLogin = false
        Task { await sync() }
        if foreground { startInterval() }
        return nil
    }

    /// „Abmelden“: Tokens verwerfen und bei Google zurückziehen; Daten auf dem Gerät und in Drive bleiben.
    func logout() async {
        intervalTask?.cancel()
        changeTask?.cancel()
        syncAgain = false
        drive?.stop()
        drive = nil
        let token = DriveKeychain.refreshToken ?? tokens.forget()
        _ = tokens.forget()
        DriveKeychain.refreshToken = nil
        UserDefaults.standard.set(false, forKey: Self.connectedDefaults)
        connected = false
        needsLogin = false
        message = ""
        lastOk = nil
        storage = nil
        if let token { await GoogleOAuth.revoke(token) }
    }

    // MARK: - Sync

    /// Geltender Modus (`backup`: nur hochladen, `sync`: auch abholen) und ob „Sync“ wählbar ist
    /// (nur ohne Cloudflare-Schlüssel). `nil` ohne Drive-Verbindung.
    var modeInfo: DriveModeInfo? { drive?.mode() }

    /// Modus wählen (`driveMode` in den Einstellungen; mit Cloudflare-Schlüssel bleibt es beim Backup).
    func setMode(_ mode: String) {
        AiSettings.patch(store.core, ["driveMode": mode == "sync" ? "sync" : "backup"])
    }

    /// „Jetzt synchronisieren“ bzw. ein Timer-Durchgang. Läuft schon einer, passiert nichts.
    /// `restore`: „Aus Drive wiederherstellen“ – holt alles Fehlende, auch im Backup-Modus.
    func sync(restore: Bool = false, userInitiated: Bool = true) async {
        await run(restore: restore, storage: true, userInitiated: userInitiated)
    }

    /// `storage`: danach auch die Speicherbelegung neu abfragen (mehrere Anfragen an Drive).
    private func run(restore: Bool, storage: Bool, userInitiated: Bool) async {
        guard let current = ensureDrive(), !running else { return }
        let wasNeedsLogin = needsLogin
        running = true
        progress = ""
        fraction = nil
        loadedBytes = 0
        message = ""
        // Geladene Menge laufend zeigen: Ein großer Remote-Stand ist ein einziger langer Download.
        let ticker = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(1))
                let bytes = await Task.detached { current.status().loadedBytes }.value
                self?.loadedBytes = bytes
            }
        }
        let listener = self.listener
        do {
            let report = try await Task.detached(priority: .userInitiated) {
                try restore ? current.restore(progress: listener) : current.sync(progress: listener)
            }.value
            let clock = report.clockWarningMinutes.map { " · Geräteuhr weicht \($0) Minuten ab" } ?? ""
            let conflicts = report.conflicts > 0 ? " · \(report.conflicts) Konflikt(e)" : ""
            needsLogin = false
            message = report.label + conflicts + clock
            if userInitiated || report.clockWarningMinutes != nil {
                lastNotice = Self.notice(for: report, restore: restore)
            }
            // Konto nachtragen, falls es bei der Anmeldung unbekannt blieb: Nur damit fällt ein Kontowechsel auf.
            if email.isEmpty, let known = try? await Task.detached(operation: { try current.accountEmail() }).value {
                email = known
                UserDefaults.standard.set(known, forKey: Self.emailDefaults)
            }
        } catch DriveFailure.SessionExpired {
            needsLogin = true
            message = "Sitzung abgelaufen — bitte erneut anmelden."
            if userInitiated || !wasNeedsLogin {
                emitNotice("Google Drive: Sitzung abgelaufen — bitte erneut anmelden.", isError: true)
            }
        } catch DriveFailure.Stopped {
        } catch let DriveFailure.Failed(reason, _, offline) {
            message = offline ? "Offline · wartet" : reason
            if userInitiated {
                emitNotice(offline ? "Google Drive: offline — Änderungen warten." : "Google Drive fehlgeschlagen: \(reason)", isError: true)
            }
        } catch {
            let text = error.localizedDescription.isEmpty ? "Unbekannter Fehler." : error.localizedDescription
            message = text
            if userInitiated {
                emitNotice("Google Drive fehlgeschlagen: \(text)", isError: true)
            }
        }
        ticker.cancel()
        running = false
        progress = ""
        fraction = nil
        loadedBytes = 0
        refreshStatus(withStorage: storage)
        if syncAgain {
            syncAgain = false
            scheduleChangeSync(delayMs: 0)
        }
    }

    /// Wählbare Intervalle und der aktuelle Wert (`driveAutoSyncMinutes` in den Kern-Einstellungen).
    var intervalOptions: [DriveIntervalOption] { driveSyncIntervalOptions() }

    var intervalMinutes: UInt32 {
        get { UInt32(store.core.driveSyncIntervalMs() / 60_000) }
        set {
            if let data = try? JSONSerialization.data(withJSONObject: ["driveAutoSyncMinutes": newValue]),
               let patch = String(data: data, encoding: .utf8) {
                attempt("updateSettings", { try store.core.updateSettings(patchJson: patch) })
            }
        }
    }

    // MARK: - Intern

    @discardableResult
    private func ensureDrive(force: Bool = false) -> DriveSync? {
        if let drive { return drive }
        guard force || UserDefaults.standard.bool(forKey: Self.connectedDefaults) else { return nil }
        let created = DriveSync(core: store.core, tokens: tokens)
        drive = created
        connected = true
        return created
    }

    /// Änderung im Kern: „Nach jeder Änderung“ stellt den Bündel-Timer (Regeln im Kern), ein neues
    /// Intervall gilt sofort und nicht erst nach Ablauf des alten.
    private func changed(_ changes: Changes) {
        guard foreground, connected else { return }
        if changes.settings || changes.everything, store.core.driveSyncIntervalMs() != intervalUsed { startInterval() }
        let enabled = store.core.driveSyncAfterChange()
        switch changeTimer.onChanges(nowMs: Date.now.timeIntervalSince1970 * 1000, afterChangeEnabled: enabled, changes: changes) {
        case .cancel: changeTask?.cancel()
        case .ignore: break
        case .schedule(let delayMs): scheduleChangeSync(delayMs: delayMs)
        }
    }

    private func scheduleChangeSync(delayMs: UInt64) {
        changeTask?.cancel()
        changeTask = Task { [weak self] in
            var wait = delayMs
            while true {
                try? await Task.sleep(for: .milliseconds(Int(wait)))
                guard !Task.isCancelled, let self else { return }
                let editing = HeftActivity.isWriting(within: 1.5)
                guard case .wait(let next) = self.changeTimer.onTimer(nowMs: Date.now.timeIntervalSince1970 * 1000, editing: editing)
                else { break }
                wait = next
            }
            guard let self, self.foreground, self.connected, !self.needsLogin else { return }
            if self.running {
                // Der laufende Durchgang hat die Änderung vielleicht nicht mehr gelesen.
                self.syncAgain = true
            } else {
                // Eigener Auftrag: Die nächste Änderung stellt nur den Timer neu und bricht keinen Sync ab.
                Task { await self.run(restore: false, storage: false, userInitiated: false) }
            }
        }
    }

    private func startInterval() {
        intervalTask?.cancel()
        intervalUsed = store.core.driveSyncIntervalMs()
        intervalTask = Task { [weak self] in
            while !Task.isCancelled {
                guard let ms = self?.intervalUsed else { return }
                try? await Task.sleep(for: .milliseconds(Int(ms)))
                guard !Task.isCancelled, let self else { return }
                if self.foreground { await self.sync(userInitiated: false) }
            }
        }
    }

    private func emitNotice(_ text: String, isError: Bool) {
        lastNotice = DriveNotice(text: text, isError: isError)
    }

    private static func notice(for report: DriveReport, restore: Bool) -> DriveNotice {
        let base: String
        if restore {
            if report.imported > 0 {
                let changes = report.imported == 1 ? "1 Änderung" : "\(report.imported) Änderungen"
                base = "Google Drive: \(changes) wiederhergestellt."
            } else if report.filesDownloaded > 0 {
                let files = report.filesDownloaded == 1 ? "1 Datei" : "\(report.filesDownloaded) Dateien"
                base = "Google Drive: \(files) wiederhergestellt."
            } else {
                base = "Google Drive: keine Änderungen zum Wiederherstellen."
            }
        } else if report.imported > 0 && (report.uploaded > 0 || report.filesUploaded > 0) {
            let changes = report.imported == 1 ? "1 Änderung" : "\(report.imported) Änderungen"
            base = "Google Drive: gesichert, \(changes) übernommen."
        } else if report.imported > 0 {
            let changes = report.imported == 1 ? "1 Änderung" : "\(report.imported) Änderungen"
            base = "Google Drive: \(changes) übernommen."
        } else if report.uploaded > 0 || report.filesUploaded > 0 {
            base = "Google Drive: gesichert."
        } else if report.filesDownloaded > 0 {
            let files = report.filesDownloaded == 1 ? "1 Datei" : "\(report.filesDownloaded) Dateien"
            base = "Google Drive: \(files) übernommen."
        } else {
            base = "Google Drive: keine Änderungen."
        }
        var parts = [base]
        var isError = false
        if report.conflicts > 0 {
            parts.append(report.conflicts == 1 ? "1 Konflikt." : "\(report.conflicts) Konflikte.")
        }
        if let minutes = report.clockWarningMinutes {
            parts.append("Geräteuhr weicht \(minutes) Min ab — bitte Datum/Uhrzeit prüfen.")
            isError = true
        }
        return DriveNotice(text: parts.joined(separator: " "), isError: isError)
    }

    private func refreshStatus(withStorage: Bool = true) {
        guard let current = drive else { return }
        Task {
            let (status, info) = await Task.detached { (current.status(), withStorage ? (try? current.storageInfo()) : nil) }.value
            // `running` nicht übernehmen: der Wert ist beim Lesen schon veraltet.
            lastOk = status.lastOk
            if let info { storage = info }
        }
    }

    fileprivate func progressed(_ label: String, _ fraction: Double?) {
        progress = label
        self.fraction = fraction
    }
}

/// Fortschritt vom Drive-Thread; an den Hauptthread weiterreichen.
private final class Progress: DriveProgress, @unchecked Sendable {
    private weak var owner: DriveController?
    init(owner: DriveController) { self.owner = owner }

    func onProgress(label: String, fraction: Double?) {
        Task { @MainActor [weak owner] in owner?.progressed(label, fraction) }
    }
}
