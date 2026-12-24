import SwiftUI

/// Auf der Karte hervorgehoben: gewählter Ort oder Region, sonst die Treffer von Legende und Suche.
struct GraphFocus {
    var node: Int?
    var region: Int?
    var hover: Int?
    var match: ((GraphNode) -> Bool)?
}

extension Impala {
    /// --fach-0 … --fach-8: Farben der Fächer; 0 = ohne Fach.
    static let fach: [Color] = [0x8B8B96, 0x5A92F0, 0xE2A33C, 0xB482EA, 0x35B5A6, 0xEA7291, 0x93BD4B, 0x58BFE0, 0xDC8560]
        .map { Color(uiColor: UIColor(hex: $0)) }
    /// `--map-due`: Gelb und Rot der PWA gemischt.
    static let mapDue = mapColor(light: 0xBF621F, dark: 0xEB9F5F)
    static let mapGap = mapColor(light: 0x8A67AB, dark: 0x9A6DD7)

    private static func mapColor(light: UInt32, dark: UInt32) -> Color {
        Color(uiColor: UIColor { UIColor(hex: $0.userInterfaceStyle == .dark ? dark : light) })
    }

    /// Farbe des Lernstands; Seiten tragen auf der Karte die Farbe ihres Fachs.
    static func tone(_ kind: GraphKind) -> Color {
        switch kind {
        case .mastered: success
        case .building: accent
        case .fragile: mapDue
        case .gap: mapGap
        case .discover, .note, .heft: text2
        }
    }
}

/// Ein Bild der Landkarte: Inseln, Gebiete, Orte und Wege kommen fertig angeordnet aus dem Kern
/// (core/impala-karte). Vorlage ist web/graph-map.js, Android zeichnet dieselbe Karte mit denselben Maßen.
struct GraphPainter {
    let map: GraphMap
    let shapes: [GraphCamera.Shape]
    let near: [Set<Int>]
    let focus: GraphFocus
    let center: CGPoint
    let z: CGFloat
    let size: CGSize
    private var px: CGFloat { 1 / z }

    @MainActor
    init(map: GraphMap, camera: GraphCamera, focus: GraphFocus, size: CGSize) {
        self.map = map
        shapes = camera.shapes
        near = camera.near
        center = camera.center
        z = camera.zoom
        self.focus = focus
        self.size = size
    }

    func paint(_ ctx: GraphicsContext) {
        var world = ctx
        world.translateBy(x: size.width / 2 - center.x * z, y: size.height / 2 - center.y * z)
        world.scaleBy(x: z, y: z)
        for i in map.regions.indices { region(i, world) }
        for e in map.edges { edge(e, world) }
        let seen = map.nodes.indices.filter { visible(map.nodes[$0].at, 100) }
        for i in seen { place(i, world) }
        // Ein Schein in Landfarbe trennt die Namen von Wegen und Rändern
        world.drawLayer { layer in
            layer.addFilter(.shadow(color: Impala.panel, radius: 1.5))
            layer.addFilter(.shadow(color: Impala.panel, radius: 1))
            for i in seen { placeName(i, layer) }
        }
        ctx.drawLayer { layer in
            layer.addFilter(.shadow(color: Impala.bg0, radius: 2))
            for i in map.regions.indices where map.regions[i].parent == nil { regionName(i, layer) }
        }
        for i in map.regions.indices where map.regions[i].parent != nil { regionName(i, ctx) }
        if focus.node == nil, let next = map.next {
            let n = map.nodes[Int(next)]
            pin(at: screen(CGPoint(x: n.at.x, y: n.at.y - n.radius - 4)), scale: min(max(z, 0.6), 1.15), ctx)
        }
    }

    private func screen(_ p: CGPoint) -> CGPoint {
        CGPoint(x: (p.x - center.x) * z + size.width / 2, y: (p.y - center.y) * z + size.height / 2)
    }

