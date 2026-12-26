import Foundation
import SwiftUI
import UIKit

/// „App“: Speicher und Speicher-Kontrolle, App-Version, Entwickler und Löschen.
struct AppSection: View {
    @Environment(ImpalaStore.self) private var store
    /// Text der Speicher-Kontrolle bzw. Rückmeldung nach „Aufräumen“; `nil` = läuft gerade.
    @State private var checkText: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsPageHead(.app)

            // MARK: - Speicher und Version
            // funktion: einstellungen.speicher-kontrolle
            // Wie PWA und Android: Belegung und Speicher-Kontrolle mit „Aufräumen“; Prüfung,
            // Verdichten und alle Texte kommen aus dem Kern (`storageCheck`, `compactLocal`, `compactText`).
            SettingsCardGroup(title: "Speicher & Version") {
                SettingsRow(item: "storage", description: "\(AppInfo.storage) · \(checkText ?? "Wird geprüft …")") {
                    Button("Aufräumen") { compact() }
                        .settingsButton(.secondary)
                        .disabled(checkText == nil)
                }
                SettingsMeter(fraction: AppInfo.storageFraction)
                    .padding(.horizontal, Space.s4)
                    .padding(.bottom, 12)
                SettingsDivider()
                SettingsRow(item: "updates", description: "\(AppInfo.version) · Native iPad-App") {
                    StatusIndicator(tone: .ok)
                }
            }
            .task { await check() }

            // MARK: - Profiler
            ProfilerSection()

            // MARK: - Löschen (bewusst ganz unten und zugeklappt, damit niemand beim Scrollen hineinläuft)
            DangerZoneGroup()
        }
    }

    /// Zeile „Speicher-Kontrolle“ (liest alle Bild-Events einmal, darum erst beim Öffnen).
    private func check() async {
        let core = store.core
        let result = await Task.detached(priority: .utility) { Result { try core.storageCheck().text } }.value
        checkText = (try? result.get()) ?? "Speicher konnte nicht geprüft werden."
    }

    /// „Aufräumen“: verdichtet sofort und gibt freien Platz zurück (Kern: `compact_local` + `reclaim`).
    private func compact() {
        checkText = nil
        let core = store.core
        let before = AppInfo.storageBytes
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try core.compactLocal() } }.value
            switch result {
            case .success(let dropped):
                checkText = compactText(dropped: dropped, freedBytes: UInt64(max(before - AppInfo.storageBytes, 0)))
            case .failure(let error):
                checkText = "Aufräumen fehlgeschlagen: \(error.localizedDescription)"
            }
        }
    }
}

/// „Für Entwickler → Performance-Profiler“ wie die PWA: Schalter, Umfang, Einträge (neueste zuerst), Kopieren,
/// Teilen, Löschen in aufklappbarer SettingsDisclosure.
// funktion: einstellungen.profiler-alle
private struct ProfilerSection: View {
    @State private var isExpanded = false
    @State private var enabled = Profiler.shared.isEnabled
    @State private var mode = Profiler.shared.mode
    @State private var records: [Profiler.Record] = Profiler.shared.snapshot()
    @State private var share: SharedFile?
    @State private var copied = false

