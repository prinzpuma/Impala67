import PencilKit
import UIKit

/// Abgleich zwischen PencilKit-Delegates und Rust-Kern sowie gepuffertes Schreiben (`heftCommitStrokes`).
/// Änderungen werden direkt aus dem aktiven PencilKit-Werkzeug abgeleitet statt aus einem Vollvergleich
/// aller Striche der Zeichnung.
extension HeftCanvas.Coordinator {
    func canvasViewDidBeginUsingTool(_ canvas: PKCanvasView) {
        clearSelection()
        LearningTracker.shared.poke()
        strokeCountBeforeTool = canvas.drawing.strokes.count
    }

    func canvasViewDidEndUsingTool(_ canvas: PKCanvasView) {
        strokeCountBeforeTool = nil
    }

    func canvasViewDrawingDidChange(_ canvas: PKCanvasView) {
        if applying {
            updateInk()
            return
        }
        flushErase()
        if syncFromDelegate(canvas) { updateInk() }
        if !lassoSeeds.isEmpty { refreshLasso() }
    }

    /// Leitet Strich-Änderungen aus dem aktiven PencilKit-Werkzeug ab:
    /// - Stift/Marker: O(1)-Übernahme der neu angehängten Striche am Ende von `canvas.drawing.strokes`.
    /// - Strich-Radierer: entfernt nur Striche, deren Seed nicht mehr in der Zeichnung steht.
    @discardableResult
    private func syncFromDelegate(_ canvas: PKCanvasView) -> Bool {
        let done = Profiler.shared.begin("heft.drawing-diff")
        defer { done() }
        let strokes = canvas.drawing.strokes
        var inkChanged = false

        if canvas.tool is PKInkingTool {
            let start = min(strokeCountBeforeTool ?? strokes.count, strokes.count)
            var handled = false
            for idx in start..<strokes.count {
                let stroke = strokes[idx]
                let seed = stroke.randomSeed
                if known[seed] != nil || pending.contains(where: { $0.randomSeed == seed }) { continue }
                handled = true
                if stroke.ink.inkType == .pen {
                    pending.append(stroke)
                } else {
                    if HeftInk.isHidden(stroke) { inkChanged = true }
                    addStroke(stroke, original: nil)
                }
            }
            strokeCountBeforeTool = strokes.count
            if !pending.isEmpty {
                DispatchQueue.main.async { [weak self] in self?.commitPending() }
            }
            if handled { return inkChanged }
        }

        // Strich-Radierer (PKEraserTool) oder Fallback: nur fehlende / unbekannte Seeds abgleichen.
        var seen = Set<UInt32>()
        seen.reserveCapacity(strokes.count)
        for stroke in strokes {
            let seed = stroke.randomSeed
            seen.insert(seed)
            if known[seed] != nil || pending.contains(where: { $0.randomSeed == seed }) { continue }
            if stroke.ink.inkType == .pen {
                pending.append(stroke)
            } else {
                if HeftInk.isHidden(stroke) { inkChanged = true }
                addStroke(stroke, original: nil)
            }
        }
        var toRemove: [(page: String, id: String)] = []
        for (seed, k) in known where !seen.contains(seed) {
            toRemove.append((page: k.page, id: k.id))
            known[seed] = nil
        }
        if !toRemove.isEmpty { removeStrokes(toRemove) }
        if !pending.isEmpty {
            DispatchQueue.main.async { [weak self] in self?.commitPending() }
        }
        return inkChanged || !toRemove.isEmpty
    }

    /// Wartende Stiftstriche schreiben; wurde ein einzelner Strich am Ende gehalten und erkennt der Kern
    /// darin eine Form (`heftFitShape`), wird er durch die Form ersetzt (`heftAddShape`).
    func commitPending() {
        let done = Profiler.shared.begin("heft.commit")
        defer { done() }
        let strokes = pending
        pending.removeAll()
        guard let canvas, !strokes.isEmpty else { return }
        let held = hold.takeHold()
        let present = Set(canvas.drawing.strokes.map(\.randomSeed))
        for stroke in strokes where present.contains(stroke.randomSeed) {
            if held, strokes.count == 1, replaceWithShape(stroke, in: canvas) { continue }
            addStroke(stroke, original: nil)
        }
    }

    func pageOf(_ stroke: PKStroke) -> String? {
        guard let first = stroke.path.first else { return nil }
        return pageAt(first.location.applying(stroke.transform))
    }

