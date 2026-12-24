import SwiftUI

/// Höhe schwebender Leisten und Zeilen: Kompakt verkleinert nur die Maße.
@MainActor private var barHeight: CGFloat { AppDensity.current.isCompact ? 40 : 44 }

extension View {
    /// Schwebende Fläche über der Karte.
    func graphFloating() -> some View { impalaGlass(in: RoundedRectangle(cornerRadius: Radius.lg, style: .continuous)) }
}

/// Runder Symbolknopf der schwebenden Leisten.
struct GraphIconButton: View {
    let icon: String
    let label: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Icon(icon, size: 16).foregroundStyle(Impala.text2).frame(width: barHeight, height: barHeight).contentShape(Circle())
        }
        .buttonStyle(.plain)
        .hoverEffect(.highlight)
        .accessibilityLabel(label)
    }
}

/// So hoch wie der Inhalt, höchstens so hoch wie der Platz; dann scrollt er.
struct GraphScroll<Content: View>: View {
    var limit = CGFloat.infinity
    @ViewBuilder let content: Content
    @State private var height: CGFloat = 120

    var body: some View {
        ScrollView {
            content.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(maxHeight: min(height, limit))
    }
}

/// Name der Ansicht und Umschalter Themen | Seiten.
struct GraphTitle: View {
    let model: GraphModel

    var body: some View {
        HStack(spacing: Space.s3) {
            Text("Wissensgraph").font(.system(size: TextSize.md, weight: .semibold)).lineLimit(1)
            Picker("Ansicht", selection: Binding(get: { model.mode }, set: { model.show($0) })) {
                ForEach(GraphModel.Mode.allCases) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            .fixedSize()
        }
        .padding(.leading, Space.s4)
        .padding(.trailing, Space.s2)
        .frame(height: barHeight + 8)
        .graphFloating()
    }
}

/// Suche, „Neu analysieren“ und Schließen.
struct GraphTools: View {
    @Bindable var model: GraphModel
    var searching: FocusState<Bool>.Binding
    let onFirst: () -> Void
    let onClose: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            Icon("search", size: 16).foregroundStyle(Impala.text2).padding(.horizontal, Space.s3)
            TextField("Auf der Karte suchen", text: $model.query)
                .font(.system(size: TextSize.base))
                .focused(searching)
                .submitLabel(.search)
                .autocorrectionDisabled()
                .onSubmit(onFirst)
            if model.mode == .topics, model.map != nil {
                GraphIconButton(icon: "sync", label: "Neu analysieren") { model.analyse() }
            }
            GraphIconButton(icon: "x", label: "Schließen", action: onClose)
                .keyboardShortcut(.cancelAction)
        }
        .padding(.trailing, Space.s1)
        .frame(height: barHeight + 8)
        .graphFloating()
    }
}

struct GraphStatusBar: View {
    let status: GraphModel.Status
    let model: GraphModel

    var body: some View {
        HStack(spacing: Space.s2) {
            if status.busy { ProgressView().controlSize(.small) }
            VStack(alignment: .leading, spacing: 0) {
                Text(status.title).fontWeight(.semibold)
                if !status.text.isEmpty { Text(status.text).foregroundStyle(Impala.text2) }
            }
            .font(.system(size: TextSize.sm))
            .padding(.vertical, Space.s2)
            if let action = status.action {
                Button(action) { model.analyse() }.font(.system(size: TextSize.sm)).buttonStyle(.bordered)
            }
            if !status.busy { GraphIconButton(icon: "x", label: "Meldung schließen") { model.dismissStatus() } }
        }
        .padding(.leading, Space.s4)
        .padding(.trailing, status.busy ? Space.s4 : Space.s1)
        .frame(minHeight: barHeight)
        .fixedSize(horizontal: false, vertical: true)
        .graphFloating()
    }
}

/// Legende; Antippen hebt einen Lernstand auf der Karte hervor.
struct GraphLegend: View {
    let map: GraphMap
    let model: GraphModel
    let vertical: Bool

    private static let topics: [(GraphKind, String)] = [
        (.fragile, "Auffrischen"), (.building, "Im Aufbau"), (.mastered, "Gelernt"), (.discover, "Neu"), (.gap, "Lücke"),
    ]
    private static let pages: [(GraphKind, String)] = [(.note, "Notizen"), (.heft, "Hefte")]

