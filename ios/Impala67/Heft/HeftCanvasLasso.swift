import PencilKit
import UIKit

/// Lasso-Auswahl für Striche, Bilder und Textfelder: Auswählen, Verschieben, Skalieren, Drehen,
/// Löschen, Kopieren, Ausschneiden, Einfügen, Duplizieren und Umfärben über den Rust-Kern.
/// Alle Kern-Schreibvorgänge laufen streng seriell über `writer` und laden betroffene Seiten atomar nach.
extension HeftCanvas.Coordinator {
    func lassoSelect(_ polygon: [CGPoint]) {
        guard polygon.count >= 3 else { return }
        var minY = CGFloat.infinity, maxY = -CGFloat.infinity
        for p in polygon {
            minY = min(minY, p.y)
            maxY = max(maxY, p.y)
        }
        // Kandidatenseiten im vertikalen Bereich des Lassos (Koordinaten relativ zum Seitenursprung).
        var queries: [(page: String, poly: [Float], bgImageIds: Set<String>)] = []
        for (page, data) in loaded {
            let o = origin(of: page)
            let h = pageHeight(page)
            if o.y + h < minY || o.y > maxY { continue }
            var flat: [Float] = []
            flat.reserveCapacity(polygon.count * 2)
            for p in polygon {
                flat.append(Float(p.x - o.x))
                flat.append(Float(p.y - o.y))
            }
            let bgIds = Set(data.images.filter(\.background).map(\.id))
            queries.append((page: page, poly: flat, bgImageIds: bgIds))
        }
        guard !queries.isEmpty else {
            clearLasso()
            return
        }
        commitPending()
        flush()
        lassoToken &+= 1
        let token = lassoToken
        let (core, pageId) = (core, pageId)
        writer.async {
            var selectedByPage: [String: HeftSelection] = [:]
            for q in queries {
                guard let res = attempt("heftSelectLasso", {
                    try core.heftSelectLasso(pageId: pageId, heftPageId: q.page, polygon: q.poly)
                }) else { continue }
                let images = res.selection.images.filter { !q.bgImageIds.contains($0) }
                let sel = HeftSelection(strokes: res.selection.strokes, images: images, texts: res.selection.texts)
                if !sel.strokes.isEmpty || !sel.images.isEmpty || !sel.texts.isEmpty {
                    selectedByPage[q.page] = sel
                }
            }
            let finalSelection = selectedByPage
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self, self.lasso.active, self.lassoToken == token else { return }
                    self.applyLassoSelection(finalSelection)
                }
            }
        }
    }

    func lassoPages() -> Set<String> { Set(lassoSeeds.compactMap { known[$0]?.page }) }

    func lassoStrokes() -> [PKStroke] {
        guard let canvas, !lassoSeeds.isEmpty else { return [] }
        return canvas.drawing.strokes.filter { lassoSeeds.contains($0.randomSeed) }
    }

    /// Aktuelle Lasso-Auswahl je Heftseite (`HeftSelection`).
    private func lassoSelectionByPage() -> [String: HeftSelection] {
        var strokesByPage: [String: [String]] = [:]
        for seed in lassoSeeds {
            if let k = known[seed] { strokesByPage[k.page, default: []].append(k.id) }
        }
        var imgsByPage: [String: [String]] = [:]
        for item in lassoImageIds { imgsByPage[item.page, default: []].append(item.id) }
        var txtsByPage: [String: [String]] = [:]
        for item in lassoTextIds { txtsByPage[item.page, default: []].append(item.id) }
        let pages = Set(strokesByPage.keys).union(imgsByPage.keys).union(txtsByPage.keys)
        var out: [String: HeftSelection] = [:]
        for p in pages {
            out[p] = HeftSelection(strokes: strokesByPage[p] ?? [],
                                   images: imgsByPage[p] ?? [],
                                   texts: txtsByPage[p] ?? [])
        }
        return out
    }

    /// Löst Kern-Strich-IDs gegen `known` auf (berücksichtigt sowohl geladene als auch frisch gezeichnete Striche).
    private func seeds(for strokeIds: [String], on page: String) -> Set<UInt32> {
        guard !strokeIds.isEmpty else { return [] }
        let wanted = Set(strokeIds)
        var out: Set<UInt32> = []
        for (seed, k) in known where k.page == page && wanted.contains(k.id) {
            out.insert(seed)
        }
        return out
    }

    /// Übernimmt eine seitenweise `HeftSelection` in den lokalen Auswahlzustand.
    private func applyLassoSelection(_ selectionByPage: [String: HeftSelection]) {
        var newSeeds: Set<UInt32> = []
        var newImgs: [(page: String, id: String)] = []
        var newTxts: [(page: String, id: String)] = []
        for (page, sel) in selectionByPage {
            newSeeds.formUnion(seeds(for: sel.strokes, on: page))
            newImgs.append(contentsOf: sel.images.map { (page, $0) })
            newTxts.append(contentsOf: sel.texts.map { (page, $0) })
        }
        lassoSeeds = newSeeds
        lassoImageIds = newImgs
        lassoTextIds = newTxts
        refreshLasso()
    }

    func refreshLasso() {
        let list = lassoStrokes()
        lassoSeeds = Set(list.map(\.randomSeed))
        var rect = list.reduce(CGRect.null) { $0.union($1.renderBounds) }
        lassoImageIds = lassoImageIds.filter { item in
            guard let im = loaded[item.page]?.images.first(where: { $0.id == item.id && !$0.background }) else { return false }
            let o = origin(of: item.page)
            rect = rect.union(CGRect(x: o.x + im.x, y: o.y + im.y, width: max(1, im.w), height: max(1, im.h)))
            return true
        }
        lassoTextIds = lassoTextIds.filter { item in
            guard let tb = loaded[item.page]?.texts.first(where: { $0.id == item.id }) else { return false }
            let o = origin(of: item.page)
            rect = rect.union(CGRect(x: o.x + tb.x, y: o.y + tb.y, width: max(1, tb.w ?? 200), height: max(1, tb.h ?? 36)))
            return true
        }
        let total = list.count + lassoImageIds.count + lassoTextIds.count
        let hasObjects = !lassoImageIds.isEmpty || !lassoTextIds.isEmpty
        lasso.show(total == 0 || rect.isNull ? nil : rect)
        if link?.lassoCount != total { link?.lassoCount = total }
        if link?.lassoHasObjects != hasObjects { link?.lassoHasObjects = hasObjects }
    }

    func clearLasso() {
        lassoToken &+= 1
        let hadStrokes = !lassoSeeds.isEmpty
        let pages = lassoPages()
        guard hadStrokes || !lassoImageIds.isEmpty || !lassoTextIds.isEmpty || lasso.rawBounds != nil else { return }
        lassoSeeds = []
        lassoImageIds = []
        lassoTextIds = []
        lasso.show(nil)
        if hadStrokes { updateInk(hiding: [], only: pages) }
        if link?.lassoCount != 0 { link?.lassoCount = 0 }
        if link?.lassoHasObjects != false { link?.lassoHasObjects = false }
    }

    func refreshClipboardState() {
        let core = core
        writer.async {
            let has = core.heftHasClipboard()
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self, let link = self.link else { return }
                    if link.canPaste != has { link.canPaste = has }
                }
            }
        }
    }

    func lassoSnapshot() -> UIImage? {
        guard let canvas, let box = lasso.box else { return nil }
        var visible: [PKStroke] = []
        for s in lassoStrokes() {
            guard let k = known[s.randomSeed],
                  var v = HeftInk.pkStroke(k.data, seed: s.randomSeed, offset: origin(of: k.page)) else { continue }
            let t: CGAffineTransform = k.drawn == s.transform ? .identity : k.drawn.inverted().concatenating(s.transform)
            v.transform = v.transform.concatenating(t)
            visible.append(v)
        }
        let scale = min(canvas.traitCollection.displayScale * canvas.zoomScale, 4)
        let image = PKDrawing(strokes: visible).image(from: box, scale: scale)
        updateInk(hiding: lassoSeeds, only: lassoPages())
        return image
    }

    /// Verschieben/Skalieren/Drehen seriell auf `writer` in den Kern schreiben (IDs bleiben erhalten).
    func lassoCommit(_ op: HeftLassoOp) {
        let selByPage = lassoSelectionByPage()
        guard !selByPage.isEmpty else {
            updateInk(hiding: [], only: lassoPages())
            refreshLasso()
            return
        }
        let isNoOp: Bool
        switch op {
        case .move(let dx, let dy): isNoOp = abs(dx) < 1e-4 && abs(dy) < 1e-4
        case .scale(_, _, let factor): isNoOp = abs(factor - 1) < 1e-4
        case .rotate(_, _, let angle): isNoOp = abs(angle) < 1e-4
        }
        if isNoOp {
            updateInk(hiding: [], only: lassoPages())
            refreshLasso()
            return
        }
        commitPending()
        flush()
        lassoToken &+= 1
        let token = lassoToken
        let origins = Dictionary(uniqueKeysWithValues: selByPage.keys.map { ($0, origin(of: $0)) })
        let (core, pageId) = (core, pageId)
        writer.async {
            var changed = false
            var touched: Set<String> = []
            for (page, sel) in selByPage {
                let o = origins[page] ?? .zero
                let ok: Bool
                switch op {
                case .move(let dx, let dy):
                    ok = attempt("heftMoveLasso", {
                        try core.heftMoveLasso(pageId: pageId, heftPageId: page, selection: sel, dx: dx, dy: dy)
                    }) != nil
                case .scale(let ax, let ay, let factor):
                    ok = attempt("heftScaleLasso", {
                        try core.heftScaleLasso(pageId: pageId, heftPageId: page, selection: sel,
                                                ax: ax - Double(o.x), ay: ay - Double(o.y), factor: factor)
                    }) != nil
                case .rotate(let cx, let cy, let angle):
                    ok = attempt("heftRotateLasso", {
                        try core.heftRotateLasso(pageId: pageId, heftPageId: page, selection: sel,
                                                 cx: cx - Double(o.x), cy: cy - Double(o.y), angle: angle)
                    }) != nil
                }
                if ok {
                    changed = true
                    touched.insert(page)
                }
            }
            let datas = touched.compactMap { hid in attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: hid) }) }
            let built = Dictionary(uniqueKeysWithValues: datas.map { d in
                let o = origins[d.id] ?? .zero
                return (d.id, Built(origin: o, strokes: Self.build(d, at: o)))
            })
            let undoState = changed ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let undoState {
                        self.applyUndoState(undoState)
                    } else {
                        self.refreshUndoState()
                    }
                    if !datas.isEmpty {
                        self.apply(datas, built: built)
                        if self.lassoToken == token { self.applyLassoSelection(selByPage) }
                    } else {
                        self.updateInk(hiding: [], only: Set(selByPage.keys))
                        if self.lassoToken == token { self.refreshLasso() }
                    }
                }
            }
            for page in touched { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
        }
    }

    /// Gemischte Lasso-Auswahl (Striche, Bilder, Textfelder) in einem Undo-Schritt je Seite löschen.
    func lassoDelete() {
        let selByPage = lassoSelectionByPage()
        guard !selByPage.isEmpty else { return }
        commitPending()
        flush()
        let origins = Dictionary(uniqueKeysWithValues: selByPage.keys.map { ($0, origin(of: $0)) })
        clearLasso()
        let (core, pageId) = (core, pageId)
        writer.async {
            var changed = false
            var touched: Set<String> = []
            for (page, sel) in selByPage {
                if attempt("heftDeleteLasso", {
                    try core.heftDeleteLasso(pageId: pageId, heftPageId: page, selection: sel)
                }) != nil {
                    changed = true
                    touched.insert(page)
                }
            }
            let datas = touched.compactMap { hid in attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: hid) }) }
            let built = Dictionary(uniqueKeysWithValues: datas.map { d in
                let o = origins[d.id] ?? .zero
                return (d.id, Built(origin: o, strokes: Self.build(d, at: o)))
            })
            let undoState = changed ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let undoState {
                        self.applyUndoState(undoState)
                    } else {
                        self.refreshUndoState()
                    }
                    if !datas.isEmpty { self.apply(datas, built: built) }
                }
            }
            for page in touched { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
        }
    }

    /// Auswahl in die Kern-Zwischenablage kopieren (enthält Striche, Bilder und Textfelder).
    /// Hinweis: Die Kern-Zwischenablage fasst eine Seite; bei seitenübergreifender Auswahl wird die erste Seite kopiert.
    func lassoCopy() {
        let selByPage = lassoSelectionByPage()
        guard let primaryPage = order.first(where: { selByPage[$0] != nil }) ?? selByPage.keys.first,
              let sel = selByPage[primaryPage] else { return }
        commitPending()
        flush()
        let (core, pageId) = (core, pageId)
        writer.async {
            _ = attempt("heftCopyLasso", {
                try core.heftCopyLasso(pageId: pageId, heftPageId: primaryPage, selection: sel)
            })
            let hasClip = core.heftHasClipboard()
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self, let link = self.link else { return }
                    if link.canPaste != hasClip { link.canPaste = hasClip }
                }
            }
        }
    }

    /// Auswahl zuerst vollständig in die Kern-Zwischenablage kopieren und dann atomar löschen.
    /// Bei seitenübergreifender Auswahl wird nur die tatsächlich kopierte erste Seite ausgeschnitten (kein Datenverlust).
    func lassoCut() {
        let selByPage = lassoSelectionByPage()
        guard let primaryPage = order.first(where: { selByPage[$0] != nil }) ?? selByPage.keys.first,
              let sel = selByPage[primaryPage] else { return }
        commitPending()
        flush()
        lassoToken &+= 1
        let token = lassoToken
        let remaining = selByPage.filter { $0.key != primaryPage }
        let o = origin(of: primaryPage)
        let (core, pageId) = (core, pageId)
        writer.async {
            let cut = attempt("heftCutLasso", {
                try core.heftCutLasso(pageId: pageId, heftPageId: primaryPage, selection: sel)
            }) ?? false
            let hasClip = core.heftHasClipboard()
            let datas: [HeftPageData] = cut
                ? [attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: primaryPage) })].compactMap { $0 }
                : []
            let built = Dictionary(uniqueKeysWithValues: datas.map { d in
                (d.id, Built(origin: o, strokes: Self.build(d, at: o)))
            })
            let undoState = cut ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let link = self.link, link.canPaste != hasClip { link.canPaste = hasClip }
                    if let undoState {
                        self.applyUndoState(undoState)
                    } else {
                        self.refreshUndoState()
                    }
                    if !datas.isEmpty { self.apply(datas, built: built) }
                    if cut, self.lassoToken == token {
                        if remaining.isEmpty {
                            self.clearLasso()
                        } else {
                            self.applyLassoSelection(remaining)
                        }
                    }
                }
            }
            if cut { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: primaryPage) }
        }
    }

    /// Gemischte Lasso-Auswahl 28 Einheiten versetzt im Kern duplizieren; Auswahl wandert auf die Kopien.
    func lassoDuplicate() {
        let selByPage = lassoSelectionByPage()
        guard !selByPage.isEmpty else { return }
        commitPending()
        flush()
        lassoToken &+= 1
        let token = lassoToken
        let origins = Dictionary(uniqueKeysWithValues: selByPage.keys.map { ($0, origin(of: $0)) })
        let (core, pageId) = (core, pageId)
        writer.async {
            var changed = false
            var newSelectionByPage: [String: HeftSelection] = [:]
            for (page, sel) in selByPage {
                guard let dup = attempt("heftDuplicateLasso", {
                    try core.heftDuplicateLasso(pageId: pageId, heftPageId: page, selection: sel)
                }) else { continue }
                changed = true
                newSelectionByPage[page] = dup.selection
            }
            let touched = Set(newSelectionByPage.keys)
            let datas = touched.compactMap { hid in attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: hid) }) }
            let built = Dictionary(uniqueKeysWithValues: datas.map { d in
                let o = origins[d.id] ?? .zero
                return (d.id, Built(origin: o, strokes: Self.build(d, at: o)))
            })
            let undoState = changed ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let undoState {
                        self.applyUndoState(undoState)
                    } else {
                        self.refreshUndoState()
                    }
                    if !datas.isEmpty {
                        self.apply(datas, built: built)
                        if self.lassoToken == token { self.applyLassoSelection(newSelectionByPage) }
                    }
                }
            }
            for page in touched { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
        }
    }

    /// Inhalt der Kern-Zwischenablage mittig in den sichtbaren Bereich der aktuellen Seite einfügen.
    func lassoPaste() {
        guard let canvas else { return }
        let z = max(canvas.zoomScale, 0.01)
        let canvasCenter = CGPoint(x: (canvas.contentOffset.x + canvas.bounds.width / 2) / z,
                                   y: (canvas.contentOffset.y + canvas.bounds.height / 2) / z)
        guard let targetPage = pageAt(canvasCenter) ?? currentPage ?? order.first else { return }
        commitPending()
        flush()
        lassoToken &+= 1
        let token = lassoToken
        let o = origin(of: targetPage)
        let cx = Double(canvasCenter.x - o.x)
        let cy = Double(canvasCenter.y - o.y)
        let (core, pageId) = (core, pageId)
        writer.async {
            let pasted = attempt("heftPasteLasso", {
                try core.heftPasteLasso(pageId: pageId, heftPageId: targetPage, cx: cx, cy: cy)
            }) ?? nil
            let hasClip = core.heftHasClipboard()
            let datas: [HeftPageData] = pasted != nil
                ? [attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: targetPage) })].compactMap { $0 }
                : []
            let built = Dictionary(uniqueKeysWithValues: datas.map { d in
                (d.id, Built(origin: o, strokes: Self.build(d, at: o)))
            })
            let undoState = pasted != nil ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let link = self.link, link.canPaste != hasClip { link.canPaste = hasClip }
                    if let undoState {
                        self.applyUndoState(undoState)
                    } else {
                        self.refreshUndoState()
                    }
                    if !datas.isEmpty, let pasted {
                        self.apply(datas, built: built)
                        if self.lassoToken == token { self.applyLassoSelection([targetPage: pasted.selection]) }
                    }
                }
            }
            if pasted != nil { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: targetPage) }
        }
    }

    /// Farbe aller gewählten Striche und Textfelder über den Kern ändern (IDs bleiben erhalten).
    func lassoColor(_ css: String) {
        let selByPage = lassoSelectionByPage()
        guard !selByPage.isEmpty else { return }
        commitPending()
        flush()
        lassoToken &+= 1
        let token = lassoToken
        let origins = Dictionary(uniqueKeysWithValues: selByPage.keys.map { ($0, origin(of: $0)) })
        let (core, pageId) = (core, pageId)
        writer.async {
            var changed = false
            var touched: Set<String> = []
            for (page, sel) in selByPage {
                guard !sel.strokes.isEmpty || !sel.texts.isEmpty else { continue }
                if attempt("heftRecolorLasso", {
                    try core.heftRecolorLasso(pageId: pageId, heftPageId: page, selection: sel, color: css)
                }) != nil {
                    changed = true
                    touched.insert(page)
                }
            }
            let datas = touched.compactMap { hid in attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: hid) }) }
            let built = Dictionary(uniqueKeysWithValues: datas.map { d in
                let o = origins[d.id] ?? .zero
                return (d.id, Built(origin: o, strokes: Self.build(d, at: o)))
            })
            let undoState = changed ? core.heftUndoState(pageId: pageId) : nil
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    if let undoState {
                        self.applyUndoState(undoState)
                    } else {
                        self.refreshUndoState()
                    }
                    if !datas.isEmpty {
                        self.apply(datas, built: built)
                        if self.lassoToken == token { self.applyLassoSelection(selByPage) }
                    }
                }
            }
            for page in touched { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
        }
    }
}
