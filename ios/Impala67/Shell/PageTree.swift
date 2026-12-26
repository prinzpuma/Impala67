import SwiftUI

/// Seitenbaum der Seitenleiste (`renderSidebar` in render.js, `DeskTree.kt`): Favoriten oben, darunter je
/// Arbeitsbereich die Seiten in Benutzer-Reihenfolge. Auf- und Zuklappen geht über den Kern
/// (`setTreeOpen`) und gilt damit auf allen Geräten.
struct PageTree: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppTabsPosition.key) private var tabsPosition = AppTabsPosition.top.rawValue
    /// Zeile (`fav:…` oder `tree:…`), deren Titel gerade bearbeitet wird: Favoriten stehen zweimal im Baum.
    @State private var renaming: String?
    @State private var renameText = ""
    @State private var moving: PageSummary?
    @State private var drops = 0
    @Namespace private var highlight
    /// Sichtbare Zeilen; im Hintergrund gelesen, denn `TreeRows.read` fragt den Kern je Zeile ab und
    /// lief sonst bei jedem Speichern einer Notiz auf dem Hauptthread.
    @State private var rows = TreeRows()
    /// Sofortige lokale Rückmeldung beim Auf-/Zuklappen, bis der Kern (`setTreeOpen`) bestätigt.
    @State private var optimisticOpen: [String: Bool] = [:]

    var body: some View {
        let visible = displayedRows
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 1) {
                ForEach(visible) { row in
                    switch row.kind {
                    case let .head(title, collapseKey, workspaceId):
                        TreeHead(title: title, collapsed: collapseKey.map { isCollapsed($0) }, onToggle: { if let k = collapseKey { toggle(k) } }) {
                            workspaceId.map { ws in NewPageMenu(label: "Neue Seite in \(title)") { create($0, parent: nil, workspace: ws) } }
                        }
                        // Auf den Kopf ziehen = Wurzel dieses Arbeitsbereichs.
                        .treeDrop(enabled: workspaceId != nil, zones: false) { id, _ in
                            if let ws = workspaceId { dropped { store.core.dropPage(id, toWorkspace: ws) } }
                        }
                    case let .page(page, depth, hasKids):
                        let isRenaming = renaming == row.id
                        TreePageRow(
                            page: page, depth: depth, hasKids: hasKids,
                            collapsed: isCollapsed(page.id),
                            active: shell.active == page.id,
                            tabOpen: tabsPosition == AppTabsPosition.sidebar.rawValue && shell.tabs.contains(page.id),
                            ns: highlight,
                            onOpen: { shell.open(page.id) },
                            onToggle: { toggle(page.id) },
                            menu: { menu(page, row: row.id) },
                            onAddChild: { create($0, parent: page.id, workspace: nil) },
                            isRenaming: isRenaming,
                            renameText: $renameText,
                            onCommitRename: { commitRename(page, row: row.id) },
                            onCancelRename: cancelRename
                        )
                        // Halten öffnet das Menü, Halten und Ziehen hebt die Zeile an (System-Ziehen).
                        .modifier(TreePageDrag(enabled: !isRenaming, page: page))
                        .treeDrop(enabled: !isRenaming, zones: true) { id, zone in
                            guard id != page.id else { return }
                            dropped {
                                store.core.dropPage(id, onto: page, zone: zone)
                                if zone == .into {
                                    let id = page.id
                                    optimisticOpen[id] = true
                                    store.write("setTreeOpen") { try $0.setTreeOpen(key: id, open: true) }
                                }
                            }
                        }
                    case let .empty(workspaceId):
                        Text("Keine Seiten")
                            .font(.system(size: TextSize.sm))
                            .foregroundStyle(Impala.text2)
                            .padding(.leading, 30)
                            .padding(.vertical, Space.s1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .treeDrop(enabled: true, zones: false) { id, _ in
                                dropped { store.core.dropPage(id, toWorkspace: workspaceId) }
                            }
                    }
                }
            }
            // Auf-/Zuklappen und neue Seiten: Zeilen gleiten statt zu springen (der Kern meldet asynchron).
            .animation(.snappy(duration: 0.28), value: visible.map(\.id))
            .animation(.smooth(duration: 0.3), value: shell.active)
        }
        .scrollIndicators(.hidden)
        .task(id: [store.pageMetaRevision, store.uiRevision]) {
            let core = store.core
            let next = await Task.detached(priority: .userInitiated) { TreeRows.read(core) }.value
            if !Task.isCancelled {
                rows = next
                optimisticOpen = optimisticOpen.filter { key, wantOpen in next.isCollapsed(key) == wantOpen }
            }
        }
        .sensoryFeedback(.impact(weight: .medium), trigger: drops)
        .sheet(item: $moving) { MovePageSheet(page: $0) }
    }

    /// Seiten-⋯-Menü wie `pageMenuHtml` in render.js (gleiche Punkte und Gruppen, „Fach“ als Untermenü).
    @ViewBuilder
    private func menu(_ page: PageSummary, row: String) -> some View {
        Section {
            MenuItem("In neuem Tab öffnen", icon: "external") { shell.openNewTab(page.id) }
            MenuItem("Umbenennen", icon: "pen") { renameText = page.title; renaming = row }
            MenuItem(page.favorite ? "Favorit entfernen" : "Zu Favoriten", icon: "star") {
                try? store.core.setPageFavorite(id: page.id, favorite: !page.favorite)
            }
        }
        Section {
            MenuItem("Duplizieren", icon: "copy") {
                if let id = store.core.duplicate(page.id) { shell.open(id) }
            }
            MenuItem(page.isTemplate ? "Vorlage entfernen" : "Als Vorlage", icon: "template") {
                try? store.core.setPageTemplate(id: page.id, isTemplate: !page.isTemplate)
            }
            if page.kind != .heft {
                let isDb = rows.dbPages.contains(page.id)
                // funktion: editor.vorlesungsuebersicht
                MenuItem(isDb ? "Übersicht aufheben" : "Als Vorlesungsübersicht", icon: "grid") {
                    attempt("setPageDb", { try store.core.setPageDb(id: page.id, schema: isDb ? nil : lectureColumns()) })
                }
            }
        }
        Section {
            SubjectMenu(pageId: page.id)
            MenuItem("Verschieben nach…", icon: "folder-move") { moving = page }
        }
        Section {
            let isArchived = rows.archivedPages.contains(page.id)
            // funktion: shell.archiv-holen
            MenuItem(isArchived ? "Aus Archiv holen" : "Archivieren", icon: isArchived ? "undo" : "archive") {
                if isArchived {
                    if attempt("unarchivePage", { try store.core.unarchivePage(id: page.id) }) != nil {
                        shell.showToast("Aus dem Archiv geholt", style: .success)
                    }
                } else {
                    shell.close(page.id)
                    attempt("archivePage", { try store.core.archivePage(id: page.id) })
                }
            }
            MenuItem("Löschen", icon: "trash", role: .destructive) {
                shell.close(page.id)
                attempt("trashPage", { try store.core.trashPage(id: page.id) })
            }
        }
    }

    private func isCollapsed(_ key: String) -> Bool {
        if let o = optimisticOpen[key] { return !o }
        return rows.isCollapsed(key)
    }

    private var displayedRows: [TreeRows.Row] {
        guard optimisticOpen.values.contains(false) else { return Array(rows) }
        var result: [TreeRows.Row] = []
        result.reserveCapacity(rows.count)
        var hideHead = false
        var hideDepth: Int?
        for row in rows {
            switch row.kind {
            case let .head(_, collapseKey, _):
                hideDepth = nil
                if let k = collapseKey, optimisticOpen[k] == false {
                    hideHead = true
                } else {
                    hideHead = false
                }
                result.append(row)
            case let .page(page, depth, _):
                if hideHead { continue }
                if let hd = hideDepth {
                    if depth > hd { continue }
                    hideDepth = nil
                }
                result.append(row)
                if optimisticOpen[page.id] == false {
                    hideDepth = depth
                }
            case .empty:
                if hideHead { continue }
                hideDepth = nil
                result.append(row)
            }
        }
        return result
    }

    private func toggle(_ key: String) {
        let nextOpen = isCollapsed(key)
        optimisticOpen[key] = nextOpen
        store.write("setTreeOpen") { try $0.setTreeOpen(key: key, open: nextOpen) }
    }

    /// Abgelegt: Kern verschiebt, Zeilen gleiten an ihren Platz, kurze Haptik.
    private func dropped(_ move: () -> Void) {
        withAnimation(.snappy(duration: 0.3)) { move() }
        drops += 1
    }

    private func create(_ choice: NewPageChoice, parent: String?, workspace: String?) {
        let id = store.core.createNew(choice, parent: parent, workspace: workspace)
        if let parent {
            optimisticOpen[parent] = true
            store.write("setTreeOpen") { try $0.setTreeOpen(key: parent, open: true) }
        }
        if let id { shell.open(id) }
    }

    private func commitRename(_ page: PageSummary, row: String) {
        guard renaming == row else { return }
        renaming = nil
        let next = renameText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !next.isEmpty, next != page.title else { return }
        let id = page.id
        store.write("updatePage") { try $0.updatePage(id: id, title: next, content: nil) }
    }

    private func cancelRename() {
        renaming = nil
    }
}

