import PencilKit
import UIKit

/// Lasso-Auswahl für Striche, Bilder und Textfelder: Verschieben, Skalieren, Drehen, Löschen,
/// Kopieren, Einfügen, Duplizieren und Umfärben – durchgängig mit Kern-Undo.
extension HeftCanvas.Coordinator {
    func lassoSelect(_ polygon: [CGPoint]) {
        guard let canvas else { return }
        var minX = CGFloat.infinity, minY = CGFloat.infinity, maxX = -CGFloat.infinity, maxY = -CGFloat.infinity
        for p in polygon {
            minX = min(minX, p.x); minY = min(minY, p.y); maxX = max(maxX, p.x); maxY = max(maxY, p.y)
        }
        let bounds = CGRect(x: minX, y: minY, width: maxX - minX, height: maxY - minY)
        lassoSeeds = Set(canvas.drawing.strokes.filter { stroke in
            known[stroke.randomSeed] != nil && stroke.renderBounds.intersects(bounds) && HeftLassoLayer.contains(polygon, stroke: stroke)
        }.map(\.randomSeed))
        lassoImageIds = []
        lassoTextIds = []
        for (page, data) in loaded {
            let o = origin(of: page)
            for im in data.images where !im.background {
                let r = CGRect(x: o.x + im.x, y: o.y + im.y, width: max(1, im.w), height: max(1, im.h))
                if r.intersects(bounds), HeftLassoLayer.containsRect(polygon, r) { lassoImageIds.append((page, im.id)) }
            }
            for tb in data.texts {
                let r = CGRect(x: o.x + tb.x, y: o.y + tb.y, width: max(1, tb.w ?? 200), height: max(1, tb.h ?? 36))
                if r.intersects(bounds), HeftLassoLayer.containsRect(polygon, r) { lassoTextIds.append((page, tb.id)) }
            }
        }
        refreshLasso()
    }

    func lassoPages() -> Set<String> { Set(lassoSeeds.compactMap { known[$0]?.page }) }

    func lassoStrokes() -> [PKStroke] {
        guard let canvas, !lassoSeeds.isEmpty else { return [] }
        return canvas.drawing.strokes.filter { lassoSeeds.contains($0.randomSeed) }
    }

