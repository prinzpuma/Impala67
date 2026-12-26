import AuthenticationServices
import SwiftUI

/// Backup-Ampel und -Kachel am Kopf von „Sync & Backup“ (settings-renderer.js `backupStatusHtml`).
/// Zustand und Text kommen aus dem Rust-Kern (`driveBackupView`, `backupOverviewView`).
// funktion: einstellungen.backup-ampel, einstellungen.uebersicht-backup
struct BackupOverviewCard: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(SyncController.self) private var sync
    @Environment(DriveController.self) private var drive
    @AppStorage("impala67LastBackup") private var lastBackup = ""
    @State private var backupView: DriveBackupView?
    @State private var shareFile: SharedFile?
    @State private var exporting = false
    @State private var exportError: String?

    private var refreshKey: String {
        "\(sync.state)|\(sync.isPaired)|\(drive.connected)|\(drive.needsLogin)|\(drive.running)|\(drive.lastOk ?? "")|\(store.pagesRevision)|\(store.cardsRevision)|\(store.chatsRevision)|\(store.remoteRevision)|\(store.settingsRevision)|\(lastBackup)"
    }

    var body: some View {
        VStack(spacing: 0) {
            if let view = overview {
                SettingsCardGroup {
                    SettingsRow(
                        title: view.text,
                        leading: { StatusIndicator(tone: indicatorTone(view.tone)) },
                        trailing: { actionButton(for: view) }
                    )
                    if let exportError {
                        SettingsDivider()
                        SettingsRow(title: "Status", description: exportError)
                    }
                }
            }
        }
        .task(id: refreshKey) {
            let core = store.core
            let cfSeq = sync.uploadedSeq()
            let driveActive = drive.connected || drive.needsLogin
            let nowMs = Date().timeIntervalSince1970 * 1000
            let next = await Task.detached(priority: .utility) {
                driveBackupView(core: core, cloudflareUploadedSeq: cfSeq, driveActive: driveActive, nowMs: nowMs)
            }.value
            if !Task.isCancelled {
                backupView = next
            }
        }
        .sheet(item: $shareFile) { file in
            ShareSheet(items: [file.url])
        }
    }

    private var overview: BackupOverviewView? {
        guard let backupView else { return nil }
        let sinceLabel = backupView.unsafeSince.flatMap { iso in
            iso.isEmpty ? nil : (BackupDateFormat.saved(iso) ?? iso)
        }
        let lastExport = BackupDateFormat.exportTimestamp(lastBackup)
        return backupOverviewView(
            level: backupView.level,
            sinceLabel: sinceLabel,
            cloudflare: sync.isActive,
            drive: drive.connected || drive.needsLogin,
            lastDriveIso: drive.lastOk,
            lastDriveLabel: BackupDateFormat.saved(drive.lastOk),
            lastExportIso: lastExport.iso,
            lastExportLabel: lastExport.label,
            nowMs: Date().timeIntervalSince1970 * 1000
        )
    }

    @ViewBuilder
    private func actionButton(for view: BackupOverviewView) -> some View {
        switch view.action {
        case .now:
            Button(view.label ?? "Jetzt sichern") {
                sync.syncNow()
                if drive.connected {
                    Task { await drive.sync() }
                }
            }
            .settingsButton(.primary)
            .disabled(sync.state == .syncing || drive.running)
        case .export:
            Button {
                exportBackup()
            } label: {
                if exporting {
                    ProgressView()
                } else {
                    Text(view.label ?? "Backup erstellen")
                }
            }
            .settingsButton(.primary)
            .disabled(exporting)
        case .manage:
            EmptyView()
        }
    }

    private func indicatorTone(_ tone: DriveTone) -> StatusTone {
        if sync.state == .syncing || drive.running { return .syncing }
        switch tone {
        case .ok: return .ok
        case .warn: return .warn
        case .idle: return .idle
        }
    }

    private func exportBackup() {
        exporting = true
        exportError = nil
        Task {
            defer { exporting = false }
            do {
                shareFile = SharedFile(url: try await BackupExport.write(store))
            } catch {
                exportError = "Export-Fehler: \(error.localizedDescription)"
            }
        }
    }
}

/// Datumsformat und Parsen für Backup-Zeitstempel (ISO-8601 und lokales `de_DE`-Format aus `BackupExport`).
private enum BackupDateFormat {
    static func saved(_ iso: String?) -> String? {
        guard let date = parseIso(iso) else { return nil }
        return format(date)
    }