/// „+“ mit Auswahl Notiz/Heft und den Vorlagen darunter (wie `openTemplatePicker` der PWA).
struct NewPageMenu: View {
    let label: String
    let create: (NewPageChoice) -> Void

    var body: some View {
        Menu {
            MenuItem("Notiz", icon: "note") { create(.note) }
            MenuItem("Heft", icon: "notebook") { create(.heft) }
            TemplateMenuSection(create: create)
        } label: {
            Icon("plus", size: 14)
                .foregroundStyle(Impala.text2)
                .frame(width: 26, height: 26)
                .contentShape(Rectangle())
        }
        .accessibilityLabel(label)
    }
}

/// Abschnitt „Aus Vorlage“ in Neu-Menüs: als Vorlage markierte Seiten (Titel, Inhalt, Icon, Schlagwörter).
struct TemplateMenuSection: View {
    @Environment(ImpalaStore.self) private var store
    let create: (NewPageChoice) -> Void

    var body: some View {
        let templates = store.templates()
        if !templates.isEmpty {
            Section("Aus Vorlage") {
                ForEach(templates) { t in
                    MenuItem(PageStyle.title(t), icon: "template") { create(.template(t)) }
                }
            }
        }
    }
}

/// Abschnittskopf (`.ws-head`): Pfeil, Name, „+“.
private struct TreeHead<Trailing: View>: View {
    let title: String
    let collapsed: Bool?
    let onToggle: () -> Void
    @ViewBuilder let trailing: () -> Trailing

