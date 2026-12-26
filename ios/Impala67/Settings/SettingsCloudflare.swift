import Foundation
import PhotosUI
import SwiftUI
import UIKit

struct CloudflareSection: View {
    @Environment(SyncController.self) private var sync
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @State private var url = ""
    @State private var key = ""
    @State private var busy = false
    @State private var message: String?
    @State private var confirmReset = false
    @State private var scanning = false
    @State private var qrPhoto: PhotosPickerItem?
    @State private var showPairing = false
    /// Offene Sync-Konflikte; im Hintergrund gezählt (`.task` unten).
    @State private var conflicts = 0

    var body: some View {
        SettingsCardGroup(
            title: "Cloudflare Live-Sync",
            footnote: "Echtzeit-Synchronisierung über WebSockets mit Ende-zu-Ende-Verschlüsselung (AES-GCM 256-Bit). Den Schlüssel findest du in der PWA unter Einstellungen → Sync."
        ) {
            // Status-Zeile
            SettingsRow(
                title: sync.label,
                description: sync.detail,
                leading: { StatusIndicator(tone: syncTone) },
                trailing: {
                    if sync.isPaired {
                        HStack(spacing: Space.s2) {
                            let primary = syncUiButton(state: sync.state, configured: true)
                            Button(primary.label) { sync.reconnectAndSync() }
                                .settingsButton(.primary)
                                .disabled(!primary.enabled)
                            Button("Trennen", role: .destructive) { sync.disconnect() }
                                .settingsButton(.danger)
                        }
                    }
                }
            )

            if isInterrupted {
                SettingsDivider()
                Label(
                    "Lokale Änderungen bleiben gespeichert und werden automatisch nachgesendet.",
                    image: "i-alert"
                )
                .font(.system(size: TextSize.sm))
                .foregroundStyle(Impala.warn)
                .padding(.horizontal, Space.s4)
                .padding(.vertical, Space.s2)
            }

            if let p = sync.progress {
                SettingsDivider()
                VStack(alignment: .leading, spacing: Space.s1) {
                    ProgressView(value: p.fraction) {
                        Text(p.label).font(.system(size: TextSize.sm))
                    }
                }
                .padding(.horizontal, Space.s4)
                .padding(.vertical, Space.s2)
            }

            SettingsDivider()

            SettingsInputRow(title: "Worker-URL", description: "URL des Cloudflare Workers") {
                TextField("https://…workers.dev", text: $url)
                    .settingsInputStyle()
                    .textContentType(.URL)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }

            SettingsDivider()

            SettingsInputRow(title: "Sync-Schlüssel", description: "AES-GCM 256-Bit Verschlüsselung (E2EE)") {
                SecureField("Schlüssel", text: $key)
                    .settingsInputStyle()
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }

            SettingsDivider()

            VStack(spacing: 8) {
                HStack(spacing: Space.s2) {
                    if !sync.isPaired {
                        Button {
                            Task {
                                busy = true
                                message = await sync.configure(url: url, key: key)
                                busy = false
                            }
                        } label: {
                            if busy { ProgressView().frame(width: 50) } else { Text("Verbinden") }
                        }
                        .settingsButton(.primary)
                        .disabled(busy)

                        Button("Schlüssel erzeugen") {
                            key = sync.newKey()
                            message = "Neuer Sync-Schlüssel generiert. Kopiere ihn auf deine anderen Geräte!"
                        }
                        .settingsButton(.secondary)
                    }

                    Spacer()

                    if !key.isEmpty {
                        Button {
                            UIPasteboard.general.string = key
                            message = "Sync-Schlüssel in die Zwischenablage kopiert."
                        } label: {
                            Label("Schlüssel kopieren", image: "i-copy")
                        }
                        .settingsButton(.secondary)
                    }
                }

                HStack(spacing: Space.s2) {
                    Button {
                        scanning = true
                    } label: {
                        Label("QR-Code scannen", image: "i-camera")
                    }
                    .settingsButton(.secondary)
                    .disabled(busy || sync.state == .connecting || sync.state == .syncing)

                    PhotosPicker(selection: $qrPhoto, matching: .images) {
                        Label("QR aus Foto / Screenshot", image: "i-image")
                    }
                    .settingsButton(.secondary)
                    .disabled(busy || sync.state == .connecting || sync.state == .syncing)

                    Spacer()
                }

                if !url.trimmingCharacters(in: .whitespaces).isEmpty && !key.trimmingCharacters(in: .whitespaces).isEmpty {
                    HStack(spacing: Space.s2) {
                        Button {
                            showPairing = true
                        } label: {
                            Label("Gerät koppeln (QR-Code)", image: "i-phone")
                        }
                        .settingsButton(.secondary)

                        Spacer()
                    }
                }
            }
            .padding(.horizontal, Space.s4)
            .padding(.vertical, 10)

            if conflicts > 0 {
                SettingsDivider()
                Button {
                    shell.sheet = .conflicts
                } label: {
                    Label(ConflictText.homeAlert(conflicts), image: "i-alert")
                        .foregroundStyle(Impala.warn)
                }
                .padding(.horizontal, Space.s4)
                .padding(.vertical, Space.s2)
            }

            if let message {
                SettingsDivider()
                SettingsRow(title: "Hinweis", description: message)
            }
        }
        .task(id: [store.remoteRevision, store.pageMetaRevision]) {
            let core = store.core
            let next = await Task.detached(priority: .utility) { Int(core.conflictCount()) }.value
            if !Task.isCancelled { conflicts = next }
        }
        .onAppear {
            let s = sync.settings
            url = s.url
            key = s.key
        }
        .onChange(of: store.settingsRevision) {
            let s = sync.settings
            if !s.key.isEmpty { url = s.url; key = s.key }
        }
        .onChange(of: qrPhoto) { _, newItem in
            guard let newItem else { return }
            Task { await importQrPhoto(newItem) }
        }
        .sheet(isPresented: $scanning) {
            CfScannerSheet { scannedUrl, scannedKey in
                Task { await applyPairing(url: scannedUrl, key: scannedKey) }
            }
        }
        .sheet(isPresented: $showPairing) {
            CfPairingSheet(url: url.trimmingCharacters(in: .whitespaces), key: key.trimmingCharacters(in: .whitespaces))
        }

        // Cloud-Speicher
        SettingsCardGroup(
            title: "Cloud-Speicher",
            footnote: "Löscht den synchronisierten Datenstand auf dem Cloudflare-Server. Deine lokalen Daten auf diesem iPad bleiben vollständig erhalten."
        ) {
            SettingsRow(
                title: "Alles neu vom Server abrufen",
                description: "Holt Änderungen nach, die diesem iPad fehlen (z. B. Heft-Schrift, die nur die PWA zeigt). Löscht nichts."
            ) {
                Button {
                    Task {
                        busy = true
                        message = await sync.refetchAll()
                        busy = false
                    }
                } label: {
                    if busy { ProgressView() } else { Text("Abrufen") }
                }
                .settingsButton(.secondary)
                .disabled(!sync.isPaired || busy)
            }
            SettingsDivider()
            SettingsRow(
                title: "Verwendeter Speicherplatz",
                description: sync.usage
            ) {
                Button("Cloud-Stand leeren", role: .destructive) {
                    confirmReset = true
                }
                .settingsButton(.danger)
                .disabled(!sync.isPaired)
            }
        }
        .confirmationDialog("Cloud-Daten löschen", isPresented: $confirmReset, titleVisibility: .visible) {
            Button("Cloud leeren", role: .destructive) {
                Task { message = await sync.resetCloud() }
            }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Deine lokalen Daten auf diesem Gerät bleiben vollständig erhalten.")
        }
    }