    var body: some View {
        SettingsCardGroup(
            footnote: mode == .all
                ? "Alle Messpunkte: sämtliche gemessenen Vorgänge (auch unterhalb der Schwelle) sowie Hänger und Fehler. Alles bleibt auf diesem iPad."
                : "Nur Probleme: Hänger über 100 ms, Fehler des Kerns, Sync- und KI-Fehler, langsamer Start. Alles bleibt auf diesem iPad."
        ) {
            SettingsDisclosure(
                title: "Für Entwickler",
                subtitle: "Profiler, MCP-Live-Bridge und Rohdaten",
                badge: enabled ? "Aktiv" : nil,
                isExpanded: $isExpanded
            ) {
                SettingsSwitchRow(
                    item: "performance-profiler",
                    isOn: Binding(
                        get: { enabled },
                        set: {
                            enabled = $0
                            Profiler.shared.setEnabled($0)
                        }
                    )
                )

                if enabled {
                    SettingsDivider()
                    SettingsRow(
                        title: "Umfang",
                        description: mode == .all
                            ? "Alle gemessenen Vorgänge – auch schnelle unterhalb der Schwelle."
                            : "Nur Hänger, Fehler und langsame Vorgänge."
                    ) {
                        SettingsSegmented(
                            options: Profiler.Mode.allCases.map { ($0, $0.label) },
                            selection: Binding(
                                get: { mode },
                                set: { next in
                                    mode = next
                                    Profiler.shared.setMode(next)
                                }
                            )
                        )
                    }
                }

                SettingsDivider()
                DevBridgeRow()
                SettingsDivider()
                LearningExportRow()

                if enabled || !records.isEmpty {
                    SettingsDivider()
                    if records.isEmpty {
                        SettingsRow(
                            title: mode == .all ? "Keine Messpunkte" : "Keine Auffälligkeiten",
                            description: mode == .all
                                ? "Bisher wurden keine Vorgänge, Hänger oder Fehler erfasst."
                                : "Bisher traten keine Hänger oder Fehler auf."
                        )
                    } else {
                        ForEach(records.prefix(40)) { r in
                            ProfilerRow(record: r)
                            SettingsDivider()
                        }
                    }

                    HStack {
                        Button(copied ? "Kopiert" : "Kopieren") {
                            UIPasteboard.general.string = Profiler.shared.report()
                            copied = true
                        }
                        .settingsButton(.secondary)

                        Button("Teilen") {
                            share = SharedFile(url: Profiler.shared.reportFile())
                        }
                        .settingsButton(.secondary)

                        Button("Aktualisieren") {
                            reload()
                        }
                        .settingsButton(.secondary)

                        Spacer()

                        Button("Löschen", role: .destructive) {
                            Profiler.shared.clear()
                            reload()
                        }
                        .settingsButton(.danger)
                        .disabled(records.isEmpty)
                    }
                    .padding(.horizontal, Space.s4)
                    .padding(.vertical, Space.s3)
                }
            }
        }
        .onAppear(perform: reload)
        .onChange(of: isExpanded) { _, open in if open { reload() } }
        .onChange(of: enabled) { _, _ in reload() }
        .onReceive(NotificationCenter.default.publisher(for: Profiler.didChangeNotification)) { _ in
            mode = Profiler.shared.mode
            if isExpanded { reload() }
        }
        .sheet(item: $share) { ShareSheet(items: [$0.url]) }
    }

    private func reload() {
        mode = Profiler.shared.mode
        records = Profiler.shared.snapshot()
        copied = false
    }
}

/// Kopplungs-Code (Bonjour) oder Adresse des MCP-Servers im WLAN (`node mcp/lan-setup.mjs`); leer = aus.
private struct DevBridgeRow: View {
    @State private var url = DevBridge.shared.url

    var body: some View {
        let bridge = DevBridge.shared
        SettingsInputRow(item: "mcp-bridge", description: status(bridge)) {
            TextField("Kopplungs-Code oder ws://…", text: $url)
                .settingsInputStyle()
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .onSubmit { bridge.url = url }
                .onDisappear { if url != bridge.url { bridge.url = url } }
        }
    }

    private func status(_ bridge: DevBridge) -> String {
        switch bridge.state {
        case .off: "Aus – Code vom PC eintragen"
        case .connecting: "Suche PC im WLAN …"
        case .connected: bridge.connectedHost.map { "Verbunden (\($0))" } ?? "Verbunden"
        }
    }
}