    var body: some View {
        HStack(spacing: 2) {
            if let collapsed { Chevron(open: !collapsed, action: onToggle) }
            // Favoriten-Kopf: Stern als Symbol (`ws-icon`), nicht als Zeichen aus dem Kern-Titel.
            if title.hasPrefix("★ ") { Icon("star", size: 12).foregroundStyle(Impala.text2) }
            Text(title.hasPrefix("★ ") ? String(title.dropFirst(2)) : title)
                .font(.system(size: TextSize.xs, weight: .semibold))
                .foregroundStyle(Impala.text2)
                .lineLimit(1)
            Spacer(minLength: 0)
            trailing()
        }
        .padding(.leading, Space.s1)
        .padding(.top, Space.s2 + Space.s1)
        .padding(.bottom, Space.s1)
        .contentShape(Rectangle())
        .onTapGesture(perform: onToggle)
    }
}

/// Seitenzeile (`.row`): Einzug und Höhe aus `TreeRowLayout`, aktiv mit Akzent-Tönung; Halten öffnet das Menü.
// funktion: shell.umbenennen-inline
private struct TreePageRow<MenuContent: View>: View {
    let page: PageSummary
    let depth: Int
    let hasKids: Bool
    let collapsed: Bool
    let active: Bool
    let tabOpen: Bool
    let ns: Namespace.ID
    let onOpen: () -> Void
    let onToggle: () -> Void
    @ViewBuilder let menu: () -> MenuContent
    let onAddChild: (NewPageChoice) -> Void
    var isRenaming: Bool = false
    var renameText: Binding<String> = .constant("")
    var onCommitRename: (() -> Void)? = nil
    var onCancelRename: (() -> Void)? = nil

