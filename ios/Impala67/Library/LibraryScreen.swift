import SwiftUI
import UniformTypeIdentifiers

/// Ansichten der Bibliothek wie `libModeTabsHtml` in web/library.js. Dieselbe Seite gibt es nur einmal;
/// die Ansichten ordnen sie nur anders an (Baum, Heft-Regal, Archiv).
enum LibraryMode: String, CaseIterable, Identifiable {
    case notion, hefte, archive

    var id: String { rawValue }

    var label: String {
        switch self {
        case .notion: "Notion"
        case .hefte: "GoodNotes"
        case .archive: "Archiv"
        }
    }

    var icon: String {
        switch self {
        case .notion: "note"
        case .hefte: "notebook"
        case .archive: "archive"
        }
    }
}

/// Fluide Seitenränder der Bibliothek (`padding: 36px clamp(28px, 4.5vw, 72px) 64px` in library.css),
/// in allen drei Ansichten identisch, damit beim Tab-Wechsel nichts springt.
struct LibraryLayout: Equatable {
    let horizontal: CGFloat
    let top: CGFloat
    let bottom: CGFloat
    let contentWidth: CGFloat
    let narrow: Bool

    init(width: CGFloat, compact: Bool) {
        if width > 0 && width <= 640 {
            narrow = true
            horizontal = 16
            top = compact ? 14 : 20
            bottom = compact ? 32 : 48
        } else {
            narrow = false
            horizontal = min(max(width * 0.045, 28), 72)
            top = compact ? 24 : 36
            bottom = compact ? 40 : 64
        }
        contentWidth = max(0, width - 2 * horizontal)
    }
}

/// Bibliothek als Hauptansicht wie in der PWA (`S.view = "library"`, nicht als Fenster):
/// einheitliche Kopf- und Unterzeile in Notion, GoodNotes und Archiv, darunter offener Seitenbaum,
/// Heft-Regal oder Archiv. PDFs öffnen nativ mit PDFKit, alles andere öffnet die Seite im Tab.
struct LibraryScreen: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage("impala67LibMode") private var modeRaw = LibraryMode.notion.rawValue
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    /// Geöffnetes PDF (Seiten-ID).
    @State private var pdf: String?
    @State private var query = ""
    @State private var importing = false
    @State private var failed = false

    private var mode: LibraryMode { LibraryMode(rawValue: modeRaw) ?? .notion }
    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    var body: some View {
        ZStack {
            GeometryReader { geo in
                let layout = LibraryLayout(width: geo.size.width, compact: isCompact)
                Group {
                    switch mode {
                    case .notion:
                        NotionTree(
                            query: $query,
                            layout: layout,
                            onOpen: open,
                            onNewPage: createPage,
                            onImport: { importing = true }
                        )
                    case .hefte:
                        HeftShelf(query: $query, layout: layout, onOpen: open)
                    case .archive:
                        ArchiveList(query: $query, layout: layout, onOpen: open)
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
            }
            .background(Impala.panel)
            .accessibilityHidden(pdf != nil)

            if let pdf, let page = store.core.page(id: pdf)?.summary {
                PdfScreen(page: page, dismiss: { self.pdf = nil })
                    .background(Impala.panel)
                    .transition(.opacity.combined(with: .scale(scale: 0.98)))
            }
        }
        .animation(.smooth(duration: 0.22), value: pdf)
        .onChange(of: modeRaw) { query = "" }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.pdf], allowsMultipleSelection: true) { result in
            guard case .success(let urls) = result else { return }
            importPdfs(urls)
        }
        .alert("PDF-Datei konnte nicht geladen werden.", isPresented: $failed) { Button("OK", role: .cancel) {} }
    }

    private func open(_ page: PageSummary) {
        if page.pdfId != nil { pdf = page.id } else { shell.open(page.id) }
    }

    private func createPage() {
        if let id = store.core.createNew(.note, parent: nil, workspace: nil) {
            shell.open(id)
        }
    }

    /// Gewählte PDFs in den Kern; das letzte öffnet sich gleich. Lesen und Ablegen laufen im Hintergrund:
    /// Große PDFs hielten sonst die Oberfläche an.
    private func importPdfs(_ urls: [URL]) {
        let core = store.core
        Task {
            let (last, ok) = await Task.detached(priority: .userInitiated) { () -> (String?, Bool) in
                var last: String?
                var ok = true
                for url in urls {
                    let scoped = url.startAccessingSecurityScopedResource()
                    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                    guard let data = try? Data(contentsOf: url),
                          let id = attempt("importPdf", { try core.importPdf(name: url.lastPathComponent, bytes: data) }) else {
                        ok = false
                        continue
                    }
                    last = id
                }
                return (last, ok)
            }.value
            if !ok { failed = true }
            if let last { pdf = last }
        }
    }
}