    func refreshLasso() {
        let list = lassoStrokes()
        lassoSeeds = Set(list.map(\.randomSeed))
        var rect = list.reduce(CGRect.null) { $0.union($1.renderBounds) }
        lassoImageIds = lassoImageIds.filter { item in
            guard let im = loaded[item.page]?.images.first(where: { $0.id == item.id }) else { return false }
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
        lasso.show(total == 0 || rect.isNull ? nil : rect)
        if link?.lassoCount != total { link?.lassoCount = total }
    }

    func clearLasso() {
        guard !lassoSeeds.isEmpty || !lassoImageIds.isEmpty || !lassoTextIds.isEmpty || lasso.box != nil else { return }
        lassoSeeds = []
        lassoImageIds = []
        lassoTextIds = []
        lasso.show(nil)
        if link?.lassoCount != 0 { link?.lassoCount = 0 }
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

    /// Verschieben/Skalieren/Drehen direkt in den Kern schreiben (ein Undo-Schritt für Striche + Objekte).
    func lassoCommit(_ t: CGAffineTransform) {
        guard let canvas else { return }
        guard !t.isIdentity else {
            updateInk(only: lassoPages())
            refreshLasso()
            return
        }
        flush()
        var changed = false
        let pureMove = abs(t.a - 1) < 1e-4 && abs(t.b) < 1e-4 && abs(t.c) < 1e-4 && abs(t.d - 1) < 1e-4
        if !lassoSeeds.isEmpty {
            var all = canvas.drawing.strokes
            var movesByPage: [String: [String]] = [:]
            var rewritePages: Set<String> = []
            for i in all.indices where lassoSeeds.contains(all[i].randomSeed) {
                let seed = all[i].randomSeed
                guard let k = known[seed] else { continue }
                all[i].transform = all[i].transform.concatenating(t)
                if pureMove {
                    movesByPage[k.page, default: []].append(k.id)
                } else {
                    rewritePages.insert(k.page)
                    removeStrokes([(page: k.page, id: k.id)])
                    let shape = liveShape(all[i])
                    known[seed] = nil
                    addStroke(all[i], original: (page: k.page, data: k.data), shape: shape)
                }
            }
            applying = true
            canvas.drawing = PKDrawing(strokes: all)
            applying = false
            for (page, ids) in movesByPage {
                if attempt("heftMoveStrokes", {
                    try core.heftMoveStrokes(pageId: pageId, heftPageId: page, ids: ids, dx: Double(t.tx), dy: Double(t.ty))
                }) != nil { changed = true }
                HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page)
            }
            if !rewritePages.isEmpty {
                for page in rewritePages {
                    let add = batchAdd.removeValue(forKey: page) ?? []
                    let remove = batchRemove.removeValue(forKey: page) ?? []
                    if attempt("heftCommitStrokes", {
                        try core.heftCommitStrokes(pageId: pageId, heftPageId: page, add: add, remove: remove)
                    }) != nil { changed = true }
                    HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page)
                }
            }
            updateInk(only: lassoPages())
        }
        if !lassoImageIds.isEmpty || !lassoTextIds.isEmpty {
            let s = hypot(t.a, t.b)
            let changedPages = Set(lassoImageIds.map(\.page) + lassoTextIds.map(\.page))
            for item in lassoImageIds {
                guard let im = loaded[item.page]?.images.first(where: { $0.id == item.id }) else { continue }
                let o = origin(of: item.page)
                let center = CGPoint(x: o.x + im.x + im.w / 2, y: o.y + im.y + im.h / 2).applying(t)
                let nw = max(24.0, im.w * Double(s)), nh = max(24.0, im.h * Double(s))
                if attempt("heftSetImageFrame", {
                    try core.heftSetImageFrame(pageId: pageId, heftPageId: item.page, imageId: im.id,
                                               x: Double(center.x - o.x) - nw / 2, y: Double(center.y - o.y) - nh / 2, w: nw, h: nh)
                }) != nil { changed = true }
            }
            for item in lassoTextIds {
                guard var tb = loaded[item.page]?.texts.first(where: { $0.id == item.id }) else { continue }
                let o = origin(of: item.page)
                let w = tb.w ?? 200, h = tb.h ?? 36
                let center = CGPoint(x: o.x + tb.x + w / 2, y: o.y + tb.y + h / 2).applying(t)
                let nw = max(60.0, w * Double(s)), nh = max(20.0, h * Double(s))
                tb.x = Double(center.x - o.x) - nw / 2
                tb.y = Double(center.y - o.y) - nh / 2
                tb.w = nw
                if tb.h != nil { tb.h = nh }
                if abs(s - 1) > 0.001, let sz = tb.size { tb.size = min(96, max(10, sz * Double(s))) }
                if attempt("heftSetText", { try core.heftSetText(pageId: pageId, heftPageId: item.page, text: tb) }) != nil {
                    changed = true
                }
            }
            for p in changedPages { if let d = try? core.heftPage(pageId: pageId, heftPageId: p) { loaded[p] = d } }
            refreshObjects(force: true)
        }
        if changed { refreshUndoState() }
        refreshLasso()
    }

    /// Gemischte Lasso-Auswahl (Striche, Bilder, Textfelder) in einem Undo-Schritt löschen.
    func lassoDelete() {
        guard let canvas, !lassoSeeds.isEmpty || !lassoImageIds.isEmpty || !lassoTextIds.isEmpty else { return }
        flush()
        let seeds = lassoSeeds
        var strokesByPage: [String: [String]] = [:]
        for seed in seeds {
            if let k = known.removeValue(forKey: seed) { strokesByPage[k.page, default: []].append(k.id) }
        }
        let imgsByPage = Dictionary(grouping: lassoImageIds, by: \.page).mapValues { $0.map(\.id) }
        let txtsByPage = Dictionary(grouping: lassoTextIds, by: \.page).mapValues { $0.map(\.id) }
        clearLasso()
        if !seeds.isEmpty {
            let keep = canvas.drawing.strokes.filter { !seeds.contains($0.randomSeed) }
            applying = true
            canvas.drawing = PKDrawing(strokes: keep)
            applying = false
        }
        let allPages = Set(strokesByPage.keys).union(imgsByPage.keys).union(txtsByPage.keys)
        var changed = false
        for page in allPages {
            if attempt("heftDeleteLasso", {
                try core.heftDeleteLasso(pageId: pageId, heftPageId: page,
                                         selection: HeftSelection(strokes: strokesByPage[page] ?? [],
                                                                  images: imgsByPage[page] ?? [],
                                                                  texts: txtsByPage[page] ?? []))
            }) != nil { changed = true }
            if let d = try? core.heftPage(pageId: pageId, heftPageId: page) { loaded[page] = d }
        }
        if changed { refreshUndoState() }
        updateInk(only: allPages)
        if !imgsByPage.isEmpty || !txtsByPage.isEmpty { refreshObjects(force: true) }
    }