    @Environment(\.colorScheme) private var scheme
    @FocusState private var renameFocused: Bool
    @State private var didFocus = false

    var body: some View {
        let resolved = PageStyle.resolve(page, hasKids: hasKids)
        let hasColor = !resolved.color.isEmpty
        let leadColor = PageStyle.color(resolved.color, scheme: scheme, fallback: active ? Impala.accent : Impala.text2)
        HStack(spacing: Space.s1) {
            Group {
                if hasKids {
                    Chevron(open: !collapsed, color: leadColor, action: onToggle)
                } else {
                    Circle()
                        .fill(leadColor.opacity(hasColor || active ? 0.9 : 0.42))
                        .frame(width: hasColor ? 7 : 5, height: hasColor ? 7 : 5)
                }
            }
            .frame(width: 20, height: 20)
            if isRenaming {
                TextField("Titel", text: renameText)
                    .font(.system(size: TextSize.sm))
                    .foregroundStyle(Impala.text)
                    .textFieldStyle(.plain)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 2)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(
                        RoundedRectangle(cornerRadius: Radius.xs, style: .continuous)
                            .fill(Impala.panel)
                    )
                    .overlay(
                        RoundedRectangle(cornerRadius: Radius.xs, style: .continuous)
                            .strokeBorder(Impala.accent, lineWidth: 1)
                    )
                    .focused($renameFocused)
                    .submitLabel(.done)
                    .autocorrectionDisabled()
                    .onSubmit { onCommitRename?() }
                    .onKeyPress(.escape, phases: .down) { _ in
                        onCancelRename?()
                        return .handled
                    }
                    .onChange(of: renameFocused) { _, focused in
                        if focused {
                            didFocus = true
                        } else if didFocus {
                            onCommitRename?()
                        }
                    }
                    .onAppear {
                        didFocus = false
                        Task { @MainActor in renameFocused = true }
                    }
            } else {
                Text(PageStyle.title(page))
                    .font(.system(size: TextSize.sm, weight: (active || tabOpen) ? .medium : .regular))
                    .foregroundStyle((active || tabOpen) ? Impala.text : Impala.text2)
                    .lineLimit(1)
                Spacer(minLength: 0)
                if tabOpen {
                    Circle()
                        .fill(Impala.accent)
                        .frame(width: 6, height: 6)
                        .padding(.horizontal, 4)
                }
                if active {
                    Menu {
                        menu()
                    } label: {
                        Icon("dots", size: 14)
                            .foregroundStyle(Impala.text2)
                            .frame(width: 24, height: 24)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .hoverEffect(.highlight)
                    .accessibilityLabel("Weitere Optionen")

                    NewPageMenu(label: "Unterseite anlegen", create: onAddChild)
                        .transition(.opacity.combined(with: .scale(scale: 0.6)))
                }
            }
        }
        .padding(.trailing, 2)
        .treeRowLayout(depth: depth)
        .background {
            // Die Markierung der aktiven Seite gleitet zur neuen Zeile.
            if active {
                RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                    .fill(Impala.activeTint)
                    .matchedGeometryEffect(id: "active", in: ns)
            }
        }
        .contentShape(RoundedRectangle(cornerRadius: Radius.sm))
        .modifier(TreePageInteractions(enabled: !isRenaming, onOpen: onOpen, menu: menu))
        .transition(.opacity.combined(with: .move(edge: .top)))
    }
}

