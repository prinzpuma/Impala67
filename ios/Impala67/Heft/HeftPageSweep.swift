import SwiftUI
import UIKit

/// Lage der sichtbaren Kacheln der Seitenübersicht im Rollbereich; ohne Neuzeichnen gemerkt.
@MainActor
final class HeftTileFrames {
    var rects: [String: CGRect] = [:]
    func page(at p: CGPoint) -> String? { rects.first { $0.value.contains(p) }?.key }
}

// funktion: heft.seitenuebersicht-auswahl
/// Seitlich begonnenes Wischen im Auswahlmodus (heft-chrome.js `pageSelectGesture`, Android `pageSweep`):
/// folgt danach dem Finger in jede Richtung und rollt am oberen und unteren Rand mit. Senkrecht begonnen
/// bleibt es beim Rollen. Punkte gelten im Rollbereich, an dem die Geste hängt.
struct HeftPageSweep: UIGestureRecognizerRepresentable {
    let enabled: Bool
    let onStart: (CGPoint) -> Void
    let onMove: (CGPoint) -> Void

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.maximumNumberOfTouches = 1
        pan.delegate = context.coordinator
        pan.isEnabled = enabled
        return pan
    }

    func updateUIGestureRecognizer(_ pan: UIPanGestureRecognizer, context: Context) {
        if pan.isEnabled != enabled { pan.isEnabled = enabled }
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let p = context.converter.localLocation
        switch pan.state {
        case .began:
            let moved = pan.translation(in: pan.view)
            onStart(CGPoint(x: p.x - moved.x, y: p.y - moved.y))
            onMove(p)
            context.coordinator.follow(pan, at: p, onMove)
        case .changed:
            onMove(p)
            context.coordinator.follow(pan, at: p, onMove)
        default:
            context.coordinator.stop()
        }
    }

    @MainActor
    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        private weak var scroll: UIScrollView?
        private var point = CGPoint.zero
        private var move: ((CGPoint) -> Void)?
        private var timer: Task<Void, Never>?

        /// Randzone und Schritt wie in der PWA (28 px, 18 px je Bild).
        private static let edge: CGFloat = 28
        private static let step: CGFloat = 18

        func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
            guard let pan = g as? UIPanGestureRecognizer else { return true }
            let v = pan.velocity(in: pan.view)
            return abs(v.x) > abs(v.y)
        }

        /// Das Rollen wartet, bis feststeht, ob seitlich gewischt wird.
        func gestureRecognizer(_ g: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
            guard let view = other.view as? UIScrollView, other === view.panGestureRecognizer else { return false }
            scroll = view
            return true
        }

        func follow(_ pan: UIPanGestureRecognizer, at p: CGPoint, _ onMove: @escaping (CGPoint) -> Void) {
            point = p
            move = onMove
            guard let scroll else { return }
            let inset = scroll.adjustedContentInset
            let y = pan.location(in: scroll).y - scroll.contentOffset.y
            let dir: CGFloat = y < inset.top + Self.edge ? -1 : y > scroll.bounds.height - inset.bottom - Self.edge ? 1 : 0
            if dir == 0 { stop() } else if timer == nil { start(dir) }
        }

        func stop() {
            timer?.cancel()
            timer = nil
        }

        private func start(_ dir: CGFloat) {
            timer = Task { [weak self] in
                while !Task.isCancelled {
                    guard let self, let scroll = self.scroll else { return }
                    let inset = scroll.adjustedContentInset
                    let top = -inset.top
                    let bottom = max(top, scroll.contentSize.height + inset.bottom - scroll.bounds.height)
                    let y = min(max(scroll.contentOffset.y + dir * Self.step, top), bottom)
                    if y != scroll.contentOffset.y {
                        scroll.contentOffset.y = y
                        self.move?(self.point)
                    }
                    try? await Task.sleep(for: .milliseconds(16))
                }
            }
        }
    }
}
