import SwiftUI

/// Wissensgraph als Landkarte (web/graph.js), bildschirmfüllend: Kopfzeile, Suche, Legende und Details
/// schweben über der Karte. Schmal (unter 760 pt) kommen die Details von unten.
struct GraphView: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @State private var model: GraphModel
    @State private var controlsInset: CGFloat = 0
    @FocusState private var searching: Bool

    init(store: ImpalaStore, chat: ChatModel) {
        _model = State(initialValue: GraphModel(store: store, chat: chat))
    }

    /// Neu lesen, wenn sich die Ansicht oder ihre Daten ändern.
    private struct Source: Equatable {
        let mode: GraphModel.Mode
        let revision: Int
    }

    private var open: Bool { model.node != nil || model.region != nil }

    var body: some View {
        GeometryReader { geo in
            let narrow = geo.size.width < 760
            ZStack {
                GraphCanvas(camera: model.camera, focus: model.focus, onTap: { tap($0, narrow: narrow) })
                    .ignoresSafeArea()
                if model.loaded, model.map == nil { GraphEmpty(model: model) }
                if let map = model.map { bottom(map, narrow: narrow, height: geo.size.height) }
                top(narrow: narrow)
            }
            .onChange(of: insets(geo, narrow: narrow), initial: true) { _, next in model.camera.insets = next }
        }
        .background(Impala.bg0.ignoresSafeArea())
        .background(WindowControlsInset(leading: $controlsInset))
        .foregroundStyle(Impala.text)
        .animation(AppMotion.isReduced ? nil : .smooth(duration: 0.25), value: open)
        .task(id: Source(mode: model.mode, revision: model.mode == .topics ? store.cardsRevision : store.pageMetaRevision)) { await model.load() }
    }

    /// Ränder, die Kopfzeile, Leiste unten und Details verdecken.
    private func insets(_ geo: GeometryProxy, narrow: Bool) -> EdgeInsets {
        let safe = geo.safeAreaInsets, status: CGFloat = model.shownStatus == nil ? 0 : 48
        return EdgeInsets(
            top: safe.top + (narrow ? 128 : 76) + status,
            leading: safe.leading + 24,
            bottom: safe.bottom + (narrow ? (open ? geo.size.height * 0.46 + 16 : 148) : 84),
            trailing: safe.trailing + (open && !narrow ? 372 : 24)
        )
    }

    private func tap(_ hit: GraphCamera.Hit, narrow: Bool) {
        guard let map = model.map else { return }
        searching = false
        model.query = ""
        switch hit {
        case .node(let i): model.pick(.node(map.nodes[i].id), fly: narrow)
        case .region(let i): if model.linking == nil { model.pick(.region(map.regions[i].id), fly: true) }
        case .water: if model.linking == nil { model.pick(nil) }
        }
    }

    private func go(_ next: GraphModel.Picked) {
        searching = false
        model.query = ""
        model.pick(next, fly: true)
    }

    private func close() { shell.sheet = nil }

    // MARK: Oben

    private func top(narrow: Bool) -> some View {
        let layout = narrow ? AnyLayout(VStackLayout(alignment: .leading, spacing: Space.s2)) : AnyLayout(HStackLayout(alignment: .top, spacing: Space.s3))
        return ZStack(alignment: .top) {
            VStack(alignment: .trailing, spacing: Space.s2) {
                layout {
                    GraphTitle(model: model).padding(.leading, controlsInset)
                    if !narrow { Spacer(minLength: 0) }
                    GraphTools(model: model, searching: $searching, onFirst: { if let first = GraphResults.first(model) { go(first) } }, onClose: close)
                        .frame(maxWidth: narrow ? .infinity : 380)
                }
                if narrow { status }
                if searching, model.map != nil {
                    GraphResults(model: model, onPick: go).frame(maxWidth: narrow ? .infinity : 340).layoutPriority(1)
                }
                Spacer(minLength: 0)
            }
            if !narrow { status.padding(.top, 60) }
        }
        .padding(Space.s3)
    }

    @ViewBuilder
    private var status: some View {
        if let s = model.shownStatus { GraphStatusBar(status: s, model: model) }
    }

    // MARK: Unten und rechts

    @ViewBuilder
    private func bottom(_ map: GraphMap, narrow: Bool, height: CGFloat) -> some View {
        if narrow {
            VStack(alignment: .leading, spacing: Space.s2) {
                Spacer(minLength: 0)
                if open {
                    panel(map).frame(maxHeight: height * 0.46, alignment: .bottom)
                } else {
                    if model.linking == nil { GraphNext(map: map, wide: true) { go(.node($0)) } }
                    GraphLegend(map: map, model: model, vertical: false)
                }
            }
            .padding(Space.s3)
        } else {
            ZStack {
                GraphLegend(map: map, model: model, vertical: true)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomLeading)
                if open {
                    panel(map).frame(width: 336)
                        .padding(.top, 60)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                        .transition(.move(edge: .trailing).combined(with: .opacity))
                } else {
                    if model.linking == nil {
                        GraphNext(map: map, wide: false) { go(.node($0)) }
                            .frame(maxWidth: 400)
                            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottom)
                    }
                    GraphZoom(camera: model.camera)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .bottomTrailing)
                }
            }
            .padding(Space.s3)
        }
    }

    private func panel(_ map: GraphMap) -> some View {
        GraphPanel(map: map, model: model, onPick: go, onStudy: { deck in
            close()
            shell.openCards(.review(deck: deck == "Standard" ? nil : deck))
        }, onOpen: { id in
            close()
            shell.open(id)
        })
    }
}
