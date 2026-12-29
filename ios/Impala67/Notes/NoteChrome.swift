import SwiftUI
import UIKit

/// Kopfzeile der Notiz wie in Android (`DeskPageActions.kt`) und PWA (`render.js:755-763`):
/// Brotkrumen (Arbeitsbereich / Eltern / Aktuelle Seite), Teilen, Favoriten-Stern und ⋯-Menü.
struct PageChrome: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppTabsPosition.key) private var tabsPosition = AppTabsPosition.top.rawValue
    let model: NoteModel
    let onPickIcon: () -> Void
    let onPickCover: () -> Void
    @State private var shareItem: ShareItem?
    @State private var movingPage: PageSummary?
    @State private var showHistory = false
    @State private var summary: PageSummary?
    @State private var isArchived = false
    @State private var marks = 0
    @State private var isDb = false

    var body: some View {
        let isFavorite = summary?.favorite == true
        let currentTitle = model.title.isEmpty ? (summary?.title.isEmpty == false ? summary!.title : "") : model.title

        HStack(alignment: .center, spacing: Space.s2) {
            if tabsPosition == AppTabsPosition.sidebar.rawValue {
                HStack(spacing: Space.s1) {
                    Button { shell.toggleSidebar() } label: {
                        Icon("columns", size: 16)
                            .foregroundStyle(Impala.text2)
                            .frame(width: 30, height: 30)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .hoverEffect(.highlight)
                    .accessibilityLabel("Linke Spalte ein-/ausklappen")

                    Button { shell.goBack() } label: {
                        Icon("chevron-left", size: 15)
                            .foregroundStyle(shell.canGoBack ? Impala.text : Impala.text2.opacity(0.35))
                            .frame(width: 26, height: 26)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(!shell.canGoBack)
                    .hoverEffect(.highlight)
                    .contextMenu {
                        ForEach(shell.backHistoryItems()) { item in
                            MenuItem(item.title, icon: item.icon) { shell.jumpToHistory(item.index) }
                        }
                    }
                    .accessibilityLabel("Zurück")

                    Button { shell.goForward() } label: {
                        Icon("chevron-right", size: 15)
                            .foregroundStyle(shell.canGoForward ? Impala.text : Impala.text2.opacity(0.35))
                            .frame(width: 26, height: 26)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .disabled(!shell.canGoForward)
                    .hoverEffect(.highlight)
                    .contextMenu {
                        ForEach(shell.forwardHistoryItems()) { item in
                            MenuItem(item.title, icon: item.icon) { shell.jumpToHistory(item.index) }
                        }
                    }
                    .accessibilityLabel("Vor")
                }
                .padding(.trailing, 2)
            }

            ScrollView(.horizontal, showsIndicators: false) {
                Breadcrumbs(
                    pageId: model.pageId,
                    workspaceId: summary?.workspaceId,
                    currentTitle: currentTitle
                ) { shell.open($0) }
            }

            Spacer(minLength: Space.s2)

            HStack(spacing: 4) {
                // 1. Teilen-Menü wie `shareMenuHtml` in render.js:765-768
                Menu {
                    MenuItem("Als PDF exportieren / drucken", icon: "printer") {
                        exportPdf()
                    }
                    MenuItem("Als Markdown speichern", icon: "download") {
                        exportMarkdown()
                    }
                    MenuItem("Internen Link kopieren", icon: "link") {
                        copyLink()
                    }
                } label: {
                    HStack(spacing: 4) {
                        Icon("upload", size: 14)
                        Text("Teilen")
                            .font(.system(size: TextSize.sm, weight: .medium))
                    }
                    .foregroundStyle(Impala.text2)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 5)
                    .background(Impala.surface.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel("Exportieren & Teilen")

                // 2. Favoriten-Stern wie render.js:761
                Button(action: toggleFavorite) {
                    // Favorit: gefüllter Stern in Bernstein (`.fav-active` in page.css).
                    Icon(isFavorite ? "star-fill" : "star", size: 15)
                        .foregroundStyle(isFavorite ? Impala.warn : Impala.text2)
                        .frame(width: 30, height: 30)
                        .background(Impala.surface.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel(isFavorite ? "Aus Favoriten entfernen" : "Zu Favoriten hinzufügen")

                // 3. ⋯-Aktionsmenü („Weitere Optionen“): Punkte und Gruppen wie `moreMenuHtml` + `pageMenuGroups` in render.js
                Menu {
                    Section {
                        MenuItem("Rückgängig", icon: "undo", hint: "⌘Z") { model.undo() }
                            .disabled(!model.canUndo)
                        MenuItem("Wiederholen", icon: "redo", hint: "⇧⌘Z") { model.redo() }
                            .disabled(!model.canRedo)
                    }
                    Section {
                        MenuItem("Verlauf", icon: "history") { showHistory = true }
                        MenuItem("Icon ändern", icon: "smile") { onPickIcon() }
                        MenuItem("Cover ändern", icon: "image") { onPickCover() }
                        if let pdfId = summary?.pdfId {
                            MenuItem("PDF im neuen Tab öffnen", icon: "external") { shell.openNewTab(model.pageId) }
                            MenuItem("PDF herunterladen", icon: "download") { downloadPdf(pdfId: pdfId) }
                        }
                        if marks > 0 {
                            // funktion: editor.karten-aus-markierungen
                            MenuItem("Karten aus Markierungen", icon: "cards", hint: "\(marks)") { cardsFromHighlights() }
                        }
                    }
                    Section {
                        MenuItem("Duplizieren", icon: "copy") { duplicate() }
                        MenuItem(summary?.isTemplate == true ? "Vorlage entfernen" : "Als Vorlage", icon: "template") { toggleTemplate() }
                        // funktion: editor.vorlesungsuebersicht
                        MenuItem(isDb ? "Übersicht aufheben" : "Als Vorlesungsübersicht", icon: "grid") {
                            attempt("setPageDb", { try store.core.setPageDb(id: model.pageId, schema: isDb ? nil : lectureColumns()) })
                        }
                    }
                    Section {
                        SubjectMenu(pageId: model.pageId)
                        MenuItem("Verschieben nach…", icon: "folder-move") {
                            if let summary { movingPage = summary }
                        }
                    }
                    Section {
                        // funktion: shell.archiv-holen
                        MenuItem(isArchived ? "Aus Archiv holen" : "Archivieren", icon: isArchived ? "undo" : "archive") {
                            toggleArchive(isArchived: isArchived)
                        }
                        MenuItem("Löschen", icon: "trash", role: .destructive) { trash() }
                    }
                } label: {
                    Icon("dots", size: 16)
                        .foregroundStyle(Impala.text2)
                        .frame(width: 30, height: 30)
                        .background(Impala.surface.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel("Weitere Optionen")
            }

            // Tabs in der Seitenleiste: Die Tab-Leiste mit der Uhr fehlt hier.
            if tabsPosition == AppTabsPosition.sidebar.rawValue { StatusClock() }
        }
        .padding(.vertical, 2)
        .sheet(item: $shareItem) { item in
            ShareSheet(items: item.items)
        }
        .sheet(item: $movingPage) { p in
            MovePageSheet(page: p)
        }
        .sheet(isPresented: $showHistory) {
            PageHistorySheet(model: model)
        }
        // Kopfdaten nur bei Änderungen an Titel, Icon, Ort, Favorit, Archiv – nicht bei jedem Speichern des Textes
        // (vorher las jedes automatische Speichern die ganze Seite samt Inhalt neu).
        .task(id: "\(model.pageId):\(store.pageMetaRevision)") {
            let pageId = model.pageId
            let core = store.core
            let loaded = await Task.detached(priority: .userInitiated) { () -> (PageSummary?, Bool, Bool) in
                guard let detail = core.page(id: pageId) else { return (nil, false, false) }
                return (detail.summary, detail.archived, core.pageDb(id: pageId) != nil)
            }.value
            if !Task.isCancelled {
                summary = loaded.0
                isArchived = loaded.1
                isDb = loaded.2
            }
        }
        // Markierungen zählen aus dem gespeicherten Text des Editors (eigene wie übernommene Stände).
        .task(id: "\(model.pageId):\(model.savedRevision)") {
            if marks > 0 || model.savedRevision > 0 { try? await Task.sleep(for: .milliseconds(300)) }
            guard !Task.isCancelled else { return }
            let content = model.savedContent
            let count = await Task.detached(priority: .utility) { highlightCount(content) }.value
            if !Task.isCancelled { marks = count }
        }
    }

    private func toggleFavorite() {
        let isFavorite = summary?.favorite == true
        let haptic = UIImpactFeedbackGenerator(style: .medium)
        haptic.impactOccurred()
        try? store.core.setPageFavorite(id: model.pageId, favorite: !isFavorite)
    }

    private func toggleTemplate() {
        let isTemplate = summary?.isTemplate == true
        try? store.core.setPageTemplate(id: model.pageId, isTemplate: !isTemplate)
    }

    private func exportPdf() {
        model.flush()
        model.showToast("PDF wird vorbereitet …")
        Task {
            if let url = await NotePdf.file(core: store.core, pageId: model.pageId, title: model.title) {
                shareItem = ShareItem(items: [url])
            } else {
                model.showToast("PDF konnte nicht erstellt werden.", style: .error)
            }
        }
    }

    private func exportMarkdown() {
        model.flush()
        let page = store.core.page(id: model.pageId)
        let title = model.title.trimmingCharacters(in: .whitespaces)
        let content = page?.content ?? blocksToMarkdown(blocks: model.blocks)
        let fileName = safeFileName(title: title, fallback: "Seite") + ".md"
        let md = title.isEmpty ? content : "# \(title)\n\n\(content)"
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(fileName)
        do {
            try md.write(to: url, atomically: true, encoding: .utf8)
            shareItem = ShareItem(items: [url])
        } catch {
            model.showToast("Markdown-Datei konnte nicht erstellt werden.", style: .error)
        }
    }

    private func copyLink() {
        let link = "#\(model.pageId)"
        UIPasteboard.general.string = link
        let haptic = UIImpactFeedbackGenerator(style: .light)
        haptic.impactOccurred()
        model.showToast("Interner Link kopiert: \(link) — auf anderen Seiten als [Text](\(link)) einfügen.", style: .success)
    }

    private func downloadPdf(pdfId: String) {
        let core = store.core
        let title = model.title.trimmingCharacters(in: .whitespaces)
        let fileName = safeFileName(title: title, fallback: "Dokument") + ".pdf"
        Task {
            let url = await Task.detached { () -> URL? in
                guard let file = attempt("file", { try core.file(id: pdfId) }) ?? nil else { return nil }
                let tmp = FileManager.default.temporaryDirectory.appendingPathComponent(fileName)
                return (try? file.bytes.write(to: tmp)) != nil ? tmp : nil
            }.value
            if let url {
                shareItem = ShareItem(items: [url])
            } else {
                model.showToast("PDF konnte nicht geladen werden.", style: .error)
            }
        }
    }

    private func cardsFromHighlights() {
        model.flush()
        do {
            let count = try store.core.cardsFromHighlights(pageId: model.pageId, deck: nil)
            if count > 0 {
                model.showToast("\(count) Karteikarte(n) erstellt.", style: .success)
            } else {
                model.showToast("Keine neuen Markierungen — für alle gibt es schon Karten.")
            }
        } catch {
            model.showToast("Karten konnten nicht erstellt werden.", style: .error)
        }
    }

    private func duplicate() {
        model.flush()
        if let newId = store.core.duplicate(model.pageId) {
            shell.open(newId)
            model.showToast("Seite dupliziert.", style: .success)
        }
    }

    private func toggleArchive(isArchived: Bool) {
        model.flush()
        if isArchived {
            if attempt("unarchivePage", { try store.core.unarchivePage(id: model.pageId) }) != nil {
                model.showToast("Aus dem Archiv geholt", style: .success)
            }
        } else {
            attempt("archivePage", { try store.core.archivePage(id: model.pageId) })
            model.showToast("Seite archiviert.", style: .success)
        }
    }

    private func trash() {
        model.flush()
        attempt("trashPage", { try store.core.trashPage(id: model.pageId) })
        shell.close(model.pageId)
    }
}

/// Brotkrumen über dem Titel (`.page-chrome` / `.crumbs`): Arbeitsbereich / Eltern / Aktuelle Seite.
private struct Breadcrumbs: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    let pageId: String
    let workspaceId: String?
    let currentTitle: String
    let open: (String) -> Void

    var body: some View {
        let wsName = store.core.workspaces().first(where: { $0.id == workspaceId })?.name ?? "Privat"
        let ancestors = store.core.ancestorsOf(id: pageId)

        HStack(spacing: Space.s1) {
            // Arbeitsbereich: öffnet die Startseite (app.js `data-crumbws` → `openHomeOverview`).
            Button { shell.goHome() } label: {
                Text(wsName)
                    .font(.system(size: TextSize.sm))
                    .foregroundStyle(Impala.text2)
                    .lineLimit(1)
            }
            .buttonStyle(.plain)

            sep

            // Elternseiten
            if ancestors.count > 2 {
                if let first = ancestors.first {
                    crumbButton(first)
                    sep
                    Text("…")
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text2.opacity(0.6))
                    sep
                }
                if let last = ancestors.last {
                    crumbButton(last)
                    sep
                }
            } else {
                ForEach(ancestors, id: \.id) { a in
                    crumbButton(a)
                    sep
                }
            }

            // Aktuelle Seite
            Text(currentTitle.isEmpty ? "Unbenannt" : currentTitle)
                .font(.system(size: TextSize.sm, weight: .semibold))
                .foregroundStyle(Impala.text)
                .lineLimit(1)
        }
        .padding(.vertical, 4)
    }

    private var sep: some View {
        Text("/")
            .font(.system(size: TextSize.sm))
            .foregroundStyle(Impala.text2.opacity(0.4))
            .padding(.horizontal, 2)
    }

    private func crumbButton(_ p: PageSummary) -> some View {
        Button {
            open(p.id)
        } label: {
            Text(PageStyle.title(p))
                .lineLimit(1)
                .font(.system(size: TextSize.sm))
                .foregroundStyle(Impala.text2)
        }
        .buttonStyle(.plain)
        .hoverEffect(.highlight)
    }
}

private struct ShareItem: Identifiable, @unchecked Sendable {
    let id = UUID()
    let items: [Any]
}

/// Zahl für „Karten aus Markierungen (n)“ wie `moreMenuHtml` und `highlightCount` in DeskPageActions.kt:
/// `==…==` und Lücken (Kern).
private func highlightCount(_ content: String) -> Int {
    Int(clozeMarkCount(content: content))
}
