import SwiftUI

/// Die Karte mit ihren Gesten: Ziehen verschiebt, zwei Finger zoomen, Antippen wählt (sofort),
/// Doppeltippen auf freie Fläche vergrößert. Mit Trackpad hebt das Zeigen einen Ort hervor.
// funktion: shell.wissensgraph
struct GraphCanvas: View {
    let camera: GraphCamera
    var focus: GraphFocus
    let onTap: (GraphCamera.Hit) -> Void
    @State private var hover: Int? = nil
    @State private var dragged = CGSize.zero
    @State private var pinched: CGFloat = 1
    @State private var pinching = false
    @State private var lastTap: (at: CGPoint, time: Date)? = nil

    var body: some View {
        // Ausschnitt hier lesen, damit jede Bewegung neu zeichnet
        let _ = (camera.center, camera.zoom)
        Canvas { ctx, size in
            guard let map = camera.map else { return }
            GraphPainter(map: map, camera: camera, focus: highlighted, size: size).paint(ctx)
        }
            .background(Impala.bg0)
            .onGeometryChange(for: CGSize.self) { $0.size } action: { camera.resize($0) }
            .contentShape(Rectangle())
            .gesture(pan.simultaneously(with: zoom))
            .onTapGesture(coordinateSpace: .local) { tap($0) }
            .onContinuousHover(coordinateSpace: .local) { phase in
                switch phase {
                case .active(let p): hover = camera.node(at: p)
                case .ended: hover = nil
                }
            }
            .sensoryFeedback(.selection, trigger: focus.node)
            .accessibilityElement()
            .accessibilityLabel("Landkarte; einzelne Orte erreichst du über die Suche")
    }

    private var highlighted: GraphFocus {
        var f = focus
        f.hover = hover
        return f
    }

    /// Schrittweise statt vom Anfang der Geste: So springt nichts, wenn beim Zoomen ein Finger zuerst abhebt.
    private var pan: some Gesture {
        DragGesture(minimumDistance: 4)
            .onChanged { v in
                let step = CGSize(width: v.translation.width - dragged.width, height: v.translation.height - dragged.height)
                dragged = v.translation
                if !pinching { camera.pan(step) }
            }
            .onEnded { _ in dragged = .zero }
    }

    private var zoom: some Gesture {
        MagnifyGesture()
            .onChanged { v in
                pinching = true
                camera.zoom(at: v.startLocation, by: v.magnification / pinched)
                pinched = v.magnification
            }
            .onEnded { _ in
                pinching = false
                pinched = 1
            }
    }

    private func tap(_ p: CGPoint) {
        let hit = camera.hit(p)
        let twice = lastTap.map { Date.now.timeIntervalSince($0.time) < 0.3 && hypot($0.at.x - p.x, $0.at.y - p.y) < 40 } ?? false
        lastTap = twice ? nil : (p, .now)
        if twice, camera.node(at: p) == nil { camera.zoom(at: p, by: 1.8, animated: true) } else { onTap(hit) }
    }
}