    func replaceWithShape(_ stroke: PKStroke, in canvas: PKCanvasView) -> Bool {
        guard let page = pageOf(stroke) else { return false }
        let o = origin(of: page)
        let c = HeftInk.coreStroke(stroke, toolWidth: (canvas.tool as? PKInkingTool)?.width ?? HeftPalette.size, offset: o)
        guard let shape = heftFitShape(points: c.points),
              let edit = attempt("heftAddShape", { try core.heftAddShape(pageId: pageId, heftPageId: page, color: c.color, size: c.size, shape: shape) }),
              let id = edit.ids.first
        else { return false }
        recordUndo(edit.undo)
        let data = HeftStroke(id: id, tool: "shape", color: c.color, size: c.size, points: [], shape: shape)
        let seed = HeftInk.seed(id)
        guard let pk = HeftInk.pkStroke(data, seed: seed, hidden: true, offset: o) else { return false }
        known[seed] = Known(id: id, page: page, data: data, drawn: .identity)
        var all = canvas.drawing.strokes
        if let i = all.firstIndex(where: { $0.randomSeed == stroke.randomSeed }) { all[i] = pk } else { all.append(pk) }
        applying = true
        canvas.drawing = PKDrawing(strokes: all)
        applying = false
        updateInk()
        HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page)
        if AppHaptics.isEnabled { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
        return true
    }

    // MARK: Schreiben

    /// Strich in den Kern einreihen. Mit `original` bleiben Seite, Werkzeug, Farbe und Breite erhalten.
    func addStroke(_ stroke: PKStroke, original: (page: String, data: HeftStroke)?) {
        guard let page = original?.page ?? pageOf(stroke), slot[page] != nil else { return }
        let toolWidth = original.map { CGFloat($0.data.tool == "marker" ? $0.data.size * 3 : $0.data.size) }
            ?? (canvas?.tool as? PKInkingTool)?.width ?? 2.5
        var c = HeftInk.coreStroke(stroke, toolWidth: toolWidth, keepSize: original != nil, offset: origin(of: page))
        if let o = original?.data {
            c.tool = o.tool == "shape" ? "pen" : o.tool
            c.color = o.color
            c.size = o.size
        }
        guard !c.points.isEmpty else { return }
        let id = UUID().uuidString.lowercased()
        let data = HeftStroke(id: id, tool: c.tool, color: c.color, size: c.size, points: c.points, shape: nil)
        known[stroke.randomSeed] = Known(id: id, page: page, data: data, drawn: stroke.transform)
        batchAdd[page, default: []].append(data)
        scheduleFlush()
    }

    /// Striche entfernen; noch nicht geschriebene fallen einfach aus der Sammlung.
    func removeStrokes(_ items: [(page: String, id: String)]) {
        for (page, list) in Dictionary(grouping: items, by: { $0.page }) {
            let ids = Set(list.map { $0.id })
            let unwritten = Set((batchAdd[page] ?? []).map(\.id))
            batchAdd[page]?.removeAll { ids.contains($0.id) }
            batchRemove[page, default: []] += ids.filter { !unwritten.contains($0) }
        }
        scheduleFlush()
    }

    func scheduleFlush() {
        HeftActivity.noteWrite()
        flushTask?.cancel()
        flushTask = Task { [weak self] in
            try? await Task.sleep(for: Self.flushDelay)
            guard !Task.isCancelled else { return }
            self?.flush()
        }
    }

    /// Gesammelte Strich-Änderungen als ein Event je Seite schreiben und als einen Undo-Schritt merken.
    func flush() {
        flushTask?.cancel()
        flushTask = nil
        let pages = Set(batchAdd.keys).union(batchRemove.keys)
        guard !pages.isEmpty else { return }
        let (adds, removes) = (batchAdd, batchRemove)
        batchAdd.removeAll()
        batchRemove.removeAll()
        for (page, list) in adds where !list.isEmpty {
            flushingIds[page, default: []].formUnion(list.map(\.id))
        }
        let writtenIds = adds.mapValues { Set($0.map(\.id)) }
        let (core, pageId, undoLog) = (core, pageId, undoLog)
        writer.async {
            var undoOps: [String] = []
            for page in pages {
                let add = adds[page] ?? [], remove = removes[page] ?? []
                guard !add.isEmpty || !remove.isEmpty else { continue }
                if let edit = attempt("heftCommitStrokes", { try core.heftCommitStrokes(pageId: pageId, heftPageId: page, add: add, remove: remove) }) {
                    undoOps.append(edit.undo)
                }
            }
            let flags: (canUndo: Bool, canRedo: Bool)? = undoOps.isEmpty ? nil : undoLog.push(undoOps)
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    for (page, ids) in writtenIds {
                        self.flushingIds[page]?.subtract(ids)
                        if self.flushingIds[page]?.isEmpty == true { self.flushingIds[page] = nil }
                    }
                    if let flags { self.applyUndoFlags(flags) }
                }
            }
            HeftHistory.maybeSnapshot(core: core, pageId: pageId)
        }
        for page in pages { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
    }

    func afterWrites<T>(_ op: @escaping @Sendable (ImpalaCore, String) -> T) async -> T {
        flush()
        let (core, pageId) = (core, pageId)
        return await withCheckedContinuation { cont in
            writer.async { cont.resume(returning: op(core, pageId)) }
        }
    }

    func write(_ op: @escaping @Sendable (ImpalaCore, String) -> Void) {
        let (core, pageId) = (core, pageId)
        writer.async { op(core, pageId) }
    }
}