// MARK: Notion

/// Offener Seitenbaum je Arbeitsbereich ohne Box-in-Box (`renderNotionTree` in web/library.js).
private struct NotionTree: View {
    @Environment(ImpalaStore.self) private var store
    @AppStorage("impala67LibSmart") private var smart = "all"
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @Binding var query: String
    let layout: LibraryLayout
    let onOpen: (PageSummary) -> Void
    let onNewPage: () -> Void
    let onImport: () -> Void

    struct Row: Identifiable {
        let page: PageSummary
        let depth: Int
        let hasKids: Bool
        let collapsed: Bool
        var id: String { page.id }
    }

    struct SectionData: Identifiable {
        let ws: WorkspaceInfo
        let rows: [Row]
        let pagesCount: Int
        let hefteCount: Int
        var id: String { ws.id }
    }

    struct Loaded {
        var all = 0, fav = 0, pdf = 0, tpl = 0
        var totalPages = 0, totalHefte = 0
        var sections: [SectionData] = []
    }

    private struct LoadKey: Hashable {
        let meta: Int, ui: Int, query: String, smart: String
    }

    @State private var loaded: Loaded?

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    var body: some View {
        let l = loaded ?? Loaded()
        let activeSmart = smart != "all" ? smart : nil
        let filters = [
            LibFilter(id: "all", label: "Alle", count: l.all),
            LibFilter(id: "fav", label: "Favoriten", count: l.fav),
            LibFilter(id: "pdf", label: "PDFs", count: l.pdf),
            LibFilter(id: "tpl", label: "Vorlagen", count: l.tpl),
        ].filter { $0.id == "all" || $0.count > 0 || activeSmart == $0.id }
        let subCount = loaded == nil ? "" : LibraryText.pagesAndHefte(pages: l.totalPages, hefte: l.totalHefte)

        VStack(spacing: 0) {
            LibHeader(
                query: $query,
                prompt: "Seiten suchen…",
                subCount: subCount,
                narrow: layout.narrow
            ) {
                if filters.count > 1 {
                    LibFilterChips(filters: filters, selection: $smart)
                }
            } trailing: {
                Menu {
                    Button(action: onNewPage) { Label("Neue Seite", systemImage: "doc.badge.plus") }
                    Button(action: onImport) { Label("PDF hinzufügen", systemImage: "doc.badge.arrow.up") }
                } label: {
                    LibNewButtonLabel()
                } primaryAction: {
                    onNewPage()
                }
                .accessibilityLabel("Neue Seite")
            }
            .padding(.horizontal, layout.horizontal)
            .padding(.top, layout.top)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: isCompact ? 20 : 28) {
                    ForEach(l.sections) { section in
                        VStack(alignment: .leading, spacing: 0) {
                            TreeSectionHeader(
                                title: section.ws.name,
                                meta: LibraryText.pagesAndHefte(
                                    pages: section.pagesCount,
                                    hefte: section.hefteCount,
                                    omitZeroHefte: true
                                )
                            )
                            LazyVStack(alignment: .leading, spacing: 0) {
                                ForEach(Array(section.rows.enumerated()), id: \.element.id) { idx, row in
                                    TreeRow(
                                        page: row.page,
                                        depth: row.depth,
                                        hasKids: row.hasKids,
                                        collapsed: row.collapsed,
                                        dateText: ChatList.date(row.page.updated),
                                        isLast: idx == section.rows.count - 1,
                                        onToggle: { toggle(row) }
                                    )
                                    .onTapGesture { onOpen(row.page) }
                                    .contextMenu { PageMenu(page: row.page, onOpen: onOpen) }
                                }
                            }
                        }
                    }
                }
                .padding(.horizontal, layout.horizontal)
                .padding(.top, Space.s2)
                .padding(.bottom, layout.bottom)
                .animation(.snappy(duration: 0.28), value: l.sections.flatMap { $0.rows.map(\.id) })
            }
            .overlay {
                if loaded != nil, l.sections.isEmpty {
                    ContentUnavailableView("Keine Seiten für diesen Filter", image: "i-search")
                }
            }
        }
        .task(id: LoadKey(meta: store.pageMetaRevision, ui: store.uiRevision, query: query, smart: smart)) {
            let core = store.core
            let smart = smart, query = query
            if !query.isEmpty {
                try? await Task.sleep(for: .milliseconds(150))
                if Task.isCancelled { return }
            }
            let next = await Task.detached(priority: .userInitiated) {
                Self.load(core: core, smart: smart, query: query)
            }.value
            if !Task.isCancelled { loaded = next }
        }
    }

    private nonisolated static func load(core: ImpalaCore, smart: String, query: String) -> Loaded {
        let v = core.libraryNotionView(smart: smart, query: query)
        let active = core.recentPages(limit: UInt32.max)
        var wsStats: [String: (pages: Int, hefte: Int)] = [:]
        var totalHefte = 0
        for p in active {
            var cur = wsStats[p.workspaceId] ?? (0, 0)
            if p.kind == .heft {
                cur.hefte += 1
                totalHefte += 1
            } else {
                cur.pages += 1
            }
            wsStats[p.workspaceId] = cur
        }
        let totalPages = active.count - totalHefte
        let sections: [SectionData] = v.sections.compactMap { sec in
            let rows = sec.rows.map { Row(page: $0.page, depth: Int($0.depth), hasKids: $0.hasKids, collapsed: $0.collapsed) }
            guard !rows.isEmpty else { return nil }
            let st = wsStats[sec.workspace.id] ?? (v.sections.count == 1 ? (totalPages, totalHefte) : (0, 0))
            return SectionData(ws: sec.workspace, rows: rows, pagesCount: st.pages, hefteCount: st.hefte)
        }
        return Loaded(
            all: Int(v.allCount),
            fav: Int(v.favCount),
            pdf: Int(v.pdfCount),
            tpl: Int(v.tplCount),
            totalPages: totalPages,
            totalHefte: totalHefte,
            sections: sections
        )
    }

    private func toggle(_ row: Row) {
        let (id, open) = (row.page.id, row.collapsed)
        store.write("setTreeOpen") { try $0.setTreeOpen(key: id, open: open) }
    }
}