    private func visible(_ p: CGPoint, _ r: CGFloat) -> Bool {
        let at = screen(p), m = r * z
        return at.x > -m && at.y > -m && at.x < size.width + m && at.y < size.height + m
    }

    private func fade(from: CGFloat) -> CGFloat { min(max((z - from + 0.06) / 0.1, 0), 1) }

    /// Wie deutlich ein Ort erscheint: Auswahl und Nachbarn, sonst die gewählte Region bzw. der Filter.
    private func strength(_ i: Int) -> CGFloat {
        if let chosen = focus.node { return i == chosen || near[chosen].contains(i) ? 1 : 0.28 }
        let node = map.nodes[i]
        if let match = focus.match, !match(node) { return 0.16 }
        if let r = focus.region, Int(node.area) != r, Int(node.island) != r { return 0.35 }
        return 1
    }

    // MARK: Land und Wege

    private func region(_ i: Int, _ ctx: GraphicsContext) {
        let r = map.regions[i], box = r.bounds
        guard visible(CGPoint(x: box.midX, y: box.midY), max(box.width, box.height) / 2 + 160) else { return }
        let fach = Impala.fach[Int(r.color)], shape = shapes[i], chosen = i == focus.region
        if r.parent == nil {
            for (n, line) in shape.contours.enumerated() {
                ctx.stroke(line, with: .color(fach.opacity(n * 2 < shape.contours.count ? 0.34 : 0.16)), lineWidth: px)
            }
            ctx.fill(shape.outline, with: .color(Impala.panel))
            ctx.stroke(shape.outline, with: .color(fach.opacity(chosen ? 1 : 0.6)), lineWidth: (chosen ? 2.5 : 1.4) * px)
        } else if !r.name.isEmpty {
            // Gelerntes Gebiet ist eingefärbt, unbekanntes bleibt ein weißer Fleck
            ctx.fill(shape.outline, with: .color(fach.opacity(0.05 + 0.3 * Double(r.value))))
            let style = StrokeStyle(lineWidth: (chosen ? 2.5 : 1) * px, dash: r.value == 0 ? [5 * px, 5 * px] : [])
            ctx.stroke(shape.outline, with: .color(fach.opacity(chosen ? 1 : 0.4)), style: style)
        }
    }

    private func edge(_ e: GraphEdge, _ ctx: GraphicsContext) {
        let a = Int(e.a), b = Int(e.b), prereq = e.kind == .prereq
        let own = focus.node != nil && (a == focus.node || b == focus.node)
        if !prereq, !own, focus.node != nil || map.edges.count > 1500 || z < GraphCamera.areasFrom { return }
        let p = e.path.map { CGFloat($0) }
        let from = CGPoint(x: p[0], y: p[1]), over = CGPoint(x: p[2], y: p[3]), to = CGPoint(x: p[4], y: p[5])
        guard visible(CGPoint(x: (from.x + to.x) / 2, y: (from.y + to.y) / 2), hypot(to.x - from.x, to.y - from.y) / 2 + 60) else { return }
        let alpha = own ? 0.95 : (prereq ? 0.42 : 0.2) * min(strength(a), strength(b))
        let color = GraphicsContext.Shading.color((own ? Impala.accent : Impala.text2).opacity(Double(alpha)))
        let dash: [CGFloat] = switch e.kind {
        case .prereq: []
        case .bridge: [1, 7]
        case .mention: [5, 6]
        }
        let line = Path { $0.move(to: from); $0.addQuadCurve(to: to, control: over) }
        ctx.stroke(line, with: color, style: StrokeStyle(lineWidth: max(own ? 2.2 : 1.4, 0.8 * px), lineCap: .round, dash: dash))
        guard e.kind != .bridge, z >= GraphCamera.areasFrom else { return }
        let angle = atan2(to.y - over.y, to.x - over.x)
        let tip = Path { t in
            t.move(to: to)
            t.addLine(to: CGPoint(x: to.x - 9 * cos(angle - 0.45), y: to.y - 9 * sin(angle - 0.45)))
            t.addLine(to: CGPoint(x: to.x - 9 * cos(angle + 0.45), y: to.y - 9 * sin(angle + 0.45)))
            t.closeSubpath()
        }
        ctx.fill(tip, with: color)
    }