private struct TreePageDrag: ViewModifier {
    let enabled: Bool
    let page: PageSummary

    func body(content: Content) -> some View {
        if enabled {
            content.onDrag { TreeDragItem.page.provider(page.id) } preview: {
                TreeDragPreview(title: PageStyle.title(page)) { PageIcon(page: page) }
            }
        } else {
            content
        }
    }
}

private struct TreePageInteractions<MenuContent: View>: ViewModifier {
    let enabled: Bool
    let onOpen: () -> Void
    let menu: () -> MenuContent

    func body(content: Content) -> some View {
        if enabled {
            content
                .onTapGesture(perform: onOpen)
                .contextMenu { menu() }
                .hoverEffect(.highlight)
        } else {
            content
        }
    }
}

struct Chevron: View {
    let open: Bool
    var color: Color = Impala.text2
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Icon("chevron-right", size: 15)
                .foregroundStyle(color)
                .rotationEffect(.degrees(open ? 90 : 0))
                .frame(width: 20, height: 20)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(open ? "Einklappen" : "Ausklappen")
        .animation(.spring(duration: 0.25), value: open)
    }
}

/// Sichtbare Zeilen des Baums (ausgeklappte Äste aufgelöst), wie `DeskTree.items()`.
struct TreeRows: RandomAccessCollection {
    enum Kind {
        case head(title: String, collapseKey: String?, workspaceId: String?)
        case page(PageSummary, depth: Int, hasKids: Bool)
        case empty(workspaceId: String)
    }

    struct Row: Identifiable {
        let id: String
        let kind: Kind
    }

    private var rows: [Row] = []
    private var open: [String: Bool] = [:]
    /// Seiten mit Datenbankansicht („Als Vorlesungsübersicht“), für das ⋯-Menü.
    private(set) var dbPages: Set<String> = []
    /// Archivierte Seitenwurzeln, für „Aus Archiv holen“ im ⋯-Menü.
    private(set) var archivedPages: Set<String> = []

    var startIndex: Int { rows.startIndex }
    var endIndex: Int { rows.endIndex }
    subscript(i: Int) -> Row { rows[i] }

    /// Wie `COLLAPSE.isCollapsed`: Seiten sind standardmäßig zu, Arbeitsbereiche offen.
    func isCollapsed(_ key: String) -> Bool {
        key.hasPrefix("ws:") ? open[key] == false : open[key] != true
    }

    static func read(_ core: ImpalaCore) -> TreeRows {
        var t = TreeRows()
        t.open = core.treeOpen()
        t.archivedPages = Set(core.archivedPages().map(\.id))
        for r in core.sidebarTreeRows() {
            switch r.kind {
            case "head":
                t.rows.append(Row(id: r.rowId, kind: .head(title: r.title, collapseKey: r.collapseKey, workspaceId: r.workspaceId)))
            case "page":
                if let p = r.page {
                    t.rows.append(Row(id: r.rowId, kind: .page(p, depth: Int(r.depth), hasKids: r.hasKids)))
                    if r.isDb { t.dbPages.insert(p.id) }
                }
            case "empty":
                if let ws = r.workspaceId {
                    t.rows.append(Row(id: r.rowId, kind: .empty(workspaceId: ws)))
                }
            default: break
            }
        }
        return t
    }
}

/// Menüeintrag mit Sprite-Symbol.
struct MenuItem: View {
    let title: String
    let icon: String
    var role: ButtonRole?
    let action: () -> Void

    /// Hinweis rechts wie `.menu-hint` (im iOS-Menü als zweite Zeile).
    var hint: String?

    init(_ title: String, icon: String, role: ButtonRole? = nil, hint: String? = nil, action: @escaping () -> Void) {
        self.title = title
        self.icon = icon
        self.role = role
        self.hint = hint
        self.action = action
    }

    var body: some View {
        Button(role: role, action: action) {
            Label {
                Text(title)
                if let hint { Text(hint) }
            } icon: { Image("i-\(icon)").renderingMode(.template) }
        }
    }
}
