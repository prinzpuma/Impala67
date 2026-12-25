import SwiftUI

/// Eintrag im Regal: Ordner (mit Anzahl Objekte) oder Heft.
fileprivate enum ShelfEntry: Identifiable {
    case folder(HeftFolder, Int)
    case heft(PageSummary)

    var id: String {
        switch self {
        case .folder(let f, _): "f:" + f.id
        case .heft(let p): "p:" + p.id
        }
    }
}

/// GoodNotes-Regal wie `renderHefteShelf`: Hefte und Ordner stehen auf dezenten Regalbrettern,
/// links der Pfad („Dokumente / Ordner“), rechts die Zählung. Am Ende des letzten Bretts steht Deko.
struct HeftShelf: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Binding var query: String
    let layout: LibraryLayout
    let onOpen: (PageSummary) -> Void
    @State private var options: PageSummary?
    @State private var folderId: String? = nil
    @State private var newHeft = false
    @State private var showNewFolder = false
    @State private var newFolderTitle = ""

    fileprivate struct Loaded {
        var entries: [ShelfEntry] = []
        var folderCount = 0
        var heftCount = 0
        var crumbs: [HeftFolder] = []
    }

    private struct LoadKey: Hashable {
        let meta: Int, ui: Int, query: String, folder: String?
    }

    @State private var loaded: Loaded?

    var body: some View {
        let l = loaded ?? Loaded()
        let subCount = loaded == nil ? "" : Self.shelfMeta(folders: l.folderCount, hefte: l.heftCount)
        VStack(spacing: 0) {
            LibHeader(
                query: $query,
                prompt: "Hefte suchen…",
                subCount: subCount,
                narrow: layout.narrow
            ) {
                crumbs(l.crumbs)
            } trailing: {
                newMenu
            }
            .padding(.horizontal, layout.horizontal)
            .padding(.top, layout.top)

            ScrollView {
                shelf(l, ShelfMetrics(width: layout.contentWidth))
                    .padding(.horizontal, layout.horizontal)
                    .padding(.top, Space.s2)
                    .padding(.bottom, layout.bottom)
            }
        }
        .task(id: LoadKey(meta: store.pageMetaRevision, ui: store.uiRevision, query: query, folder: folderId)) {
            let core = store.core
            let query = query, folderId = folderId
            if !query.isEmpty {
                try? await Task.sleep(for: .milliseconds(150))
                if Task.isCancelled { return }
            }
            let next = await Task.detached(priority: .userInitiated) {
                Self.load(core: core, folderId: folderId, query: query)
            }.value
            if !Task.isCancelled { loaded = next }
        }
        .alert("Neuer Ordner", isPresented: $showNewFolder) {
            TextField("Ordnername", text: $newFolderTitle)
            Button("Abbrechen", role: .cancel) { newFolderTitle = "" }
            Button("Erstellen") {
                let title = newFolderTitle.trimmingCharacters(in: .whitespaces)
                if !title.isEmpty {
                    _ = attempt("heftFolderCreate", { try store.core.heftFolderCreate(title: title, parentId: folderId) })
                }
                newFolderTitle = ""
            }
        }
        .sheet(item: $options) { HeftOptionsSheet(page: $0) }
        .sheet(isPresented: $newHeft) {
            NewHeftSheet { title, cover, image in create(title: title, cover: cover, image: image) }
        }
    }

    // MARK: Regal

    @ViewBuilder
    private func shelf(_ l: Loaded, _ m: ShelfMetrics) -> some View {
        if l.entries.isEmpty {
            if loaded != nil { emptyShelf(m) }
        } else {
            let rows = stride(from: 0, to: l.entries.count, by: m.columns).map {
                Array(l.entries[$0..<min($0 + m.columns, l.entries.count)])
            }
            let books = l.entries.count % 2 == 0
            let decoFits = (rows.last?.count ?? 0) < m.columns
            // Faul: Sonst lädt das Regal beim Öffnen die Cover aller Hefte auf einmal.
            LazyVStack(alignment: .leading, spacing: m.rowGap) {
                ForEach(rows.indices, id: \.self) { i in
                    shelfRow(rows[i], m, deco: !m.narrow && decoFits && i == rows.count - 1 ? books : nil)
                }
                if !m.narrow && !decoFits {
                    shelfRow([], m, deco: books)
                }
            }
            .animation(.snappy(duration: 0.28), value: l.entries.map(\.id))
        }
    }

    private func shelfRow(_ row: [ShelfEntry], _ m: ShelfMetrics, deco: Bool?) -> some View {
        let overhang: CGFloat = m.narrow ? -8 : -14
        return ZStack(alignment: .topLeading) {
            ShelfBoard()
                .padding(.horizontal, overhang)
                .offset(y: m.book)
            HStack(alignment: .top, spacing: m.gap) {
                ForEach(row) { entry in
                    cell(entry, m).frame(width: m.cell)
                }
                if let deco {
                    Spacer(minLength: 0)
                    ShelfDeco(books: deco)
                        .frame(width: 92, height: 115)
                        .frame(width: m.cell, height: m.book, alignment: .bottom)
                }
            }
        }
        .frame(maxWidth: .infinity, minHeight: m.row - m.rowGap, alignment: .topLeading)
    }

    @ViewBuilder
    private func cell(_ entry: ShelfEntry, _ m: ShelfMetrics) -> some View {
        switch entry {
        case .folder(let f, let count):
            FolderCell(folder: f, count: count, metrics: m, onOpen: { folderId = f.id }) {
                _ = attempt("heftFolderDelete", { try store.core.heftFolderDelete(id: f.id) })
            }
        case .heft(let p):
            HeftCard(page: p, metrics: m) { options = p }
                .onTapGesture { onOpen(p) }
                .contextMenu { PageMenu(page: p, onOpen: onOpen) }
        }
    }

    /// Leerzustand: ein leeres Regalbrett mit Hinweis (`.lib-body > .empty`).
    private func emptyShelf(_ m: ShelfMetrics) -> some View {
        VStack(spacing: Space.s4) {
            Text(!query.isEmpty ? "Keine Treffer" : folderId != nil ? "Dieser Ordner ist leer." : "Noch keine Hefte oder Ordner.")
                .font(.system(size: TextSize.base))
                .foregroundStyle(Impala.text2)
            ShelfBoard()
                .padding(.horizontal, m.narrow ? -8 : -14)
                .padding(.top, Space.s4)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 70)
    }

    // MARK: Kopfzeile

    /// Pfad wie `.lib-crumbs.gn-crumbs`: „Dokumente / Ordner / …“, bei einer Suche „Suche“.
    private func crumbs(_ path: [HeftFolder]) -> some View {
        HStack(spacing: 6) {
            if !query.isEmpty {
                Text("Suche")
                    .foregroundStyle(Impala.text)
                    .fontWeight(.semibold)
            } else {
                Button("Dokumente") { folderId = nil }
                    .foregroundStyle(path.isEmpty ? Impala.text : Impala.text2)
                    .fontWeight(path.isEmpty ? .semibold : .regular)
                ForEach(path, id: \.id) { f in
                    Text("/").foregroundStyle(Impala.text2.opacity(0.4))
                    Button(f.title) { folderId = f.id }
                        .foregroundStyle(f.id == folderId ? Impala.text : Impala.text2)
                        .fontWeight(f.id == folderId ? .semibold : .regular)
                }
            }
        }
        .font(.system(size: TextSize.sm))
        .buttonStyle(.plain)
        .lineLimit(1)
    }

    /// Quadratischer +-Knopf (`.lib-new-btn`): Menü für „Neues Heft“ oder „Neuer Ordner“.
    private var newMenu: some View {
        Menu {
            Button { newHeft = true } label: { Label("Neues Heft", systemImage: "book") }
            Button {
                newFolderTitle = ""
                showNewFolder = true
            } label: {
                Label("Neuer Ordner", systemImage: "folder.badge.plus")
            }
        } label: {
            LibNewButtonLabel()
        }
        .accessibilityLabel("Neues Heft oder Ordner")
    }

    // MARK: Daten

    private func create(title: String, cover: String, image: Data?) {
        let core = store.core
        guard let id = attempt("createHeft", { try core.createHeft(title: title, parentId: nil, workspaceId: nil) }) else { return }
        try? core.setPageCover(id: id, cover: cover.isEmpty ? nil : cover)
        if let folderId {
            _ = attempt("heftMoveToFolder", { try core.heftMoveToFolder(heftId: id, folderId: folderId, order: nil) })
        }
        if let image {
            _ = attempt("setCoverImage", { try core.setCoverImage(pageId: id, bytes: image, mime: "image/jpeg", name: "Cover.jpg") })
        }
        shell.open(id)
    }

    private static func shelfMeta(folders: Int, hefte: Int) -> String {
        (folders > 0 ? "\(folders) Ordner · " : "") + LibraryText.count(hefte, "Heft", "Hefte")
    }

    private nonisolated static func load(core: ImpalaCore, folderId: String?, query: String) -> Loaded {
        let s = core.libraryHeftShelf(folderId: folderId, filter: "all", query: query)
        let entries: [ShelfEntry] =
            s.folders.map { .folder($0.folder, Int($0.count)) } +
            s.shown.map { .heft($0.page) }
        return Loaded(
            entries: entries,
            folderCount: s.folders.count,
            heftCount: s.shown.count,
            crumbs: s.crumbs
        )
    }
}

