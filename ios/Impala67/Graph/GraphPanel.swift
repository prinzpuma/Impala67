import SwiftUI

/// Details zum gewählten Ort oder zur Region, mit Lernen, Öffnen und Bearbeiten (`.graph-panel` der PWA).
struct GraphPanel: View {
    let map: GraphMap
    @Bindable var model: GraphModel
    let onPick: (GraphModel.Picked) -> Void
    let onStudy: (String?) -> Void
    let onOpen: (String) -> Void

    var body: some View {
        GraphScroll {
            VStack(alignment: .leading, spacing: 0) {
                header
                if let i = model.region {
                    region(i)
                } else if let i = model.node {
                    if model.mode == .topics { skill(i) } else { page(i) }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.s4)
            .padding(.bottom, Space.s4)
        }
        .graphFloating()
    }

    private var header: some View {
        let node = model.node.map { map.nodes[$0] }, region = model.region.map { map.regions[$0] }
        var path: [GraphRegion] = []
        if let node { path = [map.regions[Int(node.island)], map.regions[Int(node.area)]] }
        if let parent = region?.parent { path = [map.regions[Int(parent)]] }
        let steps = Array(path.filter { !$0.name.isEmpty }.enumerated())
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Space.s1) {
                ForEach(steps, id: \.offset) { i, r in
                    if i > 0 { Text("›").foregroundStyle(Impala.text2) }
                    Button(r.name) { onPick(.region(r.id)) }.buttonStyle(.plain).foregroundStyle(Impala.accent).lineLimit(1)
                }
                Spacer(minLength: 0)
                GraphIconButton(icon: "x", label: "Details schließen") { model.pick(nil) }.padding(.trailing, -Space.s3)
            }
            .font(.system(size: TextSize.xs))
            .padding(.top, Space.s1)
            Text(node?.title ?? region?.name ?? "").font(Impala.readFont(size: TextSize.lg, weight: .semibold)).padding(.bottom, Space.s2)
        }
    }

    // MARK: Fach, Thema, Ordner

    @ViewBuilder
    private func region(_ i: Int) -> some View {
        let r = map.regions[i], topics = model.mode == .topics
        let nodes = map.nodes.filter { Int($0.area) == i || Int($0.island) == i }
        if topics {
            let due = nodes.reduce(0) { $0 + Int($1.due) }
            meter(r.value, Impala.fach[Int(r.color)])
            info("\(graphPercent(r.value)) sitzt" + (due > 0 ? " · \(due) fällig" : "") + " · " + count(r.count, "Unterthema", "Unterthemen"))
        } else {
            info(count(r.count, "Seite", "Seiten"))
        }
        let areas = r.parent == nil ? map.regions.filter { $0.parent.map(Int.init) == i && !$0.name.isEmpty } : []
        if areas.count > 1 || (!areas.isEmpty && !topics) {
            heading(topics ? "Themen" : "Ordner")
            ForEach(areas, id: \.id) { GraphRegionRow(region: $0, mode: model.mode, island: false, onPick: onPick).padding(.horizontal, -Space.s2) }
        }
        if areas.count < 2 { rows(topics ? "Unterthemen" : "Seiten", topics ? byNeed(nodes) : nodes) }
    }

    private func byNeed(_ nodes: [GraphNode]) -> [GraphNode] {
        nodes.sorted { $0.due != $1.due ? $0.due > $1.due : $0.kind.rank < $1.kind.rank }
    }

    // MARK: Unterthema

    @ViewBuilder
    private func skill(_ i: Int) -> some View {
        let n = map.nodes[i], related = linked(i, .bridge, out: true) + linked(i, .bridge, out: false)
        if !n.description.isEmpty { info(n.description) }
        HStack(spacing: Space.s2) {
            GraphMark(kind: n.kind)
            Text(n.kind.label).fontWeight(.semibold)
            Spacer(minLength: 0)
            if n.rated > 0 { Text(graphPercent(n.value)).monospacedDigit() }
        }
        .font(.system(size: TextSize.sm))
        if n.kind == .gap {
            info("Dazu hast du noch keine Karte.").padding(.top, Space.s2)
        } else {
            meter(n.value, Impala.tone(n.kind))
            info((n.due > 0 ? "\(n.due) fällig · " : "") + "\(n.rated) von \(count(n.cards, "Karte", "Karten")) gelernt")
            primary("Stapel „\(deckLabel(name: n.deck ?? ""))“ lernen") { onStudy(n.deck) }
        }
        rows("Voraussetzungen", linked(i, .prereq, out: false))
        rows("Baut darauf auf", linked(i, .prereq, out: true))
        rows("Verwandt", related)
        if let synth = model.synth {
            question(synth)
        } else if let other = related.first, n.kind != .gap {
            Button { model.ask(n, other) } label: { wide("Frage zu „\(other.title)“ erstellen") }.buttonStyle(.bordered).padding(.top, Space.s2)
        }
        if model.editing {
            edit(n)
        } else {
            Button { model.edit(n, topic: map.regions[Int(n.area)].id) } label: {
                HStack(spacing: Space.s2) { Icon("pen", size: 14); Text("Bearbeiten") }.font(.system(size: TextSize.sm)).frame(minHeight: 44).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(Impala.accent)
            .padding(.top, Space.s2)
        }
    }

    private func question(_ synth: GraphModel.Synth) -> some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            switch synth {
            case .busy: Text("Verbindungsfrage wird erstellt …").foregroundStyle(Impala.text2)
            case .failed(let text): Text(text)
            case .ready(let q, let saved):
                Text(q.frage).fontWeight(.semibold)
                if !q.antwort.isEmpty { Text(q.antwort).foregroundStyle(Impala.text2) }
                Button(saved ? "Als Karte gespeichert" : "Als Karte speichern") { model.keepQuestion() }.buttonStyle(.bordered).disabled(saved)
            }
        }
        .font(.system(size: TextSize.sm))
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Space.s3)
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .padding(.top, Space.s4)
    }

    @ViewBuilder
    private func edit(_ n: GraphNode) -> some View {
        heading("Bearbeiten")
        VStack(spacing: Space.s2) {
            TextField("Name", text: $model.draftTitle).textFieldStyle(.roundedBorder)
            Picker("Thema", selection: $model.draftTopic) {
                ForEach(model.topics, id: \.id) { Text($0.label).tag($0.id) }
            }
            .pickerStyle(.menu)
            .frame(maxWidth: .infinity, alignment: .leading)
            primary("Speichern") { model.saveSkill(n.id) }
            Button { model.startLink(prereq: true) } label: { wide("Ist Voraussetzung für …") }.buttonStyle(.bordered)
            Button { model.startLink(prereq: false) } label: { wide("Verwandt mit …") }.buttonStyle(.bordered)
        }
    }

    // MARK: Seite

    @ViewBuilder
    private func page(_ i: Int) -> some View {
        let n = map.nodes[i]
        primary(n.kind == .heft ? "Heft öffnen" : "Seite öffnen") { onOpen(n.id) }
        rows("Erwähnt", linked(i, .mention, out: true))
        rows("Erwähnt in", linked(i, .mention, out: false))
    }

    // MARK: Bausteine

    /// Verbundene Orte: mit `out` die Ziele, sonst die Ausgangspunkte.
    private func linked(_ i: Int, _ kind: GraphLinkKind, out: Bool) -> [GraphNode] {
        map.edges.filter { $0.kind == kind && Int(out ? $0.a : $0.b) == i }.map { map.nodes[Int(out ? $0.b : $0.a)] }
    }

    @ViewBuilder
    private func rows(_ title: String, _ nodes: [GraphNode]) -> some View {
        if !nodes.isEmpty {
            heading(title)
            ForEach(nodes, id: \.id) { GraphNodeRow(node: $0, onPick: onPick).padding(.horizontal, -Space.s2) }
        }
    }

    private func wide(_ text: String) -> some View {
        Text(text).font(.system(size: TextSize.base)).lineLimit(1).frame(maxWidth: .infinity, minHeight: 28)
    }

    private func primary(_ text: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { wide(text) }.buttonStyle(.borderedProminent)
    }

    private func heading(_ text: String) -> some View {
        Text(text).font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2).padding(.top, Space.s5).padding(.bottom, Space.s1)
    }

    private func info(_ text: String) -> some View {
        Text(text).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).padding(.bottom, Space.s3)
    }

    private func meter(_ value: Float, _ tone: Color) -> some View {
        Capsule().fill(Impala.surfaceHover)
            .overlay(alignment: .leading) {
                GeometryReader { geo in Capsule().fill(tone).frame(width: geo.size.width * CGFloat(min(max(value, 0), 1))) }
            }
            .frame(height: 6)
            .padding(.vertical, Space.s2)
    }
}
