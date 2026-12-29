import SwiftUI

/// „1 Seite“ / „3 Seiten“ wie `plural` in heft-pages-ui.js.
func seitenZahl(_ n: Int) -> String { "\(n) " + (n == 1 ? "Seite" : "Seiten") }

/// Seitenübersicht des Hefts (heft-pages-ui.js, Android `HeftPagesSheet`/`HeftPagesGrid`): Raster mit
/// Vorschaubildern, die aktive Seite umrandet. Antippen springt zur Seite, Ziehen sortiert um
/// (`heftMovePage`), Halten öffnet Papier und Löschen, „Auswählen“ teilt oder löscht mehrere Seiten auf
/// einmal; seitliches Wischen wählt dabei alle überstrichenen Seiten. Teilen (Export, Link) sitzt hier wie in der PWA und GoodNotes, nicht in der Heft-Leiste.
/// Am Ende „Neue Seite“ (Tippen: Papier der letzten Seite, Halten: Papier wählen).
struct HeftPagesSheet: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    let pageId: String
    let pageIds: [String]
    let currentId: String?
    /// Zählt bei jeder Änderung am Heft hoch, damit die Vorschauen neu zeichnen.
    let revision: Int
    let onJump: (String) -> Void
    let onAdd: (HeftPaperKind?) -> Void
    /// Nach Verschieben, Löschen oder Papierwechsel: Seitenliste neu lesen.
    let onChanged: () -> Void
    /// Schreib-Warteschlange des offenen Hefts (für das Wiederherstellen aus dem Verlauf).
    var writes: HeftCanvas.Coordinator?

    /// Reiter oben wie `heft-pages-seg` der PWA: Seiten oder Verlauf (gesicherte Stände).
    @State private var tab = Tab.pages
    @State private var thumbs: [String: UIImage] = [:]
    /// Papierart je Seite (für das Häkchen im Menü), mit dem Vorschaubild im Hintergrund gelesen.
    @State private var papers: [String: String] = [:]
    @State private var picking = false
    @State private var selected: Set<String> = []
    @State private var deleting: [String] = []
    @State private var dropTarget: String?
    /// Export-Dialog offen: ausgewählte Seiten bzw. nil = aktuelle oder alle.
    @State private var exporting: ExportRequest?
    @State private var share: SharedFile?
    @Environment(\.displayScale) private var displayScale

    private enum Tab: Hashable { case pages, history }

    private struct ExportRequest: Identifiable {
        let id = UUID()
        let only: [String]?
    }

    private static let tileWidth: CGFloat = 150
    private static let space = "heftPages"
    /// Wischen im Auswahlmodus: Lage der Kacheln, wählen oder abwählen, schon überstrichene Seiten.
    @State private var tiles = HeftTileFrames()
    @State private var sweepOn = true
    @State private var swept: Set<String> = []

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                ScrollView {
                    if !picking {
                        Picker("Ansicht", selection: $tab) {
                            Text("Seiten").tag(Tab.pages)
                            Text("Verlauf").tag(Tab.history)
                        }
                        .pickerStyle(.segmented)
                        .frame(maxWidth: 280)
                        .padding(.top, Space.s3)
                    }
                    if tab == .history && !picking {
                        HeftHistoryGrid(pageId: pageId, tileWidth: Self.tileWidth, writes: writes) {
                            onChanged()
                            dismiss()
                        }
                        .padding(.horizontal, 22)
                        .padding(.top, Space.s3)
                        .padding(.bottom, 30)
                    } else {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: Self.tileWidth, maximum: 200), spacing: 18)], spacing: 14) {
                            ForEach(Array(pageIds.enumerated()), id: \.element) { i, id in
                                tile(id, index: i)
                            }
                            if !picking { addTile }
                        }
                        .padding(.horizontal, 22)
                        .padding(.top, Space.s4)
                        .padding(.bottom, 30)
                        .animation(.smooth(duration: 0.3), value: pageIds)
                    }
                }
                .coordinateSpace(.named(Self.space))
                .gesture(HeftPageSweep(enabled: picking, onStart: sweepStart, onMove: sweepMove))
                // Bei der offenen Seite beginnen, nicht immer bei Seite 1.
                .onAppear { if let currentId { proxy.scrollTo(currentId, anchor: .center) } }
            }
            .background(Impala.panel)
            .navigationTitle("Seiten")
            .navigationSubtitle(picking ? "\(selected.count) ausgewählt" : seitenZahl(pageIds.count))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    if picking {
                        Button(selected.count == pageIds.count ? "Keine" : "Alle") {
                            selected = selected.count == pageIds.count ? [] : Set(pageIds)
                        }
                    } else if tab == .pages {
                        Button("Auswählen") { withAnimation(.snappy) { picking = true } }
                    }
                }
                ToolbarItemGroup(placement: .topBarTrailing) {
                    if picking {
                        Button("Fertig") { endPicking() }
                    } else {
                        Menu {
                            Button { exporting = ExportRequest(only: nil) } label: {
                                Label { Text("Exportieren …") } icon: { Icon("upload") }
                            }
                            Button { UIPasteboard.general.string = "#" + pageId } label: {
                                Label { Text("Internen Link kopieren") } icon: { Icon("link") }
                            }
                        } label: { Icon("upload", size: 16) }
                        .accessibilityLabel("Teilen")
                        Button { dismiss() } label: { Icon("x", size: 15) }
                            .accessibilityLabel("Schließen")
                    }
                }
                if picking {
                    ToolbarItem(placement: .bottomBar) {
                        Button {
                            exporting = ExportRequest(only: pageIds.filter { selected.contains($0) })
                        } label: {
                            Label("Teilen (\(selected.count))", systemImage: "square.and.arrow.up")
                        }
                        .disabled(selected.isEmpty)
                    }
                    ToolbarItem(placement: .bottomBar) {
                        Button(role: .destructive) {
                            deleting = pageIds.filter { selected.contains($0) }
                        } label: {
                            Label("Löschen (\(selected.count))", systemImage: "trash")
                        }
                        // Mindestens eine Seite bleibt.
                        .disabled(selected.isEmpty || selected.count >= pageIds.count)
                    }
                }
            }
        }
        .sensoryFeedback(.selection, trigger: selected)
        .sheet(item: $exporting) { req in
            HeftExportSheet(pageId: pageId, pageIds: pageIds, currentId: currentId, only: req.only) { share = $0 }
                .presentationSizing(.form)
        }
        .sheet(item: $share) { ShareSheet(items: $0.urls) }
        .confirmationDialog(
            "Löschen",
            isPresented: Binding(get: { !deleting.isEmpty }, set: { if !$0 { deleting = [] } }),
            titleVisibility: .visible
        ) {
            Button("Löschen", role: .destructive) { remove(deleting) }
            Button("Abbrechen", role: .cancel) { deleting = [] }
        } message: {
            Text(deleting.count == 1 ? "Diese Heftseite wirklich löschen?" : "\(deleting.count) ausgewählte Seiten wirklich löschen?")
        }
    }

    // MARK: Kacheln

    private func tile(_ id: String, index: Int) -> some View {
        let highlighted = picking ? selected.contains(id) : id == currentId
        return Button {
            if picking {
                if selected.contains(id) { selected.remove(id) } else { selected.insert(id) }
            } else {
                onJump(id)
                dismiss()
            }
        } label: {
            VStack(spacing: 6) {
                thumbnail(id, highlighted: highlighted)
                // Seitenzahl als Kapsel; aktiv getönt.
                Text("\(index + 1)")
                    .font(.system(size: TextSize.xs, weight: .semibold).monospacedDigit())
                    .foregroundStyle(highlighted && !picking ? Impala.text : Impala.text2)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 1)
                    .background(highlighted && !picking ? Impala.activeTint : .clear, in: Capsule())
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Seite \(index + 1)")
        .task(id: "\(id)|\(revision)") {
            // Seite laden und rendern dauert bei vollen Seiten lange – im Hintergrund, nie auf dem Hauptthread.
            let core = store.core, pid = pageId, width = Self.tileWidth, scale = displayScale
            let (img, paper) = await Task.detached(priority: .utility) { () -> (UIImage?, String?) in
                let paper = attempt("heftPage", { try core.heftPage(pageId: pid, heftPageId: id) })?.paper
                let img = HeftExport.renderPage(core: core, pageId: pid, heftPageId: id, width: width, scale: scale, imagePixels: 512)
                return (img, paper)
            }.value
            guard !Task.isCancelled else { return }
            if let img { thumbs[id] = img }
            if let paper { papers[id] = paper }
        }
        .draggable(id) {
            thumbnail(id, highlighted: false).frame(width: 110)
        }
        .dropDestination(for: String.self) { items, _ in
            dropTarget = nil
            guard let from = items.first, from != id, pageIds.contains(from) else { return false }
            move(from, to: index)
            return true
        } isTargeted: { on in
            if on { dropTarget = id } else if dropTarget == id { dropTarget = nil }
        }
        .contextMenu { if !picking { menu(id) } }
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(Self.space)) } action: { tiles.rects[id] = $0 }
        .onDisappear { tiles.rects[id] = nil }
    }

    private func thumbnail(_ id: String, highlighted: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.xs)
        return Impala.paper
            .aspectRatio(thumbs[id].map { $0.size.width / $0.size.height } ?? 1000.0 / 1414.0, contentMode: .fit)
            .overlay {
                if let img = thumbs[id] {
                    Image(uiImage: img).resizable().transition(.opacity)
                }
            }
            .clipShape(shape)
            .overlay(shape.strokeBorder(.black.opacity(0.14), lineWidth: 1))
            .shadow(color: .black.opacity(0.18), radius: 6, y: 2)
            .padding(4)
            .overlay {
                // Aktive Seite: Akzentrahmen außen; Ziel beim Ziehen: gestrichelt.
                let ring = RoundedRectangle(cornerRadius: Radius.xs + 4)
                if dropTarget == id {
                    ring.strokeBorder(Impala.accent, style: StrokeStyle(lineWidth: 2, dash: [6, 4]))
                } else if highlighted {
                    ring.strokeBorder(Impala.accent, lineWidth: 2)
                }
            }
            .overlay(alignment: .topTrailing) {
                if picking && selected.contains(id) {
                    Icon("check", size: 14)
                        .foregroundStyle(.white)
                        .frame(width: 26, height: 26)
                        .background(Impala.accent, in: Circle())
                        .padding(10)
                        .transition(.scale.combined(with: .opacity))
                }
            }
            .animation(.snappy, value: dropTarget)
            .animation(.snappy, value: highlighted)
    }

    @ViewBuilder
    private func menu(_ id: String) -> some View {
        let paper = papers[id] ?? ""
        Menu {
            ForEach(HeftPaperKind.allCases) { kind in
                Button {
                    writes?.settleStrokes()
                    _ = attempt("heftSetPaper", { try store.core.heftSetPaper(pageId: pageId, heftPageId: id, paper: kind.rawValue) })
                    writes?.refreshUndoState()
                    onChanged()
                } label: {
                    Label(kind.label, systemImage: kind.rawValue == paper ? "checkmark" : kind.symbol)
                }
            }
        } label: {
            Label("Papier", systemImage: "doc.richtext")
        }
        Divider()
        Button(role: .destructive) { deleting = [id] } label: { Label("Löschen", systemImage: "trash") }
            .disabled(pageIds.count <= 1)
    }

    /// `.heft-pop-add`: getönte Fläche im Seitenformat, „+“ im Kreis, darunter „Neue Seite“.
    private var addTile: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.xs)
        return Button {
            add(nil)
        } label: {
            VStack(spacing: 6) {
                Impala.surface
                    .aspectRatio(1000.0 / 1414.0, contentMode: .fit)
                    .overlay {
                        VStack(spacing: Space.s2) {
                            Icon("plus", size: 20)
                                .foregroundStyle(Impala.text2)
                                .frame(width: 40, height: 40)
                                .background(Impala.activeTint, in: Circle())
                            Text("Neue Seite")
                                .font(.system(size: TextSize.xs, weight: .semibold))
                                .foregroundStyle(Impala.text2)
                                .lineLimit(1)
                        }
                        .padding(Space.s2)
                    }
                    .clipShape(shape)
                    .overlay(shape.strokeBorder(Impala.edgeSoft, style: StrokeStyle(lineWidth: 1.5, dash: [6, 4])))
                    .padding(4)
                Text(" ")
                    .font(.system(size: TextSize.xs))
                    .padding(.vertical, 1)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .contextMenu {
            ForEach(HeftPaperKind.allCases) { kind in
                Button { add(kind) } label: { Label(kind.label, systemImage: kind.symbol) }
            }
        }
        .accessibilityLabel("Neue Seite")
    }

    // MARK: Aktionen

    private func add(_ paper: HeftPaperKind?) {
        onAdd(paper)
    }

    private func move(_ id: String, to index: Int) {
        writes?.settleStrokes()
        _ = attempt("heftMovePage", { try store.core.heftMovePage(pageId: pageId, heftPageId: id, to: UInt32(index)) })
        writes?.refreshUndoState()
        onChanged()
    }

    private func remove(_ ids: [String]) {
        guard !ids.isEmpty else { return }
        // Alle gewählten Seiten als ein atomarer Schritt (ein Rückgängig holt alle zurück).
        deleting = []
        endPicking()
        // Vorher sichern wie PWA und Android: Gelöschtes bleibt über den Verlauf wiederherstellbar.
        let op: @Sendable (ImpalaCore, String) -> Bool = { core, pid in
            HeftHistory.snapshot(core: core, pageId: pid)
            let changes = ids.map { HeftChange.removePage(page: $0) }
            return attempt("heftRemovePages", { try core.heftApply(pageId: pid, changes: changes) }) != nil
        }
        let core = store.core, pid = pageId
        Task {
            let ok: Bool
            if let writes {
                ok = await writes.afterWrites(op)
            } else {
                ok = await Task.detached(priority: .userInitiated) { op(core, pid) }.value
            }
            if ok { for id in ids { thumbs[id] = nil } }
            writes?.refreshUndoState()
            onChanged()
        }
    }

    /// Die erste Seite bestimmt, ob das Wischen wählt oder abwählt.
    private func sweepStart(_ p: CGPoint) {
        swept = []
        guard let id = tiles.page(at: p) else { return }
        sweepOn = !selected.contains(id)
        sweepMove(p)
    }

    private func sweepMove(_ p: CGPoint) {
        guard let id = tiles.page(at: p), pageIds.contains(id), swept.insert(id).inserted else { return }
        if sweepOn { selected.insert(id) } else { selected.remove(id) }
    }

    private func endPicking() {
        withAnimation(.snappy) {
            picking = false
            selected = []
        }
    }
}