// MARK: Kacheln

/// Heft auf dem Brett wie `libCardHtml`: Notizbuch-Cover, darunter Titel und nur das Datum.
/// ★ oben rechts, ⋯ unten rechts auf dem Cover (Glas).
private struct HeftCard: View {
    let page: PageSummary
    let metrics: ShelfMetrics
    let onOptions: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            NotebookCover(page: page, height: metrics.book)
                .overlay(alignment: .topTrailing) {
                    if page.favorite {
                        Text("★")
                            .font(.system(size: TextSize.xs))
                            .foregroundStyle(Impala.warn)
                            .shadow(color: .black.opacity(0.5), radius: 1.5, y: 1)
                            .padding(.top, 6)
                            .padding(.trailing, 10)
                    }
                }
                .overlay(alignment: .bottomTrailing) {
                    Button(action: onOptions) {
                        Icon("dots", size: 15)
                            .foregroundStyle(.white)
                            .frame(width: 28, height: 28)
                            .impalaGlass(
                                in: RoundedRectangle(cornerRadius: 8, style: .continuous),
                                tint: .black.opacity(0.35),
                                interactive: true
                            )
                    }
                    .buttonStyle(.plain)
                    .padding(5)
                    .accessibilityLabel("Heftoptionen")
                }
                .contentShape(
                    .hoverEffect,
                    UnevenRoundedRectangle(
                        topLeadingRadius: 5,
                        bottomLeadingRadius: 5,
                        bottomTrailingRadius: 14,
                        topTrailingRadius: 14,
                        style: .continuous
                    )
                )
                .hoverEffect(.lift)

