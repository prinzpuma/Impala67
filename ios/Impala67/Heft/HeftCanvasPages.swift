import PencilKit
import UIKit

/// Seiten setzen, anordnen, im Hintergrund laden und in die PencilKit-Zeichnung übernehmen.
extension HeftCanvas.Coordinator {
    /// Seitenliste und Revision aus SwiftUI. Neue Reihenfolge: alles neu anordnen; neue Revision: neu laden.
    func setPages(_ ids: [String], revision: Int) {
        if ids != order {
            relayout(ids)
            loadedRevision = revision
            return
        }
        guard revision != loadedRevision else { return }
        loadedRevision = revision
        reloadLoaded()
    }

    /// Seiten neu anordnen: Papier für alle Seiten, Striche und Ebenen der geladenen Seiten neu laden.
    func relayout(_ ids: [String]) {
        // Offenes Textfeld zuerst speichern: Danach kennt der Canvas weder seine Seite noch seinen Platz.
        endInline()
        // Ein eben beendeter Strich wartet noch in `pending`; unten wird es geleert, er wäre sonst weg.
        commitPending()
        flush()
        order = ids
        slot = Dictionary(ids.enumerated().map { ($0.element, $0.offset) }, uniquingKeysWith: { a, _ in a })
        for id in heights.keys where slot[id] == nil { heights[id] = nil }
        computeTops()
        guard let canvas else { return }
        imageLoad?.cancel()
        loaded.removeAll()
        loading.removeAll()
        known.removeAll()
        eraseRun = nil
        reloadAfterErase = false
        evictTask?.cancel()
        pending.removeAll()
        objectPages = []
        objectVisible = nil
        objectPage.removeAll()
        for v in inks.values { v.removeFromSuperview() }
        inks.removeAll()
        applying = true
        canvas.drawing = PKDrawing()
        applying = false
        canvas.undoManager?.removeAllActions()
        for (id, v) in papers where slot[id] == nil {
            v.removeFromSuperview()
            papers[id] = nil
        }
        for (i, id) in ids.enumerated() {
            let v: HeftPaperView
            if let existing = papers[id] {
                v = existing
            } else {
                v = HeftPaperView()
                v.setCornerRadius(pageCornerRadius)
                v.configure(size: sizeOf(id), paper: "blank")
                paperBox.addSubview(v)
                papers[id] = v
            }
            v.setCornerRadius(pageCornerRadius)
            v.configure(size: sizeOf(id), paper: v.kind.isEmpty ? "blank" : v.kind)
            v.origin = origin(i)
            v.setNumber(i + 1)
        }
        images.configure(size: contentSize, pages: []) { _ in nil }
        texts.configure(size: contentSize, pages: []) { _ in nil }
        select.configure(size: contentSize, pages: [])
        lasso.configure(size: contentSize)
        laser.configure(size: contentSize)
        eraser.configure(size: contentSize)
        shapes.configure(size: contentSize)
        clearLasso()
        let z = canvas.zoomScale
        canvas.contentSize = CGSize(width: contentSize.width * z, height: contentSize.height * z)
        layoutPage()
        if let target = pendingScroll, slot[target.id] != nil {
            pendingScroll = nil
            scroll(to: target.id, animated: target.animated)
        }
        windowChanged()
        fetchHeights()
    }

    /// Geladene Seiten neu lesen (fremde Änderung, Bilder/Textfelder, Papier, Undo/Redo).
    func reload() {
        reloadLoaded()
    }

    func reloadLoaded() {
        let near = visibleRange().map { Set(clamped($0.lowerBound - 2, $0.upperBound + 2)) } ?? []
        for id in loaded.keys where !near.contains(id) { loaded[id] = nil }
        let targets = order.filter { loaded[$0] != nil || near.contains($0) }
        load(targets, force: true)
    }

