import SwiftUI

/// Verschobene Optionsleiste: linke obere Ecke im Heft und Rand, an dem sie senkrecht angedockt ist.
struct HeftTrayPos: Equatable {
    enum Side { case left, right }
    var at: CGPoint
    var side: Side?
}

/// Ebene über dem ganzen Heft; Koordinaten der Optionsleiste und der Werkzeug-Pille beziehen sich darauf.
let heftSpace = "heft"

// funktion: heft.optionsleiste-verschieben
/// Optionen des aktiven Werkzeugs (`.heft-tray`): anfangs unter der Werkzeug-Pille (`home` = Mitte der
/// Oberkante), am Griff ⠿ frei verschiebbar. Am linken und rechten Rand dockt sie senkrecht an. Die Lage
/// gilt für die Sitzung und alle Hefte (`trayPos` in heft-chrome.js).
struct HeftTray: View {
    let tools: HeftTools
    let home: CGPoint

    /// Zuletzt gezeichnete Lage: Dort beginnt das Ziehen. Ohne Neuzeichnen gemerkt.
    private final class Placed { var frame = CGRect.zero }
    @State private var placed = Placed()
    @State private var width: CGFloat = 0
    /// Abstand des Fingers zur Ecke der Leiste, solange gezogen wird.
    @State private var grab: CGSize?

    /// Randzone zum Andocken (`TRAY_DOCK_PX`).
    private static let dockZone: CGFloat = 48
    private static let thickness: CGFloat = 48
    private static let gripAlong: CGFloat = 26

    private var vertical: Bool { tools.trayPos?.side != nil }

    var body: some View {
        HeftTrayPlace(pos: tools.trayPos, home: home) {
            if tools.showsTray {
                bar.transition(.opacity)
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .animation(.snappy, value: tools.showsTray)
    }

    private var bar: some View {
        // Ein Layout für beide Richtungen: Der Griff bleibt beim Andocken derselbe, sonst bräche das Ziehen ab.
        let line = vertical ? AnyLayout(VStackLayout(spacing: 2)) : AnyLayout(HStackLayout(spacing: 2))
        // „Präzise“ braucht senkrecht mehr Breite.
        let across = vertical && tools.tool == .eraser ? 72 : Self.thickness
        return line {
            grip
            // Der Griff liegt außerhalb des Scrollbereichs und bleibt immer erreichbar.
            ViewThatFits(in: vertical ? .vertical : .horizontal) {
                HeftTrayOptions(tools: tools, vertical: vertical)
                ScrollView(vertical ? .vertical : .horizontal, showsIndicators: false) {
                    HeftTrayOptions(tools: tools, vertical: vertical)
                }
            }
        }
        .padding(vertical ? .vertical : .horizontal, Space.s1)
        .frame(width: vertical ? across : nil, height: vertical ? nil : across)
        .impalaGlass(in: RoundedRectangle(cornerRadius: Self.thickness / 2), interactive: true)
        .onGeometryChange(for: CGRect.self) { $0.frame(in: .named(heftSpace)) } action: { placed.frame = $0 }
    }

    private var grip: some View {
        Text("⠿")
            .font(.system(size: TextSize.sm))
            .foregroundStyle(Impala.text2)
            .frame(width: vertical ? 40 : Self.gripAlong, height: vertical ? Self.gripAlong : 40)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 2, coordinateSpace: .named(heftSpace))
                    .onChanged(drag)
                    .onEnded { _ in
                        grab = nil
                        // Außerhalb losgelassen: die sichtbare, begrenzte Lage gilt.
                        tools.trayPos?.at = placed.frame.origin
                    }
            )
            .accessibilityLabel("Optionen verschieben")
    }

    private func drag(_ value: DragGesture.Value) {
        let p = value.location
        var hold = grab ?? CGSize(width: value.startLocation.x - placed.frame.minX, height: value.startLocation.y - placed.frame.minY)
        let side: HeftTrayPos.Side? = p.x < Self.dockZone ? .left : p.x > width - Self.dockZone ? .right : nil
        if (side != nil) != vertical {
            // Ausrichtung wechselt: Der Griff bleibt unter dem Finger.
            let along = Space.s1 + Self.gripAlong / 2, across = Self.thickness / 2
            hold = side != nil ? CGSize(width: across, height: along) : CGSize(width: along, height: across)
        }
        grab = hold
        tools.trayPos = HeftTrayPos(at: CGPoint(x: p.x - hold.width, y: p.y - hold.height), side: side)
    }
}