            Text(PageStyle.title(page))
                .font(.system(size: TextSize.base, weight: .semibold))
                .foregroundStyle(Impala.text)
                .lineLimit(2)
                .padding(.top, Shelf.ledge + 10)

            Text(ChatList.date(page.updated))
                .font(.system(size: TextSize.xs).monospacedDigit())
                .foregroundStyle(Impala.text2.opacity(0.7))
                .lineLimit(1)
                .padding(.top, 3)
        }
        .contentShape(Rectangle())
    }
}

/// Ordner auf dem Brett wie `gnFolderHtml`: moderner GoodNotes-6-Ordner, darunter Name und „N Objekt(e)“.
private struct FolderCell: View {
    let folder: HeftFolder
    let count: Int
    let metrics: ShelfMetrics
    let onOpen: () -> Void
    let onDelete: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            FolderVisual(tone: FolderVisual.tone(folder.id.isEmpty ? folder.title : folder.id))
                .frame(height: metrics.folder)
                .hoverEffect(.lift)
                .padding(.top, metrics.book - metrics.folder)

            HStack(alignment: .top, spacing: 4) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(folder.title)
                        .font(.system(size: TextSize.base, weight: .semibold))
                        .foregroundStyle(Impala.text)
                        .lineLimit(1)
                    Text(LibraryText.count(count, "Objekt", "Objekte"))
                        .font(.system(size: TextSize.xs).monospacedDigit())
                        .foregroundStyle(Impala.text2.opacity(0.7))
                        .lineLimit(1)
                }
                Spacer(minLength: 0)
                Menu {
                    Button("Ordner löschen", role: .destructive, action: onDelete)
                } label: {
                    Icon("dots", size: 14)
                        .foregroundStyle(Impala.text2)
                        .frame(width: 28, height: 28)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Ordneroptionen")
            }
            .padding(.top, Shelf.ledge + 12)
        }
        .contentShape(Rectangle())
        .onTapGesture(perform: onOpen)
        .contextMenu {
            Button("Ordner löschen", role: .destructive, action: onDelete)
        }
    }
}