    /// Seiten im Hintergrund aus dem Kern lesen – hinter allem schon Geschriebenen – und anzeigen.
    // funktion: heft.oeffnen
    func load(_ ids: [String], force: Bool = false) {
        if force { reloadPending.formUnion(ids.filter { loading.contains($0) }) }
        let need = ids.filter { (force || loaded[$0] == nil) && !loading.contains($0) }
        guard !need.isEmpty else { return }
        reloadPending.subtract(need)
        flush()
        loading.formUnion(need)
        let (core, pageId) = (core, pageId)
        let origins = Dictionary(uniqueKeysWithValues: need.map { ($0, origin(of: $0)) })
        writer.async {
            let datas = need.compactMap { hid in attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: hid) }) }
            let built = datas.map { d in Built(origin: origins[d.id] ?? .zero, strokes: Self.build(d, at: origins[d.id] ?? .zero)) }
            DispatchQueue.main.async { [weak self] in
                guard let self else { return }
                let done = Profiler.shared.begin("heft.load")
                defer { done() }
                self.loading.subtract(need)
                self.apply(datas, built: Dictionary(uniqueKeysWithValues: zip(datas.map(\.id), built)))
                let again = self.reloadPending.intersection(need)
                if !again.isEmpty {
                    self.reloadPending.subtract(again)
                    self.load(Array(again), force: true)
                }
            }
        }
    }

    /// Im Hintergrund vorbereitete (durchsichtige) PencilKit-Striche einer Seite, nach Seed.
    struct Built {
        let origin: CGPoint
        let strokes: [UInt32: PKStroke]
    }

    nonisolated static func build(_ d: HeftPageData, at o: CGPoint) -> [UInt32: PKStroke] {
        var out: [UInt32: PKStroke] = [:]
        out.reserveCapacity(d.strokes.count)
        for s in d.strokes {
            let seed = HeftInk.seed(s.id)
            if let pk = HeftInk.pkStroke(s, seed: seed, hidden: true, offset: o) { out[seed] = pk }
        }
        return out
    }

    /// Gelesene Seiten anzeigen: ihre Striche in der Zeichnung ersetzen, Papier, Objekte und Tinte nachziehen.
    func apply(_ datas: [HeftPageData], built: [String: Built] = [:]) {
        guard let canvas else { return }
        flushErase()
        // Läuft auf der Seite gerade der Radierer, brächte dieser Stand das Radierte zurück: danach neu laden.
        let erasing = eraseRun?.page
        if datas.contains(where: { $0.id == erasing }) { reloadAfterErase = true }
        let fresh = datas.filter { slot[$0.id] != nil && $0.id != erasing }
        guard !fresh.isEmpty else { return }
        let pages = Set(fresh.map(\.id))
        for d in fresh { loaded[d.id] = d }
        fresh.forEach(learnHeight)
        let current = canvas.drawing.strokes
        let old = known
        var out: [PKStroke] = []
        out.reserveCapacity(current.count)
        var reusable: [UInt32: PKStroke] = [:]
        var freshInk: [String: [(id: String, pk: PKStroke)]] = [:]
        // Eben Eingefügtes (Form, Kopie), das dieses Laden noch nicht kennt, darf nicht verschwinden.
        let unsaved = pages.reduce(into: Set<String>()) { $0.formUnion((batchAdd[$1] ?? []).map(\.id)); $0.formUnion(flushingIds[$1] ?? []) }
        for pk in current {
            guard let k = old[pk.randomSeed], pages.contains(k.page) else {
                out.append(pk)
                continue
            }
            if HeftInk.isHidden(pk) {
                if pk.transform == .identity { reusable[pk.randomSeed] = pk }
            }
            if !HeftInk.isHidden(pk) || unsaved.contains(k.id) {
                freshInk[k.page, default: []].append((id: k.id, pk: pk))
            }
            known[pk.randomSeed] = nil
        }
        for d in fresh {
            let o = origin(of: d.id)
            let ready = built[d.id].flatMap { $0.origin == o ? $0.strokes : nil } ?? [:]
            var ids = Set<String>()
            let removed = Set(batchRemove[d.id] ?? []).union(flushingRemoved[d.id] ?? [])
            for s in d.strokes where !removed.contains(s.id) {
                ids.insert(s.id)
                let seed = HeftInk.seed(s.id)
                if let k = old[seed], k.page == d.id, k.data == s, let pk = reusable[seed] {
                    out.append(pk)
                    known[seed] = k
                    continue
                }
                guard let pk = ready[seed] ?? HeftInk.pkStroke(s, seed: seed, hidden: true, offset: o) else { continue }
                out.append(pk)
                known[seed] = Known(id: s.id, page: d.id, data: s, drawn: .identity)
            }
            let keepIds = Set((batchAdd[d.id] ?? []).map(\.id)).union(flushingIds[d.id] ?? [])
            for f in freshInk[d.id] ?? [] where !ids.contains(f.id) && keepIds.contains(f.id) {
                out.append(f.pk)
                known[f.pk.randomSeed] = old[f.pk.randomSeed]
            }
            papers[d.id]?.configure(size: sizeOf(d.id), paper: d.paper)
        }
        let unchanged = out.count == current.count && zip(out, current).allSatisfy { $0.randomSeed == $1.randomSeed }
        if !unchanged {
            applying = true
            canvas.drawing = PKDrawing(strokes: out)
            applying = false
        }
        if let r = visibleRange() { _ = syncInkViews(r) }
        refreshObjects(force: true)
        updateInk()
        layoutPage()
        viewportChanged()
        if !lassoSeeds.isEmpty { refreshLasso() }
    }
}
