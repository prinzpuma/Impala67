import PencilKit
import UIKit

/// Objekt-Ebene (Bilder und Textfelder) sowie direktes Schreiben von Text auf der Seite (`HeftTextInline.swift`).
/// Jede Änderung an Bildern und Textfeldern aktualisiert den Rückgängig-Zustand aus dem Kern.
extension HeftCanvas.Coordinator {
    // MARK: Bilder und Textfelder anzeigen

    func refreshObjects(force: Bool) {
        guard let r = visibleRange() else { return }
        let ids = clamped(r.lowerBound - 2, r.upperBound + 2).filter { loaded[$0] != nil }
        guard force || ids != objectPages || r != objectVisible else { return }
        objectPages = ids
        objectVisible = r
        let placed = ids.compactMap { id in loaded[id].map { HeftPlaced(origin: origin(of: id), data: $0) } }
        objectPage.removeAll()
        for p in placed {
            for im in p.data.images { objectPage[im.id] = p.data.id }
            for t in p.data.texts { objectPage[t.id] = p.data.id }
        }
        showImages(placed, visible: Set(clamped(r.lowerBound, r.upperBound)))
        texts.configure(size: contentSize, pages: placed) { _ in nil }
        select.configure(size: contentSize, pages: placed)
        if link?.selection != select.selected {
            let kept = select.selected
            DispatchQueue.main.async { [weak self] in self?.link?.selection = kept }
        }
        layoutPage()
    }

    func showImages(_ placed: [HeftPlaced], visible: Set<String>) {
        imageLoad?.cancel()
        imageLoad = nil
        let scale = canvas?.traitCollection.displayScale ?? 2
        let size = contentSize
        let fullPixels = { (im: HeftImage) in min(4096, Int(max(im.w, im.h) * scale * 2)) }
        let previewPixels = { (im: HeftImage) in min(1024, fullPixels(im)) }
        var resolved: [String: UIImage] = [:]
        var visibleMissing: [(page: String, image: HeftImage, pixels: Int)] = []
        var neighborMissing: [(page: String, image: HeftImage, pixels: Int)] = []
        for p in placed {
            let isVisible = visible.contains(p.data.id)
            for im in p.data.images {
                let full = fullPixels(im)
                let preview = previewPixels(im)
                let cachedFull = HeftImages.cached(im, maxPixels: full)
                let cachedPreview = HeftImages.cached(im, maxPixels: preview)
                if let hit = cachedFull ?? cachedPreview { resolved[im.id] = hit }
                if isVisible {
                    if cachedFull == nil { visibleMissing.append((page: p.data.id, image: im, pixels: full)) }
                } else if cachedFull == nil && cachedPreview == nil {
                    neighborMissing.append((page: p.data.id, image: im, pixels: preview))
                }
            }
        }
        images.configure(size: size, pages: placed) { im in resolved[im.id] }
        guard !visibleMissing.isEmpty || !neighborMissing.isEmpty else { return }
        let (core, pageId) = (core, pageId)
        imageLoad = Task { [weak self] in
            var loadedImages = resolved
            for m in visibleMissing {
                if let img = await HeftImages.load(core: core, pageId: pageId, heftPageId: m.page, image: m.image, maxPixels: m.pixels) {
                    loadedImages[m.image.id] = img
                }
                if Task.isCancelled { return }
            }
            if !visibleMissing.isEmpty {
                guard let self, !Task.isCancelled else { return }
                let snap = loadedImages
                self.images.configure(size: size, pages: placed) { im in snap[im.id] }
                self.layoutPage()
            }
            guard !neighborMissing.isEmpty else { return }
            for m in neighborMissing {
                if let img = await HeftImages.load(core: core, pageId: pageId, heftPageId: m.page, image: m.image, maxPixels: m.pixels) {
                    loadedImages[m.image.id] = img
                }
                if Task.isCancelled { return }
            }
            guard let self, !Task.isCancelled else { return }
            let snap = loadedImages
            self.images.configure(size: size, pages: placed) { im in snap[im.id] }
            self.layoutPage()
        }
    }

    // MARK: Auswahl, Bearbeiten und Löschen

