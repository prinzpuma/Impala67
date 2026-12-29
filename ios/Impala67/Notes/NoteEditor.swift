import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// Notiz wie die Seitenansicht der PWA: Brotkrumen, Emoji, großer Titel, Rückverweise, darunter die
/// Blöcke (`markdownToBlocks` im Kern) und die Unterseiten. Antippen macht einen Block zum Eingabefeld;
/// solange einer aktiv ist, schweben Block-Leiste und Slash-/Link-Menü (Liquid Glass) über der Tastatur.
/// Speichert kurz nach dem Tippen über den Kern; fremde Änderungen laden nach, solange hier nichts
/// ungespeichert ist.
struct NoteEditor: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(\.scenePhase) private var scenePhase
    let pageId: String
    @State private var model: NoteModel?

    var body: some View {
        Group {
            if let model, model.pageId == pageId {
                NoteBody(model: model)
            } else {
                Impala.panel
            }
        }
        .task(id: pageId) {
            // Ohne Warten: das Lesen unten läuft auf derselben Schreib-Warteschlange dahinter.
            model?.flush(wait: false)
            let loaded = await NoteModel.load(core: store.core, pageId: pageId)
            guard !Task.isCancelled else { return }
            model = NoteModel(core: store.core, pageId: pageId, loaded: loaded)
            // Was zwischen Lesen und Anzeigen geändert wurde, sofort nachholen.
            model?.applyRemote()
        }
        // Ohne Warten (Hauptthread hinge sonst an der Kern-Sperre eines laufenden Syncs); das nächste Laden
        // läuft auf derselben Schreib-Warteschlange dahinter. Im Hintergrund (unten) wird gewartet.
        .onDisappear { model?.flush(wait: false) }
        .onChange(of: scenePhase) { _, phase in
            if phase != .active { model?.flush() }
        }
        // Jede Änderung der Seite, auch von diesem Gerät (KI, Bridge): sonst überschriebe das nächste
        // Speichern sie mit dem alten Stand. Eigene Speicherungen erkennt `applyRemote` am Inhalt.
        .onChange(of: store.revision) { old, _ in
            if store.touches(pageId, since: old) { model?.applyRemote() }
        }
        .learningTime(LearnContext(category: "notes", sourceId: pageId))
    }
}