    static func exportTimestamp(_ raw: String) -> (iso: String?, label: String?) {
        let trimmed = raw
            .replacingOccurrences(of: "\u{00A0}", with: " ")
            .replacingOccurrences(of: "\u{202F}", with: " ")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return (nil, nil) }
        if let date = parseIso(trimmed) {
            return (trimmed, format(date))
        }
        let parser = DateFormatter()
        parser.locale = Locale(identifier: "de_DE")
        parser.timeZone = .current
        for pattern in ["dd.MM.yyyy, HH:mm", "dd.MM.yy, HH:mm", "dd.MM.yyyy HH:mm", "dd.MM.yy HH:mm"] {
            parser.dateFormat = pattern
            if let date = parser.date(from: trimmed) {
                return (ISO8601DateFormatter().string(from: date), raw)
            }
        }
        return (nil, nil)
    }

    private static func parseIso(_ iso: String?) -> Date? {
        guard let iso, !iso.isEmpty else { return nil }
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let date = formatter.date(from: iso) { return date }
        formatter.formatOptions = [.withInternetDateTime]
        return formatter.date(from: iso)
    }

    private static func format(_ date: Date) -> String {
        date.formatted(Date.FormatStyle()
            .day(.twoDigits).month(.twoDigits).year(.defaultDigits).hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)
            .locale(Locale(identifier: "de_DE")))
    }
}

/// Google-Drive-Backup (settings-renderer.js `driveContent`, Texte wie `SettingsDrive.kt`).
/// Ablauf im Kern; hier Anzeige, Anmeldung, Modus und „Automatisch sichern“.
// funktion: einstellungen.drive-meldungen
struct DriveSections: View {
    @Environment(DriveController.self) private var drive
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Environment(\.webAuthenticationSession) private var webAuth
    @State private var message: String?
    @State private var busy = false
    /// „Automatisch sichern“: 0 = nach jeder Änderung, sonst Minuten.
    @State private var automation: UInt32 = 0
    @State private var loaded = false

    var body: some View {
        let _ = store.settingsRevision
        let view = self.view

        // MARK: - Google Drive Status
        SettingsCardGroup(
            title: "Google Drive",
            footnote: "Drive nutzt den privaten App-Speicher. Anmelde-Tokens bleiben immer auf dem Gerät."
        ) {
            SettingsRow(
                title: view.title,
                description: view.detail,
                leading: { StatusIndicator(tone: tone(view)) },
                trailing: {
                    HStack(spacing: Space.s2) {
                        Button {
                            action()
                        } label: {
                            if busy {
                                ProgressView()
                            } else {
                                Text(buttonLabel).contentTransition(.interpolate)
                            }
                        }
                        .settingsButton(.primary)
                        .disabled(busy || drive.running || (!drive.hasClient && !(drive.connected && !drive.needsLogin)))

                        if drive.connected {
                            Button("Abmelden", role: .destructive) {
                                Task { await drive.logout() }
                            }
                            .settingsButton(.danger)
                        }
                    }
                }
            )

            if drive.running {
                SettingsDivider()
                VStack(alignment: .leading, spacing: Space.s1) {
                    let loaded = drive.loadedBytes > 0 ? String(format: "%.1f MB geladen", Double(drive.loadedBytes) / 1_000_000) : ""
                    let line = [drive.progress, loaded].filter { !$0.isEmpty }.joined(separator: " · ")
                    if let f = drive.fraction {
                        ProgressView(value: f) { Text(line).font(.system(size: TextSize.sm)) }
                    } else {
                        ProgressView { Text(line.isEmpty ? "Synchronisiere …" : line).font(.system(size: TextSize.sm)) }
                    }
                }
                .padding(.horizontal, Space.s4)
                .padding(.vertical, Space.s2)
            } else if !drive.message.isEmpty {
                SettingsDivider()
                SettingsRow(title: "Status", description: drive.message)
            }

            if !drive.hasClient {
                SettingsDivider()
                SettingsRow(
                    title: "Google Client-ID fehlt",
                    description: "Für die Google-Anmeldung fehlt in dieser App-Version die iOS-Client-ID (GOOGLE_IOS_CLIENT_ID in project.yml)."
                )
            }

            if let s = drive.storage, drive.connected {
                SettingsDivider()
                HStack(alignment: .center, spacing: Space.s3) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Verwendeter Drive-Speicher")
                            .font(.system(size: TextSize.base, weight: .semibold))
                            .foregroundStyle(Impala.text)
                        Text("\(bytes(s.appBytes)) im App-Ordner · \(bytes(s.usedBytes)) von \(s.limitBytes > 0 ? bytes(s.limitBytes) : "unbegrenzt") belegt")
                            .font(.system(size: TextSize.sm))
                            .foregroundStyle(Impala.text2)
                            .fixedSize(horizontal: false, vertical: true)
                        if s.limitBytes > 0 {
                            SettingsMeter(fraction: min(max(s.usedBytes / s.limitBytes, 0.02), 1.0))
                                .padding(.top, 4)
                        }
                    }
                    Spacer(minLength: Space.s2)
                }
                .frame(minHeight: 58)
                .padding(.horizontal, Space.s4)
                .padding(.vertical, 12)
            }