    /// „Verbindung unterbrochen“ (`SyncPhase::Retrying`) oder „Offline · wartet“ (`SyncPhase::Offline`) vom Kern.
    private var isInterrupted: Bool {
        sync.label == "Verbindung unterbrochen" || sync.label == "Offline · wartet"
    }

    // funktion: einstellungen.cloudflare-zustand
    private var syncTone: StatusTone {
        if isInterrupted { return .warn }
        return switch sync.state {
        case .connected: .ok
        case .syncing, .connecting: .syncing
        case .error: .danger
        case .disconnected: .idle
        }
    }

    @MainActor
    private func applyPairing(url scannedUrl: String, key scannedKey: String) async {
        url = scannedUrl
        key = scannedKey
        message = "Kopplungscode erkannt. Verbinde…"
        busy = true
        let error = await sync.configure(url: scannedUrl, key: scannedKey)
        busy = false
        message = error == nil ? "Cloudflare-Sync erfolgreich gekoppelt!" : "Verbindung fehlgeschlagen. Bitte URL und Schlüssel prüfen."
    }

    @MainActor
    private func importQrPhoto(_ item: PhotosPickerItem) async {
        defer { qrPhoto = nil }
        busy = true
        message = "Analysiere Bild…"
        guard let data = try? await item.loadTransferable(type: Data.self) else {
            busy = false
            message = "Bild konnte nicht geladen werden."
            return
        }
        guard let text = await CfPairing.decodeQr(from: data) else {
            busy = false
            message = "Kein QR-Code im Bild gefunden."
            return
        }
        guard let pairing = parseSyncPairing(scanned: text) else {
            busy = false
            message = "Unbekannter QR-Code. Bitte einen gültigen Impala67-Kopplungslink wählen."
            return
        }
        await applyPairing(url: pairing.url, key: pairing.key)
    }
}