private struct NoteBody: View {
    let model: NoteModel
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion
    private var reduceMotion: Bool { systemReduceMotion || AppMotion.isReduced }
    @State private var scroll = NoteScroll()
    /// Oberkante der Bildschirmtastatur und Unterkante der Notiz im Fenster.
    @State private var keyboardTop = CGFloat.infinity
    @State private var bottom: CGFloat = 0
    @State private var linkURL = ""
    @State private var photos: [PhotosPickerItem] = []
    @State private var showIconPicker = false
    @State private var showCoverPicker = false
    /// Cover der Seite (`cover` bzw. eigenes Bild `coverImg`), mit den Metadaten neu gelesen.
    @State private var cover: (name: String, img: String?) = ("", nil)
    @State private var isDbPage = false
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        ScrollViewReader { proxy in note(proxy) }
    }

    private func note(_ proxy: ScrollViewProxy) -> some View {
        let editing = model.activeId != nil
        // Beim Bearbeiten weicht die Shell der Tastatur nicht aus (`editingNote`), sonst schon.
        let keyboard = editing ? max(0, bottom - keyboardTop) : 0
        return ScrollView {
            VStack(alignment: .leading, spacing: density == AppDensity.compact.rawValue ? Space.s2 : Space.s3) {
                PageChrome(model: model, onPickIcon: { showIconPicker = true }, onPickCover: { showCoverPicker = true })
                ArchivedBanner(pageId: model.pageId) { model.showToast($0, style: .success) }
                if !cover.name.isEmpty || cover.img != nil {
                    NoteCover(cover: cover.name, coverImg: cover.img) { showCoverPicker = true }
                        // Icon ragt wie in der PWA unten ins Cover (`.page-cover + .page-heading`).
                        .padding(.bottom, -38)
                    NoteEmoji(pageId: model.pageId, onCover: true) { showIconPicker = true }
                        .padding(.horizontal, Space.s4)
                } else {
                    HStack(spacing: Space.s4) {
                        NoteEmoji(pageId: model.pageId) { showIconPicker = true }
                        Button { showCoverPicker = true } label: {
                            HStack(spacing: Space.s1) {
                                Icon("image", size: 14)
                                Text("Cover").font(.system(size: TextSize.xs, weight: .medium))
                            }
                            .foregroundStyle(Impala.text2.opacity(0.45))
                            .padding(.vertical, 2)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .hoverEffect(.highlight)
                    }
                }
                TextField("Unbenannt", text: Binding(get: { model.title }, set: { model.setTitle($0) }))
                    .font(Impala.readFont(size: 34, weight: .bold))
                    .foregroundStyle(Impala.text)
                    .submitLabel(.next)
                    .onSubmit { model.focusFirst() }
                    .riseIn(0)
                BacklinksChip(pageId: model.pageId)
                // Datenbank-Seite: Unterseiten als Karten vor den Blöcken (render.js `dbViewHtml`).
                if isDbPage { DatabaseView(pageId: model.pageId) }
                NoteBlockList(model: model, scroll: scroll) { proxy.scrollTo($0) }
                    .riseIn(1)
                ChildPagesList(pageId: model.pageId, blocks: model.blocks)
                RelatedPagesRow(pageId: model.pageId)
                // Tippen unter dem letzten Block schreibt weiter (wie der Klick unter die Blöcke in der PWA).
                Color.clear
                    .frame(height: 160)
                    .contentShape(Rectangle())
                    .onTapGesture { model.focusEnd() }
            }
            .padding(.horizontal, 48)
            .padding(.top, 40)
            .frame(maxWidth: 820, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
        .scrollDismissesKeyboard(.interactively)
        .tracked(by: scroll)
        .task(id: "\(model.pageId):\(store.pageMetaRevision)") {
            let (core, id) = (store.core, model.pageId)
            let (db, summary) = await Task.detached(priority: .userInitiated) {
                (core.pageDb(id: id) != nil, core.pageSummaries(ids: [id]).first)
            }.value
            guard !Task.isCancelled else { return }
            isDbPage = db
            if let s = summary, cover.name != s.cover || cover.img != s.coverImg {
                withAnimation(.snappy) { cover = (s.cover, s.coverImg) }
            }
        }
        // Dateien aus anderen Apps neben den Blöcken abgelegt: hinter den aktiven Block bzw. ans Ende. Auf den
        // Blöcken selbst nimmt `NoteBlockList` sie an der Stelle unter dem Finger.
        .onDrop(of: [.item], delegate: FileDropDelegate { providers in
            let after = model.activeId
            Task { await model.insertFiles(DroppedFile.load(providers), after: after) }
        })
        .background(Impala.panel)
        .safeAreaInset(edge: .bottom) {
            if model.isPicking {
                PickBar(model: model)
                    .padding(.bottom, Space.s3)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            } else if editing {
                VStack(spacing: Space.s2) {
                    if model.menu != nil {
                        EditorMenuPanel(model: model)
                            .transition(.scale(scale: 0.9, anchor: .bottom).combined(with: .opacity))
                    }
                    BlockBar(model: model)
                }
                .padding(.bottom, Space.s3 + keyboard)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height in
                    scroll.covered = height
                    // Erst nach dem Layout, sonst gälte noch die alte Lage der Schreibmarke.
                    DispatchQueue.main.async { scroll.showCaret() }
                }
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .overlay(alignment: .bottom) {
            if let toast = model.toast {
                Text(toast.text)
                    .font(.system(size: TextSize.base))
                    .foregroundStyle(Impala.text)
                    .padding(.horizontal, Space.s4).padding(.vertical, 10)
                    .impalaGlass()
                    .overlay {
                        // Wie die PWA: nur der Rand zeigt Erfolg (grün) oder Fehler (rot).
                        if toast.style != .info {
                            Capsule().stroke((toast.style == .error ? Impala.danger : Impala.success).opacity(0.55), lineWidth: 1)
                        }
                    }
                .padding(.bottom, editing ? 72 + keyboard : 24)
                .transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(reduceMotion ? nil : .spring(duration: 0.35, bounce: 0.2), value: editing)
        .animation(reduceMotion ? nil : .snappy, value: model.picked)
        .animation(reduceMotion ? nil : .snappy(duration: 0.22), value: model.menu?.kind)
        .animation(reduceMotion ? nil : .snappy, value: model.toast)
        .environment(scroll)
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).maxY } action: { bottom = $0 }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            withAnimation(reduceMotion ? nil : .smooth(duration: 0.25)) { keyboardTop = Self.keyboardTop(note) }
        }
        .onChange(of: editing) { _, on in shell.editingNote = on }
        .onDisappear { shell.editingNote = false }
        .environment(\.openURL, OpenURLAction { url in open(url) })
        .sheet(isPresented: $showIconPicker) {
            IconPickerSheet(pageId: model.pageId)
        }
        .sheet(isPresented: $showCoverPicker) {
            NoteCoverSheet(pageId: model.pageId, title: model.title, cover: cover.name, coverImg: cover.img)
        }
        // Beide Knöpfe schließen selbst ab: Setzte das Binding beim Schließen schon `finishLink(nil)`, fände
        // „Einfügen“ danach keine offene Abfrage mehr und der Link fehlte.
        .alert("Link einfügen", isPresented: Binding(get: { model.linkPrompt != nil }, set: { _ in })) {
            TextField("Link-Adresse", text: $linkURL)
                .keyboardType(.URL)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Einfügen") {
                model.finishLink(linkURL)
                linkURL = ""
            }
            Button("Abbrechen", role: .cancel) {
                model.finishLink(nil)
                linkURL = ""
            }
        }
        .fileImporter(
            isPresented: Binding(get: { model.mediaRequest == .pdf || model.mediaRequest == .file },
                                 set: { if !$0 { model.finishMedia() } }),
            allowedContentTypes: model.mediaRequest == .pdf ? [.pdf] : [.item],
            allowsMultipleSelection: true
        ) { result in
            if case .success(let urls) = result { Task { for url in urls { await importFile(url) } } }
        }
        .photosPicker(
            isPresented: Binding(get: { model.mediaRequest == .image }, set: { if !$0 && photos.isEmpty { model.finishMedia() } }),
            selection: $photos, matching: .images
        )
        .onChange(of: photos) { _, items in
            guard !items.isEmpty else { return }
            Task { await importPhotos(items) }
        }
    }

    /// Oberkante der Tastatur im Fenster; unendlich, wenn sie zu ist oder schwebt und nichts verdeckt.
    private static func keyboardTop(_ note: Notification) -> CGFloat {
        guard let end = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue,
              let window = UIApplication.shared.connectedScenes.lazy.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first
        else { return .infinity }
        let frame = window.convert(end, from: window.screen.coordinateSpace)
        return frame.height > 0 && frame.maxY >= window.bounds.maxY - 1 ? frame.minY : .infinity
    }

    // MARK: Links, Medien

    /// Seitenlinks (`#id`) und Wiki-Links öffnen die Seite im Tab; alles andere der Browser.
    private func open(_ url: URL) -> OpenURLAction.Result {
        guard url.scheme == "impala" else { return .systemAction }
        let rest = String(url.path(percentEncoded: false).dropFirst())
        switch url.host() {
        case "page": shell.open(rest)
        case "wiki":
            if let p = store.core.findPageByTitle(title: rest) { shell.open(p.id) } else { model.showToast("Seite nicht gefunden", style: .error) }
        default: break
        }
        return .handled
    }

    private func importFile(_ url: URL) async {
        let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        // Lesen im Hintergrund: große PDFs blockierten sonst den Hauptthread.
        let data = await Task.detached(priority: .userInitiated) { () -> Data? in
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            return try? Data(contentsOf: url)
        }.value
        guard let data, await model.addMedia(data, mime: mime, name: url.lastPathComponent) else {
            model.showToast("Datei konnte nicht gelesen werden.", style: .error)
            return
        }
    }

    private func importPhotos(_ items: [PhotosPickerItem]) async {
        for (i, item) in items.enumerated() {
            let type = item.supportedContentTypes.first { $0.conforms(to: .image) } ?? .jpeg
            let ext = type.preferredFilenameExtension ?? "jpg"
            guard let data = try? await item.loadTransferable(type: Data.self),
                  await model.addMedia(data, mime: type.preferredMIMEType ?? "image/jpeg", name: items.count > 1 ? "Bild \(i + 1).\(ext)" : "Bild.\(ext)")
            else {
                model.showToast("Datei konnte nicht gelesen werden.", style: .error)
                continue
            }
        }
        photos = []
        model.finishMedia()
    }
}

/// „Diese Seite ist archiviert.“ mit „Wiederherstellen“ (render.js `.archived-banner`, PageFooter.kt).
private struct ArchivedBanner: View {
    @Environment(ImpalaStore.self) private var store
    let pageId: String
    let onToast: (String) -> Void
    @State private var isArchived = false

    var body: some View {
        Group {
            if isArchived {
                HStack(spacing: 8) {
                    Icon("archive", size: 16).foregroundStyle(Impala.text2)
                    Text("Diese Seite ist archiviert.")
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text2)
                    Spacer()
                    Button {
                        attempt("unarchivePage", { try store.core.unarchivePage(id: pageId) })
                        onToast("Wiederhergestellt.")
                    } label: {
                        HStack(spacing: 4) {
                            Icon("undo", size: 13)
                            Text("Wiederherstellen")
                        }
                        .font(.system(size: TextSize.sm, weight: .medium))
                        .foregroundStyle(Impala.accent)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 4)
                        .background(Impala.activeTint, in: Capsule())
                    }
                    .buttonStyle(.plain)
                }
                .padding(.horizontal, Space.s3)
                .padding(.vertical, 8)
                .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
            }
        }
        .task(id: "\(pageId):\(store.pageMetaRevision)") {
            let core = store.core
            let next = await Task.detached(priority: .userInitiated) { () -> Bool in
                core.page(id: pageId)?.archived == true
            }.value
            if !Task.isCancelled {
                isArchived = next
            }
        }
    }
}

