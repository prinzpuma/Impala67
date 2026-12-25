import SwiftUI

/// Gewählte Dateien für den Import-Dialog.
struct HeftImportRequest: Identifiable {
    let id = UUID()
    let urls: [URL]
}

/// Wohin importierte Seiten kommen (`heftImportPosition` in heft-import.js).
enum HeftImportPos: String, CaseIterable, Identifiable {
    case after, before, start, end
    var id: String { rawValue }

    var label: String {
        switch self {
        case .after: "Nach der aktuellen Seite"
        case .before: "Vor der aktuellen Seite"
        case .start: "Am Anfang"
        case .end: "Am Ende"
        }
    }

    /// Einfügestelle wie `insertAt` (heft-pages-core.js).
    func at(current: Int, count: Int) -> Int {
        switch self {
        case .after: min(current + 1, count)
        case .before: min(current, count)
        case .start: 0
        case .end: count
        }
    }
}

// funktion: heft.import-dialog
/// „In Impala67 importieren“ (heft-import.js `openImportDialog`, Android `HeftImportDialog`): Ort wählen –
/// ein Heft (vorgewählt das offene) oder, wenn nur PDFs gewählt sind, je PDF eine Notiz-Seite – und die
/// Stelle im Heft.
struct HeftImportSheet: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    /// Offenes Heft und seine angezeigte Seite.
    let pageId: String
    let currentId: String?
    let urls: [URL]
    /// Vor dem Einfügen: eben Geschriebenes in den Kern legen.
    let onStart: () -> Void
    /// Fertig; letzte neue Seite, wenn sie im offenen Heft liegt.
    let onDone: (String?) -> Void

    private struct FileInfo: Identifiable {
        let id: Int
        let name: String
        let size: Int
        let pdf: Bool
    }

    private enum Target: Hashable {
        case heft(String), notes
    }

    @State private var files: [FileInfo] = []
    @State private var hefts: [PageSummary] = []
    @State private var target: Target?
    @State private var position = HeftImportPos.after
    @State private var busy = false
    @State private var failed = false

    private var onlyPdfs: Bool { !files.isEmpty && files.allSatisfy(\.pdf) }
    private var toNotes: Bool { target == .notes }

    var body: some View {
        NavigationStack {
            Form {
                Section(files.count == 1 ? "1 Datei ausgewählt" : "\(files.count) Dateien ausgewählt") {
                    ForEach(files) { fileRow($0) }
                }
                Section {
                    Picker("Ort", selection: $target) {
                        if onlyPdfs { Text("Als neue Notiz-Seite(n)").tag(Optional.some(Target.notes)) }
                        ForEach(hefts, id: \.id) { h in
                            Text(PageStyle.title(h)).tag(Optional.some(Target.heft(h.id)))
                        }
                    }
                    if !toNotes {
                        Picker("Einfügen", selection: $position) {
                            ForEach(HeftImportPos.allCases) { Text($0.label).tag($0) }
                        }
                    }
                } footer: {
                    Text("PDF-Seiten werden als unveränderliche Heftseiten eingefügt. Als Notiz entsteht pro PDF eine eigene Seite mit durchsuchbarem Inhalt.")
                }
            }
            .disabled(busy)
            .navigationTitle("In Impala67 importieren")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen") { dismiss() }.disabled(busy)
                }
                ToolbarItem(placement: .confirmationAction) {
                    if busy {
                        ProgressView()
                    } else {
                        Button("Importieren", action: start).disabled(target == nil)
                    }
                }
            }
        }
        .interactiveDismissDisabled(busy)
        .alert("Import fehlgeschlagen", isPresented: $failed) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Mindestens eine Datei konnte nicht gelesen werden.")
        }
        .onAppear(perform: load)
    }

    private func fileRow(_ f: FileInfo) -> some View {
        HStack(spacing: Space.s3) {
            Text(f.pdf ? "PDF" : "IMG")
                .font(.system(size: TextSize.xs, weight: .semibold))
                .foregroundStyle(Impala.text2)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.xs))
            VStack(alignment: .leading, spacing: 2) {
                Text(f.name).font(.system(size: TextSize.sm, weight: .medium)).lineLimit(1)
                if f.size > 0 {
                    Text(Int64(f.size), format: .byteCount(style: .file))
                        .font(.system(size: TextSize.xs))
                        .foregroundStyle(Impala.text2)
                }
            }
        }
    }

    private func load() {
        guard files.isEmpty else { return }
        files = urls.enumerated().map { i, url in
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0
            return FileInfo(id: i, name: url.lastPathComponent, size: size, pdf: url.pathExtension.lowercased() == "pdf")
        }
        hefts = store.core.recentPages(limit: UInt32.max).filter { $0.kind == .heft }
        target = .heft(pageId)
    }

    private func start() {
        guard let target else { return }
        onStart()
        busy = true
        let core = store.core, urls = urls, position = position, open = pageId, currentId = currentId
        Task {
            let last = await Task.detached(priority: .userInitiated) { () -> String? in
                switch target {
                case .notes:
                    return HeftImport.importNotes(core: core, urls: urls)
                case .heft(let id):
                    let ids = core.heftPageIds(pageId: id)
                    // Im offenen Heft gilt die angezeigte Seite, in anderen die letzte (`importFilesIntoHeft`).
                    let shown = id == open ? currentId.flatMap { ids.firstIndex(of: $0) } : nil
                    let current = shown ?? max(0, ids.count - 1)
                    return HeftImport.importFiles(core: core, pageId: id, urls: urls, at: position.at(current: current, count: ids.count))
                }
            }.value
            busy = false
            guard let last else {
                failed = true
                return
            }
            dismiss()
            onDone(target == .heft(open) ? last : nil)
        }
    }
}