// MARK: Archiv

/// Archiv wie `renderArchiveLibrary`: offene Liste ohne Box-in-Box, Filter Alle · Hefte · Seiten,
/// „Wiederherstellen“ und Papierkorb.
private struct ArchiveList: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @Binding var query: String
    let layout: LibraryLayout
    let onOpen: (PageSummary) -> Void
    @State private var filter = "all"
    @State private var loaded: ArchiveLibraryView?

    private struct LoadKey: Hashable {
        let meta: Int, filter: String, query: String
    }

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    var body: some View {
        let v = loaded
        let shown = v?.shown ?? []
        let allCount = Int(v?.allCount ?? 0)
        let allEmpty = allCount == 0
        let countText = v == nil ? "" : LibraryText.count(allCount, "Eintrag", "Einträge")

        VStack(spacing: 0) {
            LibHeader(
                query: $query,
                prompt: "Archiv durchsuchen…",
                subCount: countText,
                narrow: layout.narrow
            ) {
                LibFilterChips(filters: [
                    LibFilter(id: "all", label: "Alle", count: allCount),
                    LibFilter(id: "heft", label: "Hefte", icon: "notebook", count: Int(v?.heftCount ?? 0)),
                    LibFilter(id: "page", label: "Seiten", icon: "note", count: Int(v?.pageCount ?? 0)),
                ], selection: $filter)
            } trailing: {
                if !layout.narrow {
                    LibNewPlaceholder()
                }
            }
            .padding(.horizontal, layout.horizontal)
            .padding(.top, layout.top)

            ScrollView {
                if !shown.isEmpty {
                    VStack(alignment: .leading, spacing: 0) {
                        TreeSectionHeader(title: "Archiv", meta: countText)
                        LazyVStack(alignment: .leading, spacing: 0) {
                            ForEach(Array(shown.enumerated()), id: \.element.id) { idx, p in
                                TreeRow(
                                    page: p,
                                    showCaretSlot: false,
                                    dateText: "archiviert " + ChatList.date(p.updated),
                                    isLast: idx == shown.count - 1
                                ) {
                                    archiveActions(for: p)
                                }
                                .onTapGesture { onOpen(p) }
                            }
                        }
                    }
                    .padding(.horizontal, layout.horizontal)
                    .padding(.top, Space.s2)
                    .padding(.bottom, layout.bottom)
                    .animation(.snappy(duration: 0.28), value: shown.map(\.id))
                }
            }
            .overlay {
                if loaded != nil, shown.isEmpty {
                    ContentUnavailableView {
                        Label {
                            Text(allEmpty ? "Das Archiv ist leer." : "Keine Treffer für diese Suche im Archiv.")
                        } icon: {
                            Icon("archive", size: 40).foregroundStyle(Impala.text2)
                        }
                    } description: {
                        if allEmpty {
                            Text("Archivierte Hefte und Seiten erscheinen hier und können jederzeit wiederhergestellt werden.")
                        }
                    }
                }
            }
        }
        .task(id: LoadKey(meta: store.pageMetaRevision, filter: filter, query: query)) {
            let core = store.core
            let filter = filter, query = query
            if !query.isEmpty {
                try? await Task.sleep(for: .milliseconds(150))
                if Task.isCancelled { return }
            }
            let next = await Task.detached(priority: .userInitiated) {
                core.libraryArchiveView(filter: filter, query: query)
            }.value
            if !Task.isCancelled { loaded = next }
        }
    }

    private func archiveActions(for p: PageSummary) -> some View {
        let radius: CGFloat = isCompact ? 0 : Radius.xs
        return HStack(spacing: Space.s1) {
            Button {
                attempt("unarchivePage", { try store.core.unarchivePage(id: p.id) })
            } label: {
                HStack(spacing: 5) {
                    Icon("undo", size: 13)
                    if !layout.narrow {
                        Text("Wiederherstellen")
                    }
                }
                .font(.system(size: TextSize.xs, weight: .semibold))
                .foregroundStyle(Impala.text)
                .padding(.horizontal, 10)
                .frame(height: isCompact ? 26 : 30)
                .background(Impala.surface, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
                .contentShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            }
            .buttonStyle(.plain)
            .hoverEffect(.highlight)
            .accessibilityLabel("Aus Archiv wiederherstellen")

            Button {
                shell.close(p.id)
                attempt("trashPage", { try store.core.trashPage(id: p.id) })
            } label: {
                Icon("trash", size: 13)
                    .foregroundStyle(Impala.danger)
                    .frame(width: isCompact ? 26 : 30, height: isCompact ? 26 : 30)
                    .background(Impala.surface, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
                    .contentShape(RoundedRectangle(cornerRadius: radius, style: .continuous))
            }
            .buttonStyle(.plain)
            .hoverEffect(.highlight)
            .accessibilityLabel("In Papierkorb")
        }
        .padding(.leading, Space.s1)
    }
}
