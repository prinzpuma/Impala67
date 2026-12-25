import SwiftUI

/// „Als Markdown exportieren“ je Arbeitsbereich: ein ZIP mit den Notizen, ihren Bildern, Videos und PDFs und den
/// Heften als PDF. Aufbau und Verweise kommen aus dem Kern (`exportMarkdownZip`).
struct MarkdownExportRow: View {
    @Environment(ImpalaStore.self) private var store
    @State private var shareFile: SharedFile?
    @State private var status: String?

    @State private var task: Task<Void, Never>?
    private var running: Bool { task != nil }

    var body: some View {
        SettingsRow(item: "export-markdown", description: status ?? SettingsCatalog.item("export-markdown").description) {
            Menu {
                ForEach(store.core.workspaces(), id: \.id) { ws in
                    Button(ws.name) { export(ws.id, name: ws.name) }
                }
            } label: {
                Text("Exportieren")
                    .font(.system(size: TextSize.xs, weight: .semibold))
                    .foregroundStyle(Impala.text)
                    .padding(.horizontal, 11)
                    .padding(.vertical, 6)
                    .frame(minHeight: 32)
                    .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.sm))
                    .overlay(
                        RoundedRectangle(cornerRadius: Radius.sm)
                            .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                    )
            }
            .disabled(running)
        }
        .sheet(item: $shareFile) { ShareSheet(items: [$0.url]) }
        .onDisappear { task?.cancel() }
    }

    private func export(_ id: String, name: String) {
        status = "Wird erstellt …"
        let core = store.core
        task = Task {
            defer { task = nil }
            do {
                let url = try await Self.write(core, workspaceId: id, name: name) { s in Task { @MainActor in if running { status = s } } }
                guard !Task.isCancelled else { return }
                status = url == nil ? "Dieser Ordner hat keine Seiten." : nil
                shareFile = url.map { SharedFile(url: $0) }
            } catch {
                status = "Export-Fehler: \(error.localizedDescription)"
            }
        }
    }

    private enum ExportError: LocalizedError {
        case heft
        var errorDescription: String? { "Ein Heft konnte nicht als PDF erstellt werden." }
    }

    /// Fertiges ZIP im temporären Ordner; `nil`, wenn der Bereich keine Seiten hat.
    private nonisolated static func write(
        _ core: ImpalaCore, workspaceId: String, name: String, onStatus: @escaping @Sendable (String) -> Void
    ) async throws -> URL? {
        var hefte: [HeftPdfFile] = []
        defer { for h in hefte { try? FileManager.default.removeItem(at: URL(filePath: h.path).deletingLastPathComponent()) } }
        let ids = core.markdownExportHefte(workspaceId: workspaceId)
        for (n, id) in ids.enumerated() {
            try Task.checkCancellation()
            // Leere Hefte lässt der Export weg.
            if core.heftPageIds(pageId: id).isEmpty { continue }
            guard let pdf = await HeftExport.pdf(core: core, pageId: id, onProgress: { onStatus("Heft \(n + 1) von \(ids.count): \($0)") }) else {
                try Task.checkCancellation()
                throw ExportError.heft
            }
            hefte.append(HeftPdfFile(pageId: id, path: pdf.path(percentEncoded: false)))
        }
        try Task.checkCancellation()
        onStatus("Wird erstellt …")
        let done = hefte
        return try await Task.detached(priority: .userInitiated) { () -> URL? in
            let dir = FileManager.default.temporaryDirectory.appending(path: "export-\(UUID().uuidString)", directoryHint: .isDirectory)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            let url = dir.appending(path: safeFileName(title: name, fallback: "Ordner") + ".zip")
            return try core.exportMarkdownZip(workspaceId: workspaceId, path: url.path(percentEncoded: false), hefte: done) ? url : nil
        }.value
    }
}