/// Legt die Leiste an ihre Stelle, immer ganz im Heft (8 pt Abstand zum Rand).
private struct HeftTrayPlace: SwiftUI.Layout {
    let pos: HeftTrayPos?
    let home: CGPoint

    private static let edge: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions()
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let edge = Self.edge
        for view in subviews {
            var room = CGSize(width: max(0, bounds.width - 2 * edge), height: max(0, bounds.height - 2 * edge))
            // Angedockt reicht sie höchstens bis zum unteren Rand, der Rest scrollt.
            if let pos, pos.side != nil { room.height = max(96, min(room.height, bounds.height - max(edge, pos.at.y) - edge)) }
            let size = view.sizeThatFits(ProposedViewSize(room))
            let right = max(edge, bounds.width - size.width - edge)
            let bottom = max(edge, bounds.height - size.height - edge)
            let x: CGFloat = switch pos?.side {
            case .left: edge
            case .right: right
            case nil: pos?.at.x ?? home.x - size.width / 2
            }
            let y = pos?.at.y ?? home.y
            view.place(
                at: CGPoint(x: bounds.minX + min(max(x, edge), right), y: bounds.minY + min(max(y, edge), bottom)),
                anchor: .topLeading, proposal: ProposedViewSize(room)
            )
        }
    }
}

/// Strichstärken, Farben und „Nur Stift zeichnet“; beim Radierer Größe und Art.
private struct HeftTrayOptions: View {
    let tools: HeftTools
    let vertical: Bool

    var body: some View {
        let line = vertical ? AnyLayout(VStackLayout(spacing: 2)) : AnyLayout(HStackLayout(spacing: 2))
        line {
            if tools.tool == .eraser {
                ForEach(HeftTools.eraserSizes, id: \.value) { z in
                    ToolButton(active: tools.eraserSize == z.value, label: "Radierer: \(z.label)",
                               action: { tools.setEraserSize(z.value) }) {
                        Capsule().fill(Impala.text).frame(width: 18, height: max(2, (z.value / 5).rounded()))
                    }
                }
                sep
                ForEach(HeftTools.eraserModes, id: \.mode) { m in
                    ToolButton(active: tools.eraserMode == m.mode, label: m.hint, action: { tools.setEraserMode(m.mode) }) {
                        Text(m.label).font(.caption.weight(.semibold)).lineLimit(1).padding(.horizontal, vertical ? 4 : 10)
                    }
                }
            } else {
                ForEach(HeftTools.sizes, id: \.value) { s in
                    ToolButton(active: tools.size == s.value, label: "Strich: \(s.label)", action: { tools.setSize(s.value) }) {
                        Circle().fill(Color(uiColor: UIColor(css: tools.color))).frame(width: dot(s.value), height: dot(s.value))
                    }
                }
                sep
                ForEach(HeftPalette.colors, id: \.css) { c in
                    let on = tools.color == c.css
                    Button { tools.setColor(c.css) } label: {
                        Circle()
                            .fill(Color(uiColor: UIColor(css: c.css)))
                            .frame(width: 24, height: 24)
                            .padding(3)
                            .overlay(Circle().stroke(on ? Impala.accent : .clear, lineWidth: 2))
                            .frame(width: vertical ? 40 : 36, height: vertical ? 36 : 40)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(c.name)
                    .accessibilityAddTraits(on ? .isSelected : [])
                }
                sep
                ToolButton(active: tools.onlyPen, label: tools.onlyPen ? "Nur Stift zeichnet" : "Finger dürfen zeichnen",
                           action: { tools.toggleOnlyPen() }) {
                    Icon(tools.onlyPen ? "pen-tool" : "hand", size: 17)
                }
            }
        }
    }

    private var sep: some View {
        Rectangle().fill(Impala.edgeSoft)
            .frame(width: vertical ? 22 : 1, height: vertical ? 1 : 22)
            .padding(vertical ? .vertical : .horizontal, 2)
    }

    /// Punktgröße für eine Strichbreite (wie `dotPx` der PWA, gut sichtbar).
    private func dot(_ size: CGFloat) -> CGFloat { min(18, 5 + size * 2) }
}