    func visibleTarget() -> (heftPageId: String, point: CGPoint)? {
        guard let canvas else { return nil }
        let z = max(canvas.zoomScale, 0.01)
        let c = CGPoint(x: (canvas.contentOffset.x + canvas.bounds.width / 2) / z,
                        y: (canvas.contentOffset.y + canvas.bounds.height / 2) / z)
        guard let id = pageAt(c) else { return nil }
        let o = origin(of: id)
        let p = CGPoint(x: min(max(c.x - o.x, 0), Self.pageSize.width), y: min(max(c.y - o.y, 0), pageHeight(id)))
        return (heftPageId: id, point: p)
    }

    func clearSelection() {
        guard select.selected != nil else { return }
        select.select(nil)
        link?.selection = nil
    }

    func selectAfterReload(_ item: HeftSelectLayer.Item) {
        select.select(item)
        link?.selection = item
    }

    func preview(_ item: HeftSelectLayer.Item, _ frame: CGRect) {
        switch item {
        case .image(let id): images.preview(id, frame: frame)
        case .text(let id): texts.preview(id, frame: frame)
        case .shape: break
        }
    }

    func commit(_ item: HeftSelectLayer.Item, _ frame: CGRect) {
        switch item {
        case .image(let id):
            guard let page = objectPage[id] else { return }
            let f = frame.offsetBy(dx: -origin(of: page).x, dy: -origin(of: page).y)
            settleStrokes()
            if attempt("heftSetImageFrame", {
                try core.heftSetImageFrame(pageId: pageId, heftPageId: page, imageId: id,
                                           x: f.minX, y: f.minY, w: f.width, h: f.height)
            }) != nil { refreshUndoState() }
            load([page], force: true)
        case .text(let id):
            guard let page = objectPage[id], var t = text(id) else { return }
            let o = origin(of: page)
            t.x = frame.minX - o.x
            t.y = frame.minY - o.y
            t.w = frame.width
            settleStrokes()
            if attempt("heftSetText", { try core.heftSetText(pageId: pageId, heftPageId: page, text: t) }) != nil {
                refreshUndoState()
            }
            load([page], force: true)
        case .shape: break
        }
    }

    func deleteSelection() {
        guard let item = select.selected else { return }
        switch item {
        case .image(let id):
            guard let page = objectPage[id] else { return }
            settleStrokes()
            if attempt("heftRemoveImages", { try core.heftRemoveImages(pageId: pageId, heftPageId: page, ids: [id]) }) != nil {
                refreshUndoState()
            }
            load([page], force: true)
        case .text(let id):
            removeText(id)
        case .shape(let id):
            removeShape(id)
        }
        select.select(nil)
        link?.selection = nil
    }

    func text(_ id: String) -> HeftText? {
        guard let page = objectPage[id] else { return nil }
        return loaded[page]?.texts.first { $0.id == id }
    }