/// Leiste der Mehrfachauswahl: Anzahl, Kopieren, Ausschneiden, Duplizieren, Löschen, Alle, Fertig.
private struct PickBar: View {
    let model: NoteModel

    var body: some View {
        let n = model.picked.count
        HStack(spacing: Space.s4) {
            Text(n == 1 ? "1 Block" : "\(n) Blöcke")
                .font(.system(size: TextSize.sm, weight: .semibold))
                .foregroundStyle(Impala.text)
                .monospacedDigit()
            Button { model.copyPicked() } label: { Icon("copy", size: 16) }
                .accessibilityLabel("Kopieren")
                .keyboardShortcut("c", modifiers: .command)
            Button("Ausschneiden") { model.cutPicked() }
                .keyboardShortcut("x", modifiers: .command)
            Button { model.duplicatePicked() } label: { Icon("pages-stack", size: 16) }
                .accessibilityLabel("Duplizieren")
            Button(role: .destructive) { model.deletePicked() } label: { Icon("trash", size: 16) }
                .accessibilityLabel("Löschen")
                .keyboardShortcut(.delete, modifiers: [])
            Button("Alle") { model.pickAll() }
            Button("Fertig") { model.clearPicks() }
                .fontWeight(.semibold)
                .keyboardShortcut(.escape, modifiers: [])
        }
        .font(.system(size: TextSize.sm))
        .foregroundStyle(Impala.text2)
        .padding(.horizontal, Space.s4)
        .frame(minHeight: 44)
        .impalaGlass(interactive: true)
    }
}