    // MARK: Orte

    private func circle(_ at: CGPoint, _ r: CGFloat) -> Path {
        Path(ellipseIn: CGRect(x: at.x - r, y: at.y - r, width: 2 * r, height: 2 * r))
    }

    private func place(_ i: Int, _ base: GraphicsContext) {
        let n = map.nodes[i], at = n.at, r = n.radius
        var ctx = base
        ctx.opacity = Double(strength(i))
        let page = n.kind == .note || n.kind == .heft
        let tone = page ? Impala.fach[Int(map.regions[Int(n.island)].color)] : Impala.tone(n.kind)
        if z < GraphCamera.areasFrom {
            ctx.fill(circle(at, max(r * 0.8, 2.5 * px)), with: .color(tone))
        } else if page {
            // Notiz als Punkt, Heft als Blatt
            let sheet = CGRect(x: at.x - r * 0.8, y: at.y - r, width: r * 1.6, height: r * 2)
            let shape = n.kind == .heft ? Path(roundedRect: sheet, cornerRadius: 4) : circle(at, r)
            ctx.fill(shape, with: .color(tone))
            ctx.stroke(shape, with: .color(Impala.panel), lineWidth: 2.5)
        } else {
            skill(n, tone, ctx)
        }
        if i == focus.node || i == focus.hover {
            ctx.opacity = i == focus.node ? 1 : 0.5
            ctx.stroke(circle(at, r + 6), with: .color(Impala.accent), lineWidth: max(2.5, 2 * px))
        }
    }

    /// Lernstand ohne Farbe lesbar: Ring = Erinnerung, Zahl = fällig, Haken = gelernt, gestrichelt = Lücke.
    private func skill(_ n: GraphNode, _ tone: Color, _ ctx: GraphicsContext) {
        let at = n.at, r = n.radius, done = n.kind == .mastered, ring = circle(at, r)
        ctx.fill(ring, with: .color(done ? tone : Impala.panel))
        if n.kind == .gap {
            ctx.stroke(ring, with: .color(tone), style: StrokeStyle(lineWidth: 3.2, lineCap: .round, dash: [3, 5.5]))
        } else {
            ctx.stroke(ring, with: .color(tone.opacity(n.kind == .discover ? 0.55 : 0.25)), lineWidth: 3.2)
        }
        if n.kind == .building || n.kind == .fragile {
            let arc = Path { $0.addArc(center: at, radius: r, startAngle: .degrees(-90), endAngle: .degrees(-90 + 360 * Double(n.value)), clockwise: false) }
            ctx.stroke(arc, with: .color(tone), style: StrokeStyle(lineWidth: 3.2, lineCap: .round))
        }
        if done {
            let check = Path { p in
                p.move(to: CGPoint(x: at.x - r * 0.38, y: at.y + r * 0.02))
                p.addLine(to: CGPoint(x: at.x - r * 0.1, y: at.y + r * 0.32))
                p.addLine(to: CGPoint(x: at.x + r * 0.42, y: at.y - r * 0.3))
            }
            ctx.stroke(check, with: .color(Impala.panel), style: StrokeStyle(lineWidth: 2.6, lineCap: .round, lineJoin: .round))
        }
        let sign = n.due > 0 ? String(n.due) : n.kind == .gap ? "?" : ""
        guard !sign.isEmpty else { return }
        let font = Font.system(size: min(13, r * (sign.count > 2 ? 0.72 : 0.95)), weight: .bold)
        ctx.draw(Text(sign).font(font).foregroundStyle(tone), at: at)
    }

    // MARK: Namen

