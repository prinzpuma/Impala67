import PencilKit
import UIKit

/// Abgleich zwischen PencilKit-Delegates und Rust-Kern sowie gepuffertes Schreiben (`heftCommitStrokes`).
/// Änderungen werden direkt aus dem aktiven PencilKit-Werkzeug abgeleitet statt aus einem Vollvergleich
/// aller Striche der Zeichnung.
extension HeftCanvas.Coordinator {
    func canvasViewDidBeginUsingTool(_ canvas: PKCanvasView) {
        if !shapes.busy { clearSelection() }
        dropsStroke = false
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
        if dropsStroke {
            DispatchQueue.main.async { [weak self] in self?.dropHeldStroke() }
            return
        }
        flushErase()
        if syncFromDelegate(canvas) { updateInk() }
        if !lassoSeeds.isEmpty { refreshLasso() }
    }

    /// Leitet Strich-Änderungen aus dem aktiven PencilKit-Werkzeug ab:
    /// - Stift/Marker: O(1)-Übernahme der neu angehängten Striche am Ende von `canvas.drawing.strokes`.
    /// - Strich-Radierer: entfernt nur Striche, deren Seed nicht mehr in der Zeichnung steht.
    // funktion: heft.strich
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

    /// Wartende Stiftstriche schreiben. Gehaltene Striche werden schon vorher zur Form (`HeftCanvasShapes.swift`).
    // funktion: heft.speichern
    func commitPending() {
        let done = Profiler.shared.begin("heft.commit")
        defer { done() }
        let strokes = pending
        pending.removeAll()
        guard let canvas, !strokes.isEmpty else { return }
        let present = Set(canvas.drawing.strokes.map(\.randomSeed))
        for stroke in strokes where present.contains(stroke.randomSeed) {
            addStroke(stroke, original: nil)
        }
    }

    func pageOf(_ stroke: PKStroke) -> String? {
        guard let first = stroke.path.first else { return nil }
        return pageAt(first.location.applying(stroke.transform))
    }

    // MARK: Schreiben

    /// Strich in den Kern einreihen. Mit `original` bleiben Seite, Werkzeug, Farbe und Breite erhalten;
    /// `shape`: gezeichnete Form des Strichs in seiner neuen Lage (Koordinaten der Fläche).
    func addStroke(_ stroke: PKStroke, original: (page: String, data: HeftStroke)?, shape: HeftShape? = nil) {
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
        let o = origin(of: page)
        let own = shape.map { HeftInk.transformed($0, CGAffineTransform(translationX: -o.x, y: -o.y)) }
        let data = HeftStroke(id: id, tool: own == nil ? c.tool : "shape", color: c.color, size: c.size,
                              points: own == nil ? c.points : [], shape: own)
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

    /// Gesammelte Strich-Änderungen als ein Event je Seite schreiben (der Kern legt jeden
    /// hinzugefügten Strich als eigenen Undo-Schritt ab) und die Rückgängig-Anzeige aktualisieren.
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
        for (page, ids) in removes where !ids.isEmpty { flushingRemoved[page, default: []].formUnion(ids) }
        let writtenIds = adds.mapValues { Set($0.map(\.id)) }
        let (core, pageId) = (core, pageId)
        writer.async {
            var changed = false
            for page in pages {
                let add = adds[page] ?? [], remove = removes[page] ?? []
                guard !add.isEmpty || !remove.isEmpty else { continue }
                if attempt("heftCommitStrokes", { try core.heftCommitStrokes(pageId: pageId, heftPageId: page, add: add, remove: remove) }) != nil {
                    changed = true
                }
            }
            let undoState = changed ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    for (page, ids) in writtenIds {
                        self.flushingIds[page]?.subtract(ids)
                        if self.flushingIds[page]?.isEmpty == true { self.flushingIds[page] = nil }
                    }
                    for (page, ids) in removes {
                        self.flushingRemoved[page]?.subtract(ids)
                        if self.flushingRemoved[page]?.isEmpty == true { self.flushingRemoved[page] = nil }
                    }
                    if let undoState { self.applyUndoState(undoState) }
                }
            }
            HeftHistory.maybeSnapshot(core: core, pageId: pageId)
        }
        for page in pages { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
    }

    /// Vor einer Änderung, die direkt in den Kern geht (Bilder, Textfelder): offene Striche zuerst schreiben,
    /// damit Rückgängig die richtige Reihenfolge hat.
    func settleStrokes() {
        commitPending()
        guard !batchAdd.isEmpty || !batchRemove.isEmpty || !flushingIds.isEmpty || !flushingRemoved.isEmpty else { return }
        flush()
        writer.sync {}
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