/// Eintrag: Art und Name, Meldung, Anzahl, längste Dauer, Ansicht, Stelle, zuletzt.
private struct ProfilerRow: View {
    let record: Profiler.Record

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(spacing: Space.s2) {
                Circle().fill(isError ? Impala.danger : Impala.warn).frame(width: 8, height: 8)
                Text(title).font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.text).lineLimit(1)
                Spacer(minLength: Space.s2)
                Text("\(record.count)×").font(.system(size: TextSize.sm).monospacedDigit()).foregroundStyle(Impala.text2)
            }
            if !record.message.isEmpty {
                Text(record.message).font(.system(size: TextSize.xs, design: .monospaced)).foregroundStyle(Impala.text2).lineLimit(3)
            }
            Text(details).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2).lineLimit(1)
        }
        .padding(.horizontal, Space.s4)
        .padding(.vertical, 4)
        .textSelection(.enabled)
    }

    private var isError: Bool { record.kind.contains("error") }

    private var title: String {
        switch record.kind {
        case "main-thread-stall": "Hänger"
        case "core-error": "Kern-Fehler · \(record.name)"
        case "sync-error": "Sync-Fehler"
        case "ai-error": "KI-Fehler"
        case "boot-error": "Startfehler"
        case "operation": "Langsam · \(record.name)"
        default: record.kind
        }
    }

    private var details: String {
        var parts: [String] = []
        if record.maxDurationMs > 0 {
            parts.append("max. \(Int(record.maxDurationMs.rounded())) ms · Ø \(Int(record.avgDurationMs.rounded())) ms")
        }
        parts.append(record.screen)
        if !record.source.isEmpty { parts.append(record.source) }
        parts.append(ChatList.when(ISO8601DateFormatter().string(from: record.lastAt)))
        return parts.joined(separator: " · ")
    }
}

enum AppInfo {
    static var version: String {
        let info = Bundle.main.infoDictionary
        let v = info?["CFBundleShortVersionString"] as? String ?? "–"
        let b = info?["CFBundleVersion"] as? String ?? "–"
        return "v\(v) (\(b))"
    }

    /// Größe der SQLite-Dateien in Bytes.
    static var storageBytes: Int64 {
        guard let dir = try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
        else { return 0 }
        return ["impala67.db", "impala67.db-wal"].reduce(Int64(0)) { sum, name in
            let size = (try? FileManager.default.attributesOfItem(atPath: dir.appendingPathComponent(name).path)[.size]) as? NSNumber
            return sum + (size?.int64Value ?? 0)
        }
    }

    /// Anteil am verfügbaren Gerätespeicher (wie `usage / quota` von `navigator.storage.estimate` in der PWA).
    static var storageFraction: Double {
        let bytes = Double(storageBytes)
        let free = (try? URL(fileURLWithPath: NSHomeDirectory())
            .resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
            .volumeAvailableCapacityForImportantUsage).map { Double($0) } ?? 0
        guard bytes > 0, bytes + free > 0 else { return 0 }
        return min(bytes / (bytes + free), 1)
    }

    /// „12 MB von 64 GB“ wie in PWA und Android: Datenbank samt Schreib-Log und freier Platz;
    /// Größen formatiert der Kern (`formatMb`).
    static var storage: String {
        let used = max(storageBytes, 0)
        let free = (try? URL(fileURLWithPath: NSHomeDirectory())
            .resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
            .volumeAvailableCapacityForImportantUsage) ?? 0
        return "\(formatMb(bytes: UInt64(used))) von \(formatMb(bytes: UInt64(used + max(free, 0))))"
    }

    /// Aufschlüsselung der Dateigrößen von Datenbank und WAL-Log.
    static var dbBreakdown: (db: String, wal: String) {
        guard let dir = try? FileManager.default.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: false)
        else { return ("–", "–") }
        let dbSize = ((try? FileManager.default.attributesOfItem(atPath: dir.appendingPathComponent("impala67.db").path)[.size]) as? NSNumber)?.int64Value ?? 0
        let walSize = ((try? FileManager.default.attributesOfItem(atPath: dir.appendingPathComponent("impala67.db-wal").path)[.size]) as? NSNumber)?.int64Value ?? 0
        return (
            ByteCountFormatter.string(fromByteCount: dbSize, countStyle: .file),
            ByteCountFormatter.string(fromByteCount: walSize, countStyle: .file)
        )
    }
}