    /// `onPage`: Seite des offenen Textfelds. Ist sie inzwischen weggescrollt, liest der Kern das Feld.
    func setText(_ id: String, to text: String, onPage: String? = nil) {
        guard let page = onPage ?? objectPage[id],
              var t = self.text(id) ?? attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: page) })?.texts.first(where: { $0.id == id }),
              t.text != text else { return }
        if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            removeText(id, onPage: page)
            return
        }
        t.text = text
        settleStrokes()
        if attempt("heftSetText", { try core.heftSetText(pageId: pageId, heftPageId: page, text: t) }) != nil {
            refreshUndoState()
        }
        load([page], force: true)
    }

    func removeText(_ id: String, onPage: String? = nil) {
        guard let page = onPage ?? objectPage[id] else { return }
        settleStrokes()
        if attempt("heftRemoveTexts", { try core.heftRemoveTexts(pageId: pageId, heftPageId: page, ids: [id]) }) != nil {
            refreshUndoState()
        }
        load([page], force: true)
    }

    func addText(_ text: String) {
        guard let target = visibleTarget() else { return }
        let c = target.point
        settleStrokes()
        let new = attempt("heftAddText", {
            try core.heftAddText(pageId: pageId, heftPageId: target.heftPageId, text: text,
                                 x: Double(c.x) - 200, y: Double(c.y) - 30, w: 400, color: currentColor, size: 30)
        })
        if new != nil { refreshUndoState() }
        load([target.heftPageId], force: true)
        if let tid = new?.ids.first { selectAfterReload(.text(tid)) }
    }

    func editText(_ id: String) {
        guard let t = text(id), let page = objectPage[id] else { return }
        clearSelection()
        beginInline(textId: id, page: page, at: CGPoint(x: t.x, y: t.y), text: t.text,
                    width: CGFloat(t.w ?? 400), size: CGFloat(t.size ?? 30), color: t.color ?? currentTextColor)
    }

    // MARK: Text direkt auf der Seite (HeftTextInline.swift)

    private var currentTextColor: String { appliedTools?.color ?? HeftPalette.colors[0].css }

    @objc func textTapped(_ g: UITapGestureRecognizer) {
        guard let canvas else { return }
        if inlineEdit != nil {
            endInline()
            return
        }
        let z = max(canvas.zoomScale, 0.01)
        let loc = g.location(in: canvas)
        let c = CGPoint(x: loc.x / z, y: loc.y / z)
        for page in objectPages {
            guard let data = loaded[page] else { continue }
            let o = origin(of: page)
            if let t = data.texts.first(where: { !$0.text.isEmpty && HeftTextStyle.frame($0).offsetBy(dx: o.x, dy: o.y).contains(c) }) {
                beginInline(textId: t.id, page: page, at: CGPoint(x: t.x, y: t.y), text: t.text,
                            width: CGFloat(t.w ?? 400), size: CGFloat(t.size ?? 30), color: t.color ?? currentTextColor)
                return
            }
        }
        guard let page = pageAt(c) else { return }
        let o = origin(of: page)
        let x = min(max(c.x - o.x - HeftTextStyle.pad, 0), Self.pageSize.width - 120)
        let y = min(max(c.y - o.y - HeftTextStyle.pad - 21, 0), pageHeight(page) - 60)
        beginInline(textId: nil, page: page, at: CGPoint(x: x, y: y), text: "",
                    width: min(400, Self.pageSize.width - x), size: 30, color: currentTextColor)
    }

    func newInlineText() {
        guard let target = visibleTarget() else { return }
        let x = max(0, target.point.x - 200), y = max(0, target.point.y - 30)
        beginInline(textId: nil, page: target.heftPageId, at: CGPoint(x: x, y: y), text: "",
                    width: 400, size: 30, color: currentTextColor)
    }

    func beginInline(textId: String?, page: String, at p: CGPoint, text: String, width: CGFloat, size: CGFloat, color: String) {
        guard let canvas else { return }
        endInline()
        inlineEdit = (textId: textId, page: page, origin: p, width: width)
        texts.hiddenId = textId
        let o = origin(of: page)
        inline.begin(text: text, origin: CGPoint(x: p.x + o.x, y: p.y + o.y), width: width, size: size,
                     color: UIColor(css: color), zoom: canvas.zoomScale)
        if inline.superview == nil { canvas.addSubview(inline) }
        inline.becomeFirstResponder()
    }

    func endInline() {
        guard inlineEdit != nil else { return }
        if inline.isFirstResponder { _ = inline.resignFirstResponder() } else { finishInline(inline.text ?? "") }
    }

    func finishInline(_ text: String) {
        guard let edit = inlineEdit else { return }
        inlineEdit = nil
        inline.removeFromSuperview()
        texts.hiddenId = nil
        let empty = text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if let id = edit.textId {
            setText(id, to: text, onPage: edit.page)
        } else if !empty {
            settleStrokes()
            if attempt("heftAddText", {
                try core.heftAddText(pageId: pageId, heftPageId: edit.page, text: text,
                                     x: Double(edit.origin.x), y: Double(edit.origin.y), w: Double(edit.width),
                                     color: currentTextColor, size: 30)
            }) != nil { refreshUndoState() }
            load([edit.page], force: true)
        }
        canvas?.becomeFirstResponder()
    }
}