    private func placeName(_ i: Int, _ base: GraphicsContext) {
        let chosen = i == focus.node, show = chosen ? 1 : fade(from: GraphCamera.placesFrom)
        guard show > 0 else { return }
        let n = map.nodes[i], k = min(max(px, 1), 1.35)
        var ctx = base
        ctx.opacity = Double(strength(i) * show)
        for (row, line) in n.lines.enumerated() {
            let text = Text(line).font(.system(size: 12.5 * k, weight: chosen ? .semibold : .medium)).foregroundStyle(Impala.text)
            ctx.draw(text, at: CGPoint(x: n.at.x, y: n.at.y + n.radius + 7 + CGFloat(row) * 15.25 * k), anchor: .top)
        }
    }

    /// Namen stehen in fester Bildschirmgröße über Inseln und Gebieten; zu lange werden kleiner und dann gekürzt.
    private func regionName(_ i: Int, _ base: GraphicsContext) {
        let r = map.regions[i], island = r.parent == nil, show = island ? 1 : fade(from: GraphCamera.areasFrom)
        let at = screen(CGPoint(x: CGFloat(r.label[0]), y: CGFloat(r.label[1])))
        guard !r.name.isEmpty, show > 0, at.x > -300, at.y > -60, at.x < size.width + 300, at.y < size.height + 60 else { return }
        var quiet = focus.node != nil
        if let chosen = focus.region, chosen != i {
            quiet = quiet || (r.parent.map(Int.init) != chosen && map.regions[chosen].parent.map(Int.init) != i)
        }
        var ctx = base
        ctx.opacity = Double(show) * (quiet ? 0.55 : 1)
        var points = island ? 21 * min(max(z / 0.36, 0.6), 1) : 13 * min(max(z * 1.2, 0.85), 1.25)
        // Der Abstand der Inseln ist 180 Einheiten: So berühren sich zwei Namen nie
        let room = island ? (r.bounds.width + 170) * z : r.bounds.width * z + 10
        func text(_ name: String) -> GraphicsContext.ResolvedText {
            let font = Font.custom("Literata", fixedSize: points).weight(.semibold)
            return ctx.resolve(Text(name).font(island ? font : font.italic()).foregroundStyle(Impala.text))
        }
        func width(_ t: GraphicsContext.ResolvedText) -> CGFloat { t.measure(in: CGSize(width: 4000, height: 200)).width }
        var label = text(r.name)
        let full = width(label)
        if full > room {
            points = max(points * room / full, island ? 11 : 10.5)
            label = text(r.name)
            var letters = r.name.count
            while letters > 3, width(label) > room {
                letters -= 1
                label = text(r.name.prefix(letters).trimmingCharacters(in: .whitespaces) + "…")
            }
        }
        ctx.draw(label, at: CGPoint(x: at.x, y: island ? at.y - 6 : at.y), anchor: island ? .bottom : .center)
    }

    /// Stecknadel am nächsten Lernschritt, Spitze bei `at`.
    private func pin(at p: CGPoint, scale k: CGFloat, _ ctx: GraphicsContext) {
        let head = CGPoint(x: p.x, y: p.y - 19 * k)
        let shape = Path { s in
            s.move(to: p)
            s.addCurve(to: CGPoint(x: p.x - 10 * k, y: head.y), control1: CGPoint(x: p.x - 4 * k, y: p.y - 8 * k), control2: CGPoint(x: p.x - 10 * k, y: p.y - 12 * k))
            s.addArc(center: head, radius: 10 * k, startAngle: .degrees(180), endAngle: .degrees(360), clockwise: false)
            s.addCurve(to: p, control1: CGPoint(x: p.x + 10 * k, y: p.y - 12 * k), control2: CGPoint(x: p.x + 4 * k, y: p.y - 8 * k))
            s.closeSubpath()
        }
        ctx.stroke(shape, with: .color(Impala.panel), lineWidth: 2 * k)
        ctx.fill(shape, with: .color(Impala.accent))
        ctx.fill(circle(head, 3.6 * k), with: .color(Impala.onAccent))
    }
}