            if drive.connected && !drive.needsLogin {
                SettingsDivider()
                SettingsRow(item: "drive-restore") {
                    Button("Wiederherstellen") { Task { await drive.sync(restore: true) } }
                        .settingsButton(.secondary)
                        .disabled(drive.running)
                }
            }

            if let message {
                SettingsDivider()
                SettingsRow(title: "Hinweis", description: message)
            }
            SettingsDivider()
            if let info = drive.modeInfo {
                SettingsRow(
                    item: "drive-mode",
                    description: !info.selectable
                        ? "Cloudflare synchronisiert deine Geräte; Drive lädt nur hoch"
                        : info.mode == "sync" ? "Drive holt auch Änderungen anderer Geräte" : "Drive lädt nur hoch"
                ) {
                    Picker("Drive-Modus", selection: Binding(get: { info.mode }, set: { drive.setMode($0) })) {
                        Text("Nur sichern (Backup)").tag("backup")
                        Text("Synchronisieren").tag("sync")
                    }
                    .labelsHidden()
                    .pickerStyle(.menu)
                    .tint(Impala.text)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.sm))
                    .overlay(
                        RoundedRectangle(cornerRadius: Radius.sm)
                            .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                    )
                    .disabled(!info.selectable)
                }
                SettingsDivider()
            }
            SettingsRow(
                item: "drive-automation"
            ) {
                Picker("Automatisch sichern", selection: Binding(get: { automation }, set: { setAutomation($0) })) {
                    Text("Nach jeder Änderung").tag(UInt32(0))
                    ForEach(drive.intervalOptions, id: \.minutes) { Text($0.label).tag($0.minutes) }
                }
                .labelsHidden()
                .pickerStyle(.menu)
                .tint(Impala.text)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.sm))
                .overlay(
                    RoundedRectangle(cornerRadius: Radius.sm)
                        .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                )
            }
            .disabled(!loaded)

        }
        .sensoryFeedback(.success, trigger: drive.lastOk)
        .onChange(of: drive.lastNotice) { _, notice in
            guard let notice else { return }
            shell.showToast(notice.text, style: notice.isError ? .error : .success)
        }

        // Beim Erscheinen und bei jeder Einstellungsänderung genau einmal (Lesen im Hintergrund).
        .task(id: store.settingsRevision) { await loadSettings() }
    }

    private func loadSettings() async {
        let core = store.core
        let afterChange = await Task.detached(priority: .userInitiated) { core.storedSettings().driveSyncAfterChange }.value
        if Task.isCancelled { return }
        automation = afterChange ? 0 : drive.intervalMinutes
        loaded = true
    }

    private func setAutomation(_ minutes: UInt32) {
        automation = minutes
        AiSettings.patch(store.core, ["driveSyncAfterChange": minutes == 0])
        if minutes != 0, minutes != drive.intervalMinutes { drive.intervalMinutes = minutes }
    }

    /// Titel, Beschreibung und Punkt aus dem Kern (wie PWA und Android).
    private var view: DriveAccountView {
        driveAccountView(hasClient: drive.hasClient, connected: drive.connected, needsLogin: drive.needsLogin,
                         email: drive.email, lastOk: BackupDateFormat.saved(drive.lastOk) ?? "")
    }

    private var buttonLabel: String {
        driveActionState(hasClient: drive.hasClient, connected: drive.connected, needsLogin: drive.needsLogin).label
    }

    private func tone(_ view: DriveAccountView) -> StatusTone {
        if drive.running { return .syncing }
        switch view.tone {
        case .ok: return .ok
        case .warn: return .warn
        case .idle: return .idle
        }
    }

    private func action() {
        if drive.connected && !drive.needsLogin {
            Task { await drive.sync() }
            return
        }
        guard let attempt = drive.loginAttempt() else {
            message = "Keine Google Client-ID hinterlegt."
            shell.showToast("Keine Google Client-ID hinterlegt.", style: .error)
            return
        }
        Task {
            busy = true
            defer { busy = false }
            do {
                let callback = try await webAuth.authenticate(
                    using: attempt.url,
                    callback: .customScheme(GoogleOAuth.callbackScheme),
                    preferredBrowserSession: .shared,
                    additionalHeaderFields: [:]
                )
                let error = await drive.finishLogin(callback: callback, attempt: attempt)
                message = error ?? "Google Drive verbunden."
                if error == nil {
                    shell.showToast("Google Drive verbunden.", style: .success)
                }
            } catch let error as ASWebAuthenticationSessionError where error.code == .canceledLogin {
                message = "Anmeldung abgebrochen."
                shell.showToast("Anmeldung abgebrochen.", style: .error)
            } catch {
                message = error.localizedDescription
                shell.showToast("Google Drive: \(error.localizedDescription)", style: .error)
            }
        }
    }

    private func bytes(_ value: Double) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(value), countStyle: .file)
    }
}