    var body: some View {
        if vertical {
            VStack(spacing: 0) { entries }.padding(Space.s1).frame(width: 172).graphFloating()
        } else {
            ScrollView(.horizontal) { HStack(spacing: 0) { entries }.padding(Space.s1) }
                .scrollIndicators(.hidden)
                .clipShape(RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
                .graphFloating()
        }
    }

    private var entries: some View {
        let shown = (model.mode == .topics ? Self.topics : Self.pages)
            .map { kind, label in (kind: kind, label: label, count: map.nodes.count { $0.kind == kind }) }
            .filter { $0.count > 0 }
        return ForEach(shown, id: \.label) { entry in
            let on = model.filter == entry.kind
            Button { model.filter = on ? nil : entry.kind } label: {
                HStack(spacing: Space.s2) {
                    GraphMark(kind: entry.kind)
                    Text(entry.label).font(.system(size: TextSize.sm))
                    if vertical { Spacer(minLength: 0) }
                    Text("\(entry.count)").font(.system(size: TextSize.xs)).monospacedDigit().foregroundStyle(Impala.text2)
                }
                .padding(.horizontal, 10)
                .frame(height: barHeight)
                .background(on ? Impala.activeTint : .clear, in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(on ? .isSelected : [])
        }
    }
}

/// Nächster Lernschritt; die Stecknadel zeigt ihn auf der Karte.
struct GraphNext: View {
    let map: GraphMap
    let wide: Bool
    let onPick: (String) -> Void

    var body: some View {
        if let next = map.next.map({ map.nodes[Int($0)] }) {
            Button { onPick(next.id) } label: {
                HStack(spacing: Space.s3) {
                    Icon("pin", size: 18).foregroundStyle(Impala.accent)
                    VStack(alignment: .leading, spacing: 0) {
                        Text("Als Nächstes").font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
                        Text(next.title).font(.system(size: TextSize.base, weight: .semibold)).lineLimit(1)
                    }
                    if wide { Spacer(minLength: 0) }
                    Text(next.due > 0 ? "\(next.due) fällig" : next.kind.label)
                        .font(.system(size: TextSize.sm, weight: .semibold))
                        .foregroundStyle(Impala.mapDue)
                        .fixedSize()
                }
                .padding(.leading, Space.s3)
                .padding(.trailing, Space.s4)
                .padding(.vertical, Space.s1)
                .frame(minHeight: 52)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .graphFloating()
        }
    }
}

struct GraphZoom: View {
    let camera: GraphCamera

    var body: some View {
        VStack(spacing: 0) {
            GraphIconButton(icon: "plus", label: "Vergrößern") { camera.zoomStep(1.5) }
            GraphIconButton(icon: "minus", label: "Verkleinern") { camera.zoomStep(1 / 1.5) }
            GraphIconButton(icon: "expand", label: "Ganze Karte") { camera.fitAll() }
        }
        .padding(Space.s1)
        .graphFloating()
    }
}

struct GraphEmpty: View {
    let model: GraphModel

    var body: some View {
        let topics = model.mode == .topics
        VStack(spacing: Space.s2) {
            Text(topics ? "Baue deine Themenlandkarte" : "Noch keine Seiten").font(Impala.readFont(size: 24, weight: .semibold))
            Text(topics ? "Die KI ordnet deine Karteikarten in Fächer und Themen. Jedes Fach wird eine Insel, und was du lernst, färbt sich ein."
                : "Lege eine Notiz oder ein Heft an, dann erscheint die Seite hier.")
                .font(.system(size: TextSize.md))
                .foregroundStyle(Impala.text2)
            if topics {
                Button("Jetzt analysieren") { model.analyse() }.buttonStyle(.borderedProminent).controlSize(.large).padding(.top, Space.s2)
            }
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: 420)
        .padding(Space.s6)
    }
}

/// Ohne Eingabe das Verzeichnis der Inseln, sonst passende Regionen und Orte.
struct GraphResults: View {
    let model: GraphModel
    let onPick: (GraphModel.Picked) -> Void

    private static func found(_ model: GraphModel) -> (regions: [GraphRegion], nodes: [GraphNode]) {
        guard let map = model.map else { return ([], []) }
        let q = model.query.trimmingCharacters(in: .whitespaces)
        let regions = map.regions.filter { !$0.name.isEmpty && (q.isEmpty ? $0.parent == nil : $0.name.localizedCaseInsensitiveContains(q)) }
        let nodes = q.isEmpty ? [] : map.nodes.filter { model.matches($0) }
        return (Array(regions.prefix(q.isEmpty ? 60 : 4)), Array(nodes.prefix(12)))
    }

    static func first(_ model: GraphModel) -> GraphModel.Picked? {
        let (regions, nodes) = found(model)
        if let region = regions.first { return .region(region.id) }
        return nodes.first.map { GraphModel.Picked.node($0.id) }
    }

    var body: some View {
        let (regions, nodes) = Self.found(model)
        GraphScroll(limit: 420) {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(regions, id: \.id) { GraphRegionRow(region: $0, mode: model.mode, island: true, onPick: onPick) }
                ForEach(nodes, id: \.id) { GraphNodeRow(node: $0, onPick: onPick) }
                if regions.isEmpty, nodes.isEmpty {
                    Text("Nichts gefunden").font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).padding(Space.s3)
                }
            }
            .padding(Space.s1)
        }
        .graphFloating()
    }
}