    /// Ausgewählte Striche; gezeichnete Formen in ihrer jetzigen Lage (Koordinaten der Fläche).
    private func lassoItems() -> [(stroke: PKStroke, data: HeftStroke, shape: HeftShape?)] {
        lassoStrokes().compactMap { s in known[s.randomSeed].map { (stroke: s, data: $0.data, shape: liveShape(s)) } }
    }

    func lassoCopy() {
        Self.clipboard = lassoItems()
        link?.canPaste = !Self.clipboard.isEmpty
    }

    func lassoCut() {
        lassoCopy()
        lassoDelete()
    }

    func lassoDuplicate() {
        let items = lassoItems()
        let imgsByPage = Dictionary(grouping: lassoImageIds, by: \.page).mapValues { $0.map(\.id) }
        let txtsByPage = Dictionary(grouping: lassoTextIds, by: \.page).mapValues { $0.map(\.id) }
        if !items.isEmpty { insert(items, by: CGPoint(x: 28, y: 28)) }
        var newImgs: [(page: String, id: String)] = []
        var newTxts: [(page: String, id: String)] = []
        let objPages = Set(imgsByPage.keys).union(txtsByPage.keys)
        var objChanged = false
        for page in objPages {
            if let dup = attempt("heftDuplicateLasso", {
                try core.heftDuplicateLasso(pageId: pageId, heftPageId: page,
                                            selection: HeftSelection(strokes: [], images: imgsByPage[page] ?? [],
                                                                     texts: txtsByPage[page] ?? []))
            }) {
                objChanged = true
                newImgs.append(contentsOf: dup.selection.images.map { (page, $0) })
                newTxts.append(contentsOf: dup.selection.texts.map { (page, $0) })
                if let d = try? core.heftPage(pageId: pageId, heftPageId: page) { loaded[page] = d }
            }
        }
        if objChanged { refreshUndoState() }
        if !objPages.isEmpty {
            lassoImageIds = newImgs
            lassoTextIds = newTxts
            refreshObjects(force: true)
            refreshLasso()
        }
    }

    func lassoPaste() {
        guard let canvas, !Self.clipboard.isEmpty else { return }
        let z = max(canvas.zoomScale, 0.01)
        let c = CGPoint(x: (canvas.contentOffset.x + canvas.bounds.width / 2) / z,
                        y: (canvas.contentOffset.y + canvas.bounds.height / 2) / z)
        let b = Self.clipboard.reduce(CGRect.null) { $0.union($1.stroke.renderBounds) }
        insert(Self.clipboard, by: CGPoint(x: c.x - b.midX, y: c.y - b.midY))
    }

    func insert(_ items: [(stroke: PKStroke, data: HeftStroke, shape: HeftShape?)], by d: CGPoint) {
        guard let canvas, !items.isEmpty else { return }
        var added: [PKStroke] = []
        for item in items {
            var c = item.stroke
            c.randomSeed = UInt32.random(in: 1...UInt32.max)
            c.transform = item.stroke.transform.concatenating(CGAffineTransform(translationX: d.x, y: d.y))
            added.append(c)
        }
        applying = true
        canvas.drawing = PKDrawing(strokes: canvas.drawing.strokes + added)
        applying = false
        for (c, item) in zip(added, items) {
            guard let page = pageOf(c) else { continue }
            let shape = item.shape.map { HeftInk.transformed($0, CGAffineTransform(translationX: d.x, y: d.y)) }
            addStroke(c, original: (page: page, data: item.data), shape: shape)
        }
        flush()
        updateInk()
        lassoSeeds = Set(added.map(\.randomSeed))
        refreshLasso()
    }

    func lassoColor(_ css: String) {
        guard let canvas else { return }
        var changedPages: Set<String> = []
        for s in canvas.drawing.strokes {
            guard lassoSeeds.contains(s.randomSeed), let k = known[s.randomSeed], k.data.color != css else { continue }
            changedPages.insert(k.page)
            removeStrokes([(page: k.page, id: k.id)])
            let shape = liveShape(s)
            known[s.randomSeed] = nil
            var data = k.data
            data.color = css
            addStroke(s, original: (page: k.page, data: data), shape: shape)
        }
        guard !changedPages.isEmpty else { return }
        flush()
        updateInk(only: changedPages)
        for page in changedPages { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
    }
}
