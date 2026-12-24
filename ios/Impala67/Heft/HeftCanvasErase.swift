import PencilKit
import UIKit

/// Laufende präzise Radier-Geste (`HeftErase.swift`): hält die Zeichenliste der betroffenen Seite,
/// damit `HeftInkView` pro Bewegung ausschnittsweise zeichnet und die PencilKit-Zeichnung erst am Ende
/// einmal nachzieht.
struct EraseRun {
    let page: String
    let origin: CGPoint
    let gesture: HeftEraseGesture
    var seeds: [String: UInt32]
    var changed = false
    var order: [UInt32] = []
    var ink: [UInt32: (data: HeftStroke, transform: CGAffineTransform)] = [:]
    var visible: Set<UInt32> = []
    var gone: Set<UInt32> = []
    var added: [PKStroke] = []

    func inkList() -> [(data: HeftStroke, transform: CGAffineTransform)] { order.compactMap { ink[$0] } }
}

/// Präziser Radierer (Stück- und Strich-Modus über den Rust-Kern).
extension HeftCanvas.Coordinator {
    func eraseBegan(_ p: CGPoint) {
        commitPending()
        guard let canvas, let page = pageAt(p) else { return }
        clearSelection()
        LearningTracker.shared.poke()
        var seeds: [String: UInt32] = [:]
        var data: [HeftStroke] = []
        var order: [UInt32] = []
        var ink: [UInt32: (data: HeftStroke, transform: CGAffineTransform)] = [:]
        var visible = Set<UInt32>()
        for s in canvas.drawing.strokes {
            guard let k = known[s.randomSeed], k.page == page else { continue }
            if HeftInk.isHidden(s) {
                order.append(s.randomSeed)
                ink[s.randomSeed] = (data: k.data, transform: k.drawn == s.transform ? .identity : k.drawn.inverted().concatenating(s.transform))
            } else { visible.insert(s.randomSeed) }
            let rel = k.drawn.inverted().concatenating(s.transform)
            if rel.isIdentity {
                data.append(k.data)
            } else if rel.a == 1, rel.b == 0, rel.c == 0, rel.d == 1 {
                data.append(HeftInk.translated(k.data, dx: Double(rel.tx), dy: Double(rel.ty)))
            } else { continue }
            seeds[k.id] = s.randomSeed
        }
        guard let gesture = attempt("heftEraseGesture", { try HeftEraseGesture(strokes: data, radius: Double(eraser.radius), mode: eraser.mode) })
        else { return }
        eraseRun = EraseRun(page: page, origin: origin(of: page), gesture: gesture,
                            seeds: seeds, order: order, ink: ink, visible: visible)
        eraseMoved(p)
    }

    func eraseMoved(_ p: CGPoint) {
        guard let run = eraseRun else { return }
        let changes = run.gesture.eraseAt(x: Double(p.x - run.origin.x), y: Double(p.y - run.origin.y))
        guard !changes.isEmpty else { return }
        applyEraseChanges(changes)
    }

    private func applyEraseChanges(_ changes: [HeftEraseChange]) {
        guard var run = eraseRun, !changes.isEmpty else { return }
        var gone = Set<UInt32>()
        var added: [PKStroke] = []
        var now = false
        for c in changes {
            guard let seed = run.seeds.removeValue(forKey: c.id) else { continue }
            gone.insert(seed)
            if run.visible.contains(seed) { now = true }
            known[seed] = nil
            for piece in c.pieces {
                let s = HeftInk.seed(piece.id)
                guard let pk = HeftInk.pkStroke(piece, seed: s, hidden: true, offset: run.origin) else { continue }
                known[s] = Known(id: piece.id, page: run.page, data: piece, drawn: .identity)
                run.seeds[piece.id] = s
                run.ink[s] = (data: piece, transform: .identity)
                run.order.append(s)
                added.append(pk)
            }
        }
        run.changed = true
        run.order.removeAll { gone.contains($0) }
        for seed in gone { run.ink[seed] = nil }
        let unwritten = Set(run.added.map(\.randomSeed))
        run.added.removeAll { gone.contains($0.randomSeed) }
        run.gone.formUnion(gone.subtracting(unwritten))
        run.added += added
        eraseRun = run
        if now { flushErase() }
        updateInk(only: [run.page])
    }

    func flushErase() {
        guard let canvas, var run = eraseRun, !run.gone.isEmpty || !run.added.isEmpty else { return }
        let (gone, added) = (run.gone, run.added)
        run.gone = []
        run.added = []
        eraseRun = run
        applying = true
        canvas.drawing = PKDrawing(strokes: canvas.drawing.strokes.filter { !gone.contains($0.randomSeed) } + added)
        applying = false
    }

    /// Zoom statt Radieren: nichts speichern, die Seite zeigt wieder den gespeicherten Stand.
    func eraseCancelled() {
        flushErase()
        guard let run = eraseRun else { return }
        eraseRun = nil
        let reload = run.changed || reloadAfterErase
        reloadAfterErase = false
        if reload { load([run.page], force: true) }
    }

    /// Ende der Geste: letzte Restbewegung (< 35 % Radius) nachradieren, dann Netto-Änderung als ein
    /// Kern-Commit und ein Rückgängig-Schritt.
    func eraseEnded() {
        if let tail = eraseRun?.gesture.finish(), !tail.isEmpty {
            applyEraseChanges(tail)
        }
        flushErase()
        guard let run = eraseRun else { return }
        eraseRun = nil
        defer {
            if reloadAfterErase {
                reloadAfterErase = false
                load([run.page], force: true)
            }
        }
        guard run.changed else { return }
        updateInk(only: [run.page])
        let net = run.gesture.net()
        if !net.removed.isEmpty { removeStrokes(net.removed.map { (page: run.page, id: $0) }) }
        if !net.added.isEmpty { batchAdd[run.page, default: []] += net.added }
        flush()
        HeftOcr.schedule(core: core, pageId: pageId, heftPageId: run.page)
    }
}
