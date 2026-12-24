import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Stift beim Zeichnen kurz stillgehalten (heft-input.js `armHoldSnap`): Der Strich wird zur erkannten Form,
/// und solange der Stift liegt, formt Weiterziehen sie um. Läuft nur beobachtend neben PencilKit her.
final class HoldWatcher: UIGestureRecognizer, UIGestureRecognizerDelegate {
    private static let holdTime: TimeInterval = 0.55
    /// So weit (Seiteneinheiten) darf die Hand beim Stillhalten wandern.
    private static let slop: CGFloat = 6

    /// Zeichnet diese Berührung?
    var accepts: (UITouch) -> Bool = { _ in false }
    /// Stillgehalten: bisherige Punkte der Fläche. `true`: Form erkannt, ab jetzt wird sie gezogen.
    var onHold: ([CGPoint]) -> Bool = { _ in false }
    var onPull: (CGPoint) -> Void = { _ in }
    /// Stift abgehoben; `false`: abgebrochen.
    var onRelease: (Bool) -> Void = { _ in }

    private var tracked: UITouch?
    private var points: [CGPoint] = []
    private var anchor = CGPoint.zero
    private var timer: DispatchWorkItem?
    private var snapped = false

    private func content(_ t: UITouch) -> CGPoint {
        let p = t.location(in: view)
        let z = max((view as? UIScrollView)?.zoomScale ?? 1, 0.01)
        return CGPoint(x: p.x / z, y: p.y / z)
    }

    private func arm(_ p: CGPoint) {
        timer?.cancel()
        anchor = p
        let work = DispatchWorkItem { [weak self] in
            guard let self, self.tracked != nil, !self.snapped else { return }
            self.snapped = self.onHold(self.points)
        }
        timer = work
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.holdTime, execute: work)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if let old = tracked, old.type != .pencil, let pen = touches.first(where: { $0.type == .pencil }) {
            // Der Stift löst den Finger oder Handballen ab.
            if snapped { onRelease(false) }
            snapped = false
            watch(pen)
            return
        }
        if let tracked {
            // Zweiter Finger beim Zeichnen mit dem Finger: Das ist ein Zoom. Der Handballen neben dem Stift zählt nicht.
            if tracked.type != .pencil {
                if snapped {
                    onRelease(false)
                    snapped = false
                }
                state = .failed
            }
            return
        }
        guard let t = touches.first(where: { $0.type == .pencil }) ?? touches.first(where: accepts) else {
            // Nicht aufgeben: Liegt der Handballen zuerst auf, soll der Stift danach trotzdem Formen erkennen.
            touches.forEach { ignore($0, for: event) }
            return
        }
        watch(t)
    }

    private func watch(_ t: UITouch) {
        tracked = t
        let p = content(t)
        points = [p]
        arm(p)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = tracked, touches.contains(t) else { return }
        let p = content(t)
        if snapped {
            onPull(p)
            return
        }
        points += (event.coalescedTouches(for: t) ?? [t]).map(content)
        if hypot(p.x - anchor.x, p.y - anchor.y) > Self.slop { arm(p) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) { finish(touches, done: true) }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) { finish(touches, done: false) }

    private func finish(_ touches: Set<UITouch>, done: Bool) {
        guard let t = tracked, touches.contains(t) else { return }
        if snapped {
            if done { onPull(content(t)) }
            onRelease(done)
            snapped = false
        }
        state = .failed
    }

    override func reset() {
        if snapped { onRelease(false) }
        timer?.cancel()
        timer = nil
        tracked = nil
        points = []
        snapped = false
        super.reset()
    }

    /// Beobachtet nur: Keine andere Geste beendet es, und es hält keine andere auf.
    override func canBePrevented(by other: UIGestureRecognizer) -> Bool { false }
    override func canPrevent(_ other: UIGestureRecognizer) -> Bool { false }
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
}
