import PencilKit
import SwiftUI
import UIKit.UIGestureRecognizerSubclass

/// Das ganze Heft als eine durchlaufende Fläche wie in der PWA (`.heft-pages`): alle Seiten untereinander,
/// frei scrollen und zoomen über Seitengrenzen hinweg, ein PencilKit-Canvas für alles (ein Rückgängig-Verlauf,
/// Lasso und Lineal überall). Der Kern ist die einzige Quelle: Seiten in der Nähe des sichtbaren Bereichs
/// werden aus `heftPage` geladen; jede Änderung am Canvas (Stift, Radierer, Lasso, Rückgängig) wird mit dem
/// letzten Stand verglichen und als Kern-Aufruf der jeweiligen Seite geschrieben – dieselben Events wie in
/// der PWA, damit der Sync unverändert bleibt. Ein Strich gehört zu der Seite, auf der er beginnt.
struct HeftCanvas: UIViewRepresentable {
    let core: ImpalaCore
    let pageId: String
    /// Seiten des Hefts in Reihenfolge.
    let pageIds: [String]
    /// Seite, die beim Öffnen gezeigt wird.
    let initialPageId: String?
    /// Zählt hoch, wenn das Heft außerhalb des Canvas geändert wurde (anderes Gerät, Seitenübersicht).
    let revision: Int
    /// Verbindung zur Leiste (Auswahl, Einfügen an der sichtbaren Stelle).
    let link: HeftCanvasLink
    /// Gewähltes Werkzeug aus der eigenen Leiste (`HeftToolPill`).
    let tools: HeftToolSetting
    /// Die Seite in der Mitte der Ansicht hat gewechselt (Seitenanzeige „n / m“).
    let onCurrentPage: (String) -> Void
    /// Über das Ende der letzten Seite hinaus gezogen (Hochziehen für eine neue Seite wie in der PWA).
    let onPullAdd: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(core: core, pageId: pageId, initialPageId: initialPageId) }

    func makeUIView(context: Context) -> PKCanvasView {
        let canvas = HeftCanvasView()
        canvas.delegate = context.coordinator
        // Wie „Nur Stift zeichnet“ der PWA; umgestellt über die Leiste (`apply`).
        canvas.drawingPolicy = .pencilOnly
        // Papier ist in beiden Modi hell; sonst kehrt PencilKit die Farben im Dunkelmodus um.
        canvas.overrideUserInterfaceStyle = .light
        // Durchsichtig, sonst übermalt PencilKit das Papier darunter mit der Hintergrundfarbe (schwarzes
        // Heft im Dunkelmodus). Die Arbeitsfläche um die Seiten liefert der Hintergrund von `HeftScreen`.
        canvas.isOpaque = false
        canvas.backgroundColor = .clear
        canvas.minimumZoomScale = 0.25
        canvas.maximumZoomScale = 5
        // Harte Zoomgrenze wie `heft-viewport.js` (clamp): kein Zurückfedern über die Grenze hinaus,
        // das beim Zurückspringen zusätzlich die mitlaufenden Seitenränder verschiebt.
        canvas.bouncesZoom = false
        canvas.alwaysBounceVertical = true
        // Doppeltipp mit dem Finger zoomt (der Stift zeichnet weiter).
        let doubleTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleDoubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        doubleTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvas.addGestureRecognizer(doubleTap)
        // Wie `heft-viewport.js`: Doppel-Tipp mit zwei Fingern nimmt zurück (ein einzelner kam beim Umgreifen
        // zu oft versehentlich), Tipp mit drei Fingern wiederholt. Nur Finger, nie der Stift.
        let undoTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleUndoTap(_:)))
        undoTap.numberOfTouchesRequired = 2
        undoTap.numberOfTapsRequired = 2
        undoTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvas.addGestureRecognizer(undoTap)
        let redoTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleRedoTap(_:)))
        redoTap.numberOfTouchesRequired = 3
        redoTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvas.addGestureRecognizer(redoTap)
        // Doppeltippen/Drücken am Apple Pencil (sonst übernimmt das Apples Werkzeugleiste).
        canvas.addInteraction(UIPencilInteraction(delegate: context.coordinator))
        context.coordinator.attach(canvas)
        canvas.onLayout = { [weak coordinator = context.coordinator] in coordinator?.layoutChanged() }
        return canvas
    }

    func updateUIView(_ canvas: PKCanvasView, context: Context) {
        let c = context.coordinator
        c.link = link
        link.coordinator = c
        c.onCurrentPage = onCurrentPage
        c.onPullAdd = onPullAdd
        c.apply(tools)
        c.setPages(pageIds, revision: revision)
    }

    static func dismantleUIView(_ canvas: PKCanvasView, coordinator: Coordinator) {
        coordinator.rememberView()
        coordinator.flush()
        coordinator.stopObserving()
    }

    @MainActor
    final class Coordinator: NSObject, PKCanvasViewDelegate, UIPencilInteractionDelegate {
        private let core: ImpalaCore
        private let pageId: String
        private weak var canvas: PKCanvasView?
        weak var link: HeftCanvasLink?
        var onCurrentPage: ((String) -> Void)?
        var onPullAdd: (() -> Void)?
        /// Doppeltipp-Zoom mit festem Punkt unter dem Finger (`HeftZoomAnimator.swift`).
        private let zoomer = HeftZoomAnimator()

        // MARK: Lage der Seiten

        /// Seitenbreite des Kerns (`PAGE_W`, für alle Seiten gleich) und Standardhöhe (`PAGE_H`, A4) für
        /// Seiten, deren Höhe noch nicht bekannt ist. Die Höhe hat jede Seite selbst (`HeftPageData.height`).
        private static let pageSize = CGSize(width: 1000, height: 1414)
        /// Abstand zwischen den Seiten (Platz für „Seite n“ darunter), in Seitenkoordinaten.
        private static let gap: CGFloat = 44
        private static let gutter: CGFloat = 24
        /// Oben Platz für die schwebende Leiste.
        private static let topInset: CGFloat = 72

        private var order: [String] = []
        private var slot: [String: Int] = [:]
        private var initialPageId: String?
        private var currentPage: String?
        /// Sprungziel, das erst nach dem nächsten Seiten-Layout angewendet werden kann.
        private var pendingScroll: (id: String, animated: Bool)?

        /// Bekannte Seitenhöhen (Seitenkoordinaten); fehlt eine, gilt A4 bis sie gelesen ist.
        private var heights: [String: CGFloat] = [:]
        private var fetchingHeights: Set<String> = []
        /// Oberkante jeder Seite in `order` (Seiten stehen mit [gap] Abstand untereinander).
        private var tops: [CGFloat] = []

        private func pageHeight(_ id: String) -> CGFloat { heights[id] ?? Self.pageSize.height }
        private func sizeOf(_ id: String) -> CGSize { CGSize(width: Self.pageSize.width, height: pageHeight(id)) }

        private func computeTops() {
            var y: CGFloat = 0
            tops = order.map { id in
                defer { y += pageHeight(id) + Self.gap }
                return y
            }
        }

        private func origin(_ index: Int) -> CGPoint { CGPoint(x: 0, y: index < tops.count ? tops[index] : 0) }
        private func origin(of id: String) -> CGPoint { origin(slot[id] ?? 0) }
        private var contentSize: CGSize {
            let end = order.last.map { (tops.last ?? 0) + pageHeight($0) } ?? 0
            return CGSize(width: Self.pageSize.width, height: max(1, end + 30))
        }

        /// Index der Seite, zu der die Höhe [y] der Fläche gehört (im Zwischenraum: die nähere/untere).
        private func index(at y: CGFloat) -> Int {
            var lo = 0, hi = tops.count - 1
            while lo < hi {
                let mid = (lo + hi + 1) / 2
                if tops[mid] - Self.gap / 2 <= y { lo = mid } else { hi = mid - 1 }
            }
            return lo
        }

        /// Seite, zu der ein Punkt der Fläche gehört (im Zwischenraum: die nähere).
        private func pageAt(_ p: CGPoint) -> String? {
            guard !order.isEmpty, tops.count == order.count else { return nil }
            return order[index(at: p.y)]
        }

        /// Höhen unbekannter Seiten im Hintergrund lesen (ein Kern-Lesen je Seite hinter allem Geschriebenen);
        /// weichen sie von A4 ab, werden die Seiten neu gelegt.
        private func fetchHeights() {
            let missing = order.filter { heights[$0] == nil && !fetchingHeights.contains($0) }
            guard !missing.isEmpty else { return }
            fetchingHeights.formUnion(missing)
            let (core, pageId) = (core, pageId)
            writer.async {
                // Ein Kern-Aufruf für alle Höhen (statt jede Seite einzeln zu lesen).
                let ids = core.heftPageIds(pageId: pageId), hs = core.heftPageHeights(pageId: pageId)
                var found: [String: CGFloat] = [:]
                for (id, h) in zip(ids, hs) where missing.contains(id) { found[id] = CGFloat(h) }
                let result = found
                DispatchQueue.main.async { [weak self] in
                    MainActor.assumeIsolated { self?.heightsFetched(missing, result) }
                }
            }
        }

        private func heightsFetched(_ asked: [String], _ found: [String: CGFloat]) {
            fetchingHeights.subtract(asked)
            let changed = found.contains { slot[$0.key] != nil && pageHeight($0.key) != $0.value }
            for (id, h) in found { heights[id] = h }
            if changed { relayout(order) }
        }

        private func relayoutSame() { relayout(order) }

        /// Eine geladene Seite meldet ihre Höhe (Sync/Import kann sie ändern); weicht sie ab, neu legen.
        private func learnHeight(_ d: HeftPageData) {
            let h = CGFloat(d.height)
            guard slot[d.id] != nil, heights[d.id] != h else { return }
            let had = heights[d.id] != nil
            heights[d.id] = h
            // Unbekannt = A4 angenommen: nur bei Abweichung neu legen.
            if had || h != Self.pageSize.height { DispatchQueue.main.async { [weak self] in self?.relayoutSame() } }
        }

        // MARK: Ebenen

        /// Unter den Strichen: Papier (alle Seiten), Bilder, sichtbare Striche (geladene Seiten).
        private let under = UIView()
        private let paperBox = UIView()
        private let inkBox = UIView()
        private let images = HeftObjectsView(.images)
        private let texts = HeftObjectsView(.texts)
        private let select = HeftSelectLayer()
        private let lasso = HeftLassoLayer()
        private let laser = HeftLaserLayer()
        private let eraser = HeftEraseLayer()
        /// Text direkt auf der Seite (HeftTextInline.swift) und was gerade bearbeitet wird (Seitenkoordinaten).
        private let inline = HeftInlineText()
        private var inlineEdit: (textId: String?, page: String, origin: CGPoint)?
        private let textTap = UITapGestureRecognizer()
        /// Scroll-Geste der Leinwand vor Lasso/Laser (wird danach wiederhergestellt).
        private var panDefaults: (types: [NSNumber], min: Int)?
        /// Mit dem Lasso ausgewählte Striche (PencilKit-Schlüssel).
        private var lassoSeeds: Set<UInt32> = []
        private var lassoImageIds: [(page: String, id: String)] = []
        private var lassoTextIds: [(page: String, id: String)] = []
        /// Kopierte Striche (alle Hefte dieser Sitzung), mit ihren Kerndaten.
        private static var clipboard: [(stroke: PKStroke, data: HeftStroke)] = []
        private var papers: [String: HeftPaperView] = [:]
        private var inks: [String: HeftInkView] = [:]
        private let hold = HoldWatcher(target: nil, action: nil)

        // MARK: Geladene Seiten

        /// Daten der geladenen Seiten (Bilder, Textfelder, Papier; Striche nur beim Laden).
        private var loaded: [String: HeftPageData] = [:]
        private var loading: Set<String> = []
        /// Seiten, deren Bilder/Textfelder gerade angezeigt werden.
        private var objectPages: [String] = []
        /// Seite je Bild- bzw. Textfeld-ID (für Auswahl, Verschieben, Löschen).
        private var objectPage: [String: String] = [:]
        private var loadedRevision = -1
        private var imageLoad: Task<Void, Never>?

        private var applying = false
        private var fitted = false
        private var lastWidth: CGFloat = 0

        /// Bekannte Striche je PencilKit-Schlüssel (`randomSeed`): Kern-ID, Seite, Daten und Lage beim letzten
        /// Abgleich. Die Punkte in `data` sind Seitenkoordinaten; `drawn` ist die Lage, in der sie gelten
        /// (geladen: Identität; neu geschrieben: Lage beim Schreiben). Verschieben ändert nur `transform`.
        private struct Known {
            var id: String
            var page: String
            var data: HeftStroke
            var transform: CGAffineTransform
            var bounds: CGRect
            var drawn: CGAffineTransform
        }
        private var known: [UInt32: Known] = [:]
        /// Striche entladener Seiten (nicht mehr in der Zeichnung, `evictFarPages`). Holt Rückgängig oder
        /// Wiederholen einen davon zurück, gilt er wieder als bekannt – sonst landete er doppelt im Kern.
        private var parked: [UInt32: Known] = [:]
        private var evictTask: Task<Void, Never>?
        /// Seiten vor und hinter dem sichtbaren Bereich, deren Striche in der Zeichnung bleiben.
        private static let keepPages = 4
        /// Gelöschte Striche, damit „Rückgängig“ nach dem Radieren die Originaldaten wiederherstellt.
        private var removed: [UInt32: (page: String, data: HeftStroke)] = [:]
        /// Neue Stiftstriche, die erst nach dem Loslassen geschrieben werden (Formerkennung braucht das Halten).
        private var pending: [PKStroke] = []
        /// Noch nicht geschriebene Strich-Änderungen je Seite. Wie `scheduleSave` in heft.js der PWA: 350 ms
        /// nach der letzten Änderung *ein* Event je Seite (`heftCommitStrokes`) statt eines je Strich.
        private var batchAdd: [String: [HeftStroke]] = [:]
        private var batchRemove: [String: [String]] = [:]
        private var flushTask: Task<Void, Never>?
        private static let flushDelay: Duration = .milliseconds(350)
        /// Kern-Schreiben und -Lesen in fester Reihenfolge im Hintergrund: Der Stift wartet nie auf die
        /// Kern-Sperre, und eine geladene Seite enthält immer alles vorher Geschriebene.
        private let writer = DispatchQueue(label: "impala.heft.write", qos: .userInitiated)
        private var resignObserver: NSObjectProtocol?

        /// Heft geschlossen: Beobachter abmelden (sonst blieb je geöffnetem Heft einer zurück).
        func stopObserving() {
            if let o = resignObserver { NotificationCenter.default.removeObserver(o) }
            resignObserver = nil
        }

        /// Zuletzt übernommenes Werkzeug der Leiste.
        private var appliedTools: HeftToolSetting?

        /// Werkzeug, Nur-Stift und Lineal aus der Leiste übernehmen (nur bei Änderung).
        func apply(_ s: HeftToolSetting) {
            guard s != appliedTools, let canvas else { return }
            appliedTools = s
            canvas.tool = s.pkTool
            // Eigenes Lasso statt PencilKits: PencilKit zeichnet dann nichts.
            let lassoOn = s.tool == .lasso
            let textOn = s.tool == .text
            // Präziser Radierer: eigene Geste (HeftErase.swift); ganze Striche radiert PencilKit selbst.
            let precise = s.tool == .eraser && s.eraserMode != "stroke"
            canvas.drawingGestureRecognizer.isEnabled = !lassoOn && s.tool != .laser && !textOn && !precise
            eraser.radius = s.eraserSize
            eraser.mode = s.eraserMode
            eraser.active = precise
            textTap.isEnabled = textOn
            select.canvasTap.isEnabled = !textOn
            if !textOn { endInline() }
            if !lassoOn { clearLasso() }
            lasso.active = lassoOn
            laser.active = s.tool == .laser
            // Lasso/Laser: der Stift (und ein Finger, falls er zeichnen darf) gehört ihnen, Scrollen bleibt
            // beim Finger bzw. bei zwei Fingern – wie beim Schreiben.
            let pan = canvas.panGestureRecognizer
            if lassoOn || s.tool == .laser || textOn || precise {
                if panDefaults == nil { panDefaults = (pan.allowedTouchTypes, pan.minimumNumberOfTouches) }
                pan.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
                pan.minimumNumberOfTouches = s.onlyPen ? 1 : 2
            } else if let d = panDefaults {
                pan.allowedTouchTypes = d.types
                pan.minimumNumberOfTouches = d.min
                panDefaults = nil
            }
            canvas.drawingPolicy = s.onlyPen ? .pencilOnly : .anyInput
            canvas.isRulerActive = s.ruler
        }

        // MARK: Apple Pencil

        func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveTap tap: UIPencilInteraction.Tap) {
            HeftTools.shared.pencil(UIPencilInteraction.preferredTapAction)
        }

        func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveSqueeze squeeze: UIPencilInteraction.Squeeze) {
            guard squeeze.phase == .ended else { return }
            HeftTools.shared.pencil(UIPencilInteraction.preferredSqueezeAction)
        }

        // MARK: Rückgängig

        func undo() {
            canvas?.undoManager?.undo()
            refreshUndo()
        }

        func redo() {
            canvas?.undoManager?.redo()
            refreshUndo()
        }

        @objc func handleUndoTap(_ gesture: UITapGestureRecognizer) {
            guard gesture.state == .ended else { return }
            undo()
        }

        @objc func handleRedoTap(_ gesture: UITapGestureRecognizer) {
            guard gesture.state == .ended else { return }
            redo()
        }

        /// Knöpfe der Leiste nachführen; nach dem Lauf, weil PencilKit den Schritt erst danach abschließt.
        private func refreshUndo() {
            DispatchQueue.main.async { [weak self] in
                guard let self, let link = self.link else { return }
                let m = self.canvas?.undoManager
                if link.canUndo != (m?.canUndo ?? false) { link.canUndo = m?.canUndo ?? false }
                if link.canRedo != (m?.canRedo ?? false) { link.canRedo = m?.canRedo ?? false }
            }
        }

        /// Farbe des aktuellen Stifts bzw. Markers (für neue Textfelder), sonst Schwarz.
        var currentColor: String {
            (canvas?.tool as? PKInkingTool)?.color.cssHex ?? HeftPalette.colors[0].css
        }

        init(core: ImpalaCore, pageId: String, initialPageId: String?) {
            self.core = core
            self.pageId = pageId
            self.initialPageId = initialPageId
        }

        func attach(_ canvas: PKCanvasView) {
            self.canvas = canvas
            for v in [under, paperBox, inkBox] {
                v.isUserInteractionEnabled = false
                v.backgroundColor = .clear
            }
            under.addSubview(paperBox)
            under.addSubview(images)
            under.addSubview(inkBox)
            canvas.insertSubview(under, at: 0)
            canvas.addSubview(texts)
            canvas.addSubview(select)
            canvas.addSubview(lasso)
            canvas.addSubview(laser)
            canvas.addGestureRecognizer(laser.draw)
            canvas.addSubview(eraser)
            canvas.addGestureRecognizer(eraser.draw)
            eraser.onBegin = { [weak self] p in self?.eraseBegan(p) }
            eraser.onMove = { [weak self] p in self?.eraseMoved(p) }
            eraser.onEnd = { [weak self] in self?.eraseEnded() }
            textTap.addTarget(self, action: #selector(textTapped(_:)))
            textTap.isEnabled = false
            canvas.addGestureRecognizer(textTap)
            inline.onEnd = { [weak self] text in self?.finishInline(text) }
            canvas.panGestureRecognizer.require(toFail: lasso.pan)
            canvas.addGestureRecognizer(lasso.draw)
            canvas.addGestureRecognizer(lasso.tap)
            lasso.onLasso = { [weak self] polygon in self?.lassoSelect(polygon) }
            lasso.onBegin = { [weak self] in self?.lassoSnapshot() }
            lasso.onCommit = { [weak self] t in self?.lassoCommit(t) }
            lasso.onClear = { [weak self] in self?.clearLasso() }
            // Ziehen auf der Auswahl verschiebt sie; sonst scrollt die Fläche.
            canvas.panGestureRecognizer.require(toFail: select.pan)
            select.onSelect = { [weak self] item in self?.link?.selection = item }
            select.onPreview = { [weak self] item, frame in self?.preview(item, frame) }
            select.onCommit = { [weak self] item, frame in self?.commit(item, frame) }
            select.onEditText = { [weak self] id in self?.editText(id) }
            // Direkt auswählen: Fingertipp (Finger zeichnet nicht) bzw. Halten; der Stift zeichnet immer.
            select.drawingRecognizer = canvas.drawingGestureRecognizer
            select.fingerDraws = { [weak canvas] in
                guard let canvas else { return false }
                switch canvas.drawingPolicy {
                case .anyInput: return true
                case .pencilOnly: return false
                default: return !UIPencilInteraction.prefersPencilOnlyDrawing
                }
            }
            lasso.fingerDraws = select.fingerDraws
            laser.fingerDraws = select.fingerDraws
            eraser.fingerDraws = select.fingerDraws
            select.onHoldBegan = { [weak canvas] in
                // Ab- und wieder Anschalten bricht den angefangenen Strich bzw. das Scrollen dieses Fingers ab.
                guard let canvas else { return }
                for g in [canvas.drawingGestureRecognizer, canvas.panGestureRecognizer] {
                    g.isEnabled = false
                    g.isEnabled = true
                }
            }
            canvas.addGestureRecognizer(select.canvasTap)
            canvas.addGestureRecognizer(select.canvasHold)
            hold.cancelsTouchesInView = false
            hold.delaysTouchesBegan = false
            hold.delaysTouchesEnded = false
            hold.delegate = hold
            canvas.addGestureRecognizer(hold)
            // Wie `visibilitychange`/`pagehide` in heft.js: beim Verlassen der App sofort schreiben.
            resignObserver = NotificationCenter.default.addObserver(
                forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
            ) { [weak self] _ in MainActor.assumeIsolated { self?.flush() } }
            DispatchQueue.main.async { [weak canvas] in canvas?.becomeFirstResponder() }
        }

        // MARK: Seiten setzen, laden, neu laden

        /// Seitenliste und Revision aus SwiftUI. Neue Reihenfolge: alles neu anordnen; neue Revision
        /// (fremde Änderung, Papier, Import): geladene Seiten neu lesen.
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

        /// Seiten neu anordnen: Papier für alle Seiten, Striche und Ebenen der geladenen Seiten neu laden
        /// (ihre Lage hat sich verschoben). Ungeschriebenes geht vorher in die Schreib-Warteschlange; das
        /// Laden läuft dahinter und enthält es deshalb.
        private func relayout(_ ids: [String]) {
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
            parked.removeAll()
            eraseRun = nil
            evictTask?.cancel()
            removed.removeAll()
            pending.removeAll()
            objectPages = []
            objectPage.removeAll()
            for v in inks.values { v.removeFromSuperview() }
            inks.removeAll()
            applying = true
            canvas.drawing = PKDrawing()
            applying = false
            // Alte Schritte zeigten nach dem Umordnen auf falsche Stellen.
            canvas.undoManager?.removeAllActions()
            refreshUndo()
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
                    v.configure(size: sizeOf(id), paper: "blank")
                    paperBox.addSubview(v)
                    papers[id] = v
                }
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

        /// Geladene Seiten neu lesen (fremde Änderung, Bilder/Textfelder, Papier).
        func reload() {
            reloadLoaded()
        }

        /// Seiten in der Nähe sofort neu lesen; weiter entfernte gelten als veraltet und werden neu gelesen,
        /// sobald man wieder hinscrollt (sonst läse jede fremde Änderung alle je besuchten Seiten).
        private func reloadLoaded() {
            let near = visibleRange().map { Set(clamped($0.lowerBound - 2, $0.upperBound + 2)) } ?? []
            for id in loaded.keys where !near.contains(id) { loaded[id] = nil }
            load(order.filter { loaded[$0] != nil }, force: true)
        }

        /// Seiten im Hintergrund aus dem Kern lesen – hinter allem schon Geschriebenen – und anzeigen.
        private func load(_ ids: [String], force: Bool = false) {
            let need = ids.filter { (force || loaded[$0] == nil) && !loading.contains($0) }
            guard !need.isEmpty else { return }
            flush()
            loading.formUnion(need)
            let (core, pageId) = (core, pageId)
            let origins = Dictionary(uniqueKeysWithValues: need.map { ($0, origin(of: $0)) })
            writer.async {
                let datas = need.compactMap { hid in attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: hid) }) }
                // PencilKit-Striche gleich hier bauen: Bei vollen Seiten kostete das auf dem Hauptthread
                // beim Öffnen rund 200 ms. Gilt nur, solange die Seite noch an derselben Stelle liegt.
                let built = datas.map { d in Built(origin: origins[d.id] ?? .zero, strokes: Self.build(d, at: origins[d.id] ?? .zero)) }
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    let done = Profiler.shared.begin("heft.load")
                    defer { done() }
                    self.loading.subtract(need)
                    self.apply(datas, built: Dictionary(uniqueKeysWithValues: zip(datas.map(\.id), built)))
                }
            }
        }

        /// Im Hintergrund vorbereitete (durchsichtige) PencilKit-Striche einer Seite, nach Seed.
        private struct Built {
            let origin: CGPoint
            let strokes: [UInt32: PKStroke]
        }

        nonisolated private static func build(_ d: HeftPageData, at o: CGPoint) -> [UInt32: PKStroke] {
            var out: [UInt32: PKStroke] = [:]
            out.reserveCapacity(d.strokes.count)
            for s in d.strokes {
                let seed = HeftInk.seed(s.id)
                if let pk = HeftInk.pkStroke(s, seed: seed, hidden: true, offset: o) { out[seed] = pk }
            }
            return out
        }

        /// Gelesene Seiten anzeigen: ihre Striche in der Zeichnung ersetzen (Unverändertes bleibt, damit
        /// PencilKit nicht alles neu zeichnet), Papier, Bilder, Textfelder und sichtbare Striche nachziehen.
        private func apply(_ datas: [HeftPageData], built: [String: Built] = [:]) {
            guard let canvas else { return }
            flushErase()
            let fresh = datas.filter { slot[$0.id] != nil }
            guard !fresh.isEmpty else { return }
            let pages = Set(fresh.map(\.id))
            for d in fresh { loaded[d.id] = d }
            fresh.forEach(learnHeight)
            // Die Seite kommt frisch aus dem Kern; gemerkte Stände ihrer Striche gelten nicht mehr.
            parked = parked.filter { !pages.contains($0.value.page) }
            let current = canvas.drawing.strokes
            let old = known
            var out: [PKStroke] = []
            out.reserveCapacity(current.count)
            var reusable: [UInt32: PKStroke] = [:]
            var freshInk: [String: [(id: String, pk: PKStroke)]] = [:]
            for pk in current {
                guard let k = old[pk.randomSeed], pages.contains(k.page) else {
                    out.append(pk)
                    continue
                }
                if HeftInk.isHidden(pk) {
                    if pk.transform == .identity { reusable[pk.randomSeed] = pk }
                } else {
                    freshInk[k.page, default: []].append((id: k.id, pk: pk))
                }
                known[pk.randomSeed] = nil
            }
            for d in fresh {
                let o = origin(of: d.id)
                let ready = built[d.id].flatMap { $0.origin == o ? $0.strokes : nil } ?? [:]
                var ids = Set<String>()
                for s in d.strokes {
                    ids.insert(s.id)
                    let seed = HeftInk.seed(s.id)
                    if let k = old[seed], k.page == d.id, k.data == s, k.transform == .identity, let pk = reusable[seed] {
                        out.append(pk)
                        known[seed] = k
                        continue
                    }
                    guard let pk = ready[seed] ?? HeftInk.pkStroke(s, seed: seed, hidden: true, offset: o) else { continue }
                    out.append(pk)
                    known[seed] = Known(id: s.id, page: d.id, data: s, transform: .identity, bounds: pk.renderBounds, drawn: .identity)
                }
                // Frische Striche dieser Sitzung, die der gelesene Stand nicht enthält, bleiben stehen.
                for f in freshInk[d.id] ?? [] where !ids.contains(f.id) {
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
        }

        // MARK: Sichtbarer Bereich

        /// Erste und letzte (teilweise) sichtbare Seite.
        private func visibleRange() -> ClosedRange<Int>? {
            guard let canvas, !order.isEmpty, canvas.bounds.height > 0 else { return nil }
            let z = max(canvas.zoomScale, 0.01)
            let top = canvas.contentOffset.y / z
            let bottom = (canvas.contentOffset.y + canvas.bounds.height) / z
            guard tops.count == order.count else { return nil }
            let a = index(at: top), b = index(at: bottom)
            return min(a, b)...max(a, b)
        }

        private func clamped(_ lo: Int, _ hi: Int) -> [String] {
            let a = max(lo, 0), b = min(hi, order.count - 1)
            guard a <= b else { return [] }
            return Array(order[a...b])
        }

        /// Nach Scrollen und Zoomen: Seiten in der Nähe laden, sichtbare Striche nur für die nahen Seiten
        /// halten (Bitmaps kosten Speicher), aktuelle Seite melden.
        private func windowChanged() {
            guard let r = visibleRange() else { return }
            load(clamped(r.lowerBound - 2, r.upperBound + 2))
            if syncInkViews(r) { updateInk() }
            refreshObjects(force: false)
            viewportChanged()
            reportCurrent()
            scheduleEvict()
        }

        /// Entladen erst, wenn Scrollen und Zoomen kurz ruhen (das Ersetzen der Zeichnung kostet Zeit).
        private func scheduleEvict() {
            evictTask?.cancel()
            evictTask = Task { [weak self] in
                try? await Task.sleep(for: .milliseconds(800))
                guard !Task.isCancelled else { return }
                self?.evictFarPages()
            }
        }

        /// Wie Android (nur Seiten in der Nähe): Striche weit entfernter Seiten aus der PencilKit-Zeichnung
        /// nehmen. Sonst wächst sie mit jeder besuchten Seite, und jeder neue Strich vergleicht alle (`sync`).
        /// Der Kern behält alles; beim Hinscrollen liest `load` die Seite neu (hinter offenen Schreibvorgängen).
        private func evictFarPages() {
            guard let canvas, let r = visibleRange(), !applying else { return }
            // Nicht mitten in einem Strich oder vor dem Schreiben wartender Stiftstriche.
            let drawing = canvas.drawingGestureRecognizer.state
            if !pending.isEmpty || eraseRun != nil || drawing == .began || drawing == .changed {
                scheduleEvict()
                return
            }
            let keep = Set(clamped(r.lowerBound - Self.keepPages, r.upperBound + Self.keepPages))
            for id in loaded.keys where !keep.contains(id) { loaded[id] = nil }
            let far = Set(known.filter { !keep.contains($0.value.page) }.keys)
            guard !far.isEmpty else { return }
            let done = Profiler.shared.begin("heft.evict")
            defer { done() }
            for seed in far { parked[seed] = known.removeValue(forKey: seed) }
            if !lassoSeeds.isDisjoint(with: far) { clearLasso() }
            let strokes = canvas.drawing.strokes.filter { !far.contains($0.randomSeed) }
            applying = true
            canvas.drawing = PKDrawing(strokes: strokes)
            applying = false
        }

        /// Sichtbare Striche: Ebene anlegen für sichtbar ± 1 (geladene Seiten), entfernen erst außerhalb ± 2.
        /// Gibt zurück, ob eine Ebene hinzugekommen ist.
        private func syncInkViews(_ r: ClosedRange<Int>) -> Bool {
            let keep = Set(clamped(r.lowerBound - 2, r.upperBound + 2))
            var added = false
            for id in clamped(r.lowerBound - 1, r.upperBound + 1) where inks[id] == nil && loaded[id] != nil {
                let v = HeftInkView()
                v.origin = origin(of: id)
                v.configure(size: sizeOf(id))
                v.follow(zoom: canvas?.zoomScale ?? 1)
                inkBox.addSubview(v)
                inks[id] = v
                added = true
            }
            for (id, v) in inks where !keep.contains(id) {
                v.removeFromSuperview()
                inks[id] = nil
            }
            return added
        }

        private func reportCurrent() {
            guard let canvas, !order.isEmpty else { return }
            let z = max(canvas.zoomScale, 0.01)
            let center = CGPoint(x: 0, y: (canvas.contentOffset.y + canvas.bounds.height / 2) / z)
            guard let id = pageAt(center), id != currentPage else { return }
            currentPage = id
            onCurrentPage?(id)
        }

        /// Bilder, Textfelder und Auswahl der geladenen Seiten in der Nähe zeigen.
        private func refreshObjects(force: Bool) {
            guard let r = visibleRange() else { return }
            let ids = clamped(r.lowerBound - 2, r.upperBound + 2).filter { loaded[$0] != nil }
            guard force || ids != objectPages else { return }
            objectPages = ids
            let placed = ids.compactMap { id in loaded[id].map { HeftPlaced(origin: origin(of: id), data: $0) } }
            objectPage.removeAll()
            for p in placed {
                for im in p.data.images { objectPage[im.id] = p.data.id }
                for t in p.data.texts { objectPage[t.id] = p.data.id }
            }
            showImages(placed)
            texts.configure(size: contentSize, pages: placed) { _ in nil }
            select.configure(size: contentSize, pages: placed)
            if link?.selection != select.selected {
                let kept = select.selected
                DispatchQueue.main.async { [weak self] in self?.link?.selection = kept }
            }
            layoutPage()
        }

        /// Bilder zeigen. Schon dekodierte sofort; fehlende werden im Hintergrund dekodiert und danach
        /// ergänzt – vorher hielt das Dekodieren großer Scans/PDF-Seiten den Hauptthread an.
        private func showImages(_ placed: [HeftPlaced]) {
            imageLoad?.cancel()
            imageLoad = nil
            let scale = canvas?.traitCollection.displayScale ?? 2
            let size = contentSize
            let pixels = { (im: HeftImage) in min(4096, Int(max(im.w, im.h) * scale * 2)) }
            images.configure(size: size, pages: placed) { im in HeftImages.cached(im, maxPixels: pixels(im)) }
            var missing: [(page: String, image: HeftImage)] = []
            for p in placed {
                for im in p.data.images where HeftImages.cached(im, maxPixels: pixels(im)) == nil {
                    missing.append((page: p.data.id, image: im))
                }
            }
            guard !missing.isEmpty else { return }
            let (core, pageId) = (core, pageId)
            imageLoad = Task { [weak self] in
                for m in missing {
                    _ = await HeftImages.load(core: core, pageId: pageId, heftPageId: m.page, image: m.image, maxPixels: pixels(m.image))
                    if Task.isCancelled { return }
                }
                guard let self, !Task.isCancelled else { return }
                self.images.configure(size: size, pages: placed) { im in HeftImages.cached(im, maxPixels: pixels(im)) }
                self.layoutPage()
            }
        }

        /// Sichtbare Striche nachziehen: gespeicherte (in PencilKit durchsichtige) Striche je Seite in
        /// Zeichenreihenfolge, mit ihren Kerndaten und der Lage seit dem Laden (Lasso-Verschieben).
        /// `only`: nur diese Seiten abgleichen (nil = alle). Jede Seite vergleicht alle ihre Striche – bei
        /// Radierer und Lasso genügt die eine Seite, um die es geht.
        private func updateInk(hiding hidden: Set<UInt32> = [], only pages: Set<String>? = nil) {
            guard let canvas, !inks.isEmpty else { return }
            var lists: [String: [(data: HeftStroke, transform: CGAffineTransform)]] = [:]
            for stroke in canvas.drawing.strokes where !hidden.contains(stroke.randomSeed) {
                guard let k = known[stroke.randomSeed], inks[k.page] != nil, pages?.contains(k.page) ?? true,
                      HeftInk.isHidden(stroke) else { continue }
                let t: CGAffineTransform = k.drawn == stroke.transform ? .identity : k.drawn.inverted().concatenating(stroke.transform)
                lists[k.page, default: []].append((data: k.data, transform: t))
            }
            // Laufende Radier-Geste: ihre Seite zeigt den Stand der Geste (die Zeichnung zieht erst am Ende nach).
            if let run = eraseRun, pages?.contains(run.page) ?? true { lists[run.page] = run.inkList() }
            for (id, v) in inks where pages?.contains(id) ?? true { v.update(lists[id] ?? []) }
        }

        /// Sichtbaren Ausschnitt an die Seiten melden (scharfe Detail-Bitmap beim Zoomen).
        private func viewportChanged() {
            guard let canvas else { return }
            let z = max(canvas.zoomScale, 0.01)
            let visible = CGRect(x: canvas.contentOffset.x / z, y: canvas.contentOffset.y / z,
                                 width: canvas.bounds.width / z, height: canvas.bounds.height / z)
            let scale = canvas.traitCollection.displayScale
            for (id, v) in inks {
                let o = origin(of: id)
                v.viewportChanged(visible: visible.offsetBy(dx: -o.x, dy: -o.y), displayScale: scale)
            }
        }

        // MARK: Zoom und Scrollen

        /// Nach jedem Layout des Canvas (auch bei jedem Scroll-Bild): einmal einpassen, bei neuer Breite zentrieren.
        func layoutChanged() {
            guard let canvas, canvas.bounds.width > 0 else { return }
            let widthChanged = canvas.bounds.width != lastWidth
            if widthChanged {
                lastWidth = canvas.bounds.width
                // Zoomgrenzen wie `ZOOM_MIN`/`ZOOM_MAX` der PWA: 0,4× bis 6× der Passbreite.
                let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
                if fit > 0 {
                    canvas.minimumZoomScale = fit * 0.4
                    canvas.maximumZoomScale = fit * 6
                }
            }
            fitWidth()
            if widthChanged {
                layoutPage()
                windowChanged()
            }
        }

        /// Beim ersten Anzeigen die Seitenbreite einpassen (mit Rand wie die Arbeitsfläche der PWA) und die
        /// Startseite zeigen.
        private func fitWidth() {
            guard !fitted, let canvas, canvas.bounds.width > 0, !order.isEmpty else { return }
            fitted = true
            let scale = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
            canvas.setZoomScale(scale, animated: false)
            canvas.contentSize = CGSize(width: contentSize.width * scale, height: contentSize.height * scale)
            layoutPage()
            if let target = pendingScroll, slot[target.id] != nil {
                pendingScroll = nil
                scroll(to: target.id, animated: false)
            } else if restoreView() {
                // Zuletzt gesehene Ansicht (Seite + Ausschnitt + Zoom) steht wieder.
            } else if let id = initialPageId, slot[id] != nil, slot[id] != 0 {
                scroll(to: id, animated: false)
            } else {
                canvas.contentOffset = CGPoint(x: -canvas.contentInset.left, y: -canvas.contentInset.top)
            }
            initialPageId = nil
            windowChanged()
        }

        /// Zu einer Seite springen (Blättern ‹ ›, Seitenübersicht, neue Seite): Seite mittig wie `go()` der PWA.
        func scroll(to id: String, animated: Bool) {
            guard let canvas, let i = slot[id], canvas.bounds.height > 0 else {
                pendingScroll = (id: id, animated: animated)
                return
            }
            let z = canvas.zoomScale
            let o = origin(i)
            let y = (o.y + pageHeight(id) / 2) * z - canvas.bounds.height / 2
            let minY = -canvas.contentInset.top
            let maxY = max(minY, canvas.contentSize.height + canvas.contentInset.bottom - canvas.bounds.height)
            currentPage = id
            canvas.setContentOffset(CGPoint(x: canvas.contentOffset.x, y: min(max(y, minY), maxY)), animated: animated)
        }

        /// Ansicht merken wie `anchor()`/`rememberView` der PWA: Seite unter der Bildmitte, Mittelpunkt als
        /// Bruchteil der Seite und Zoom relativ zur Passbreite – unabhängig von Fenstergröße und Seitenleiste.
        func rememberView() {
            guard fitted, let canvas, canvas.bounds.width > 0, !order.isEmpty, tops.count == order.count else { return }
            let z = max(canvas.zoomScale, 0.01)
            let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
            guard fit > 0 else { return }
            let cx = (canvas.contentOffset.x + canvas.bounds.width / 2) / z
            let cy = (canvas.contentOffset.y + canvas.bounds.height / 2) / z
            let i = index(at: cy)
            let o = origin(i)
            let r = { (v: CGFloat) in (Double(v) * 1e4).rounded() / 1e4 }
            let anchor = [Double(i), r((cx - o.x) / Self.pageSize.width), r((cy - o.y) / pageHeight(order[i])), r(z / fit)]
            if HeftLastPage.view[pageId] != anchor { HeftLastPage.view[pageId] = anchor }
        }

        /// Gemerkte Ansicht wiederherstellen (`restoreAnchor` der PWA), nur wenn sie zur Startseite passt.
        private func restoreView() -> Bool {
            guard let canvas, canvas.bounds.width > 0, canvas.bounds.height > 0,
                  let a = HeftLastPage.view[pageId], a.count == 4, a.allSatisfy(\.isFinite),
                  a[0] >= 0, Int(a[0]) < order.count, tops.count == order.count else { return false }
            let i = Int(a[0]), id = order[i]
            guard id == (initialPageId ?? order[0]) else { return false }
            let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
            let z = min(max(CGFloat(a[3]) * fit, canvas.minimumZoomScale), canvas.maximumZoomScale)
            canvas.setZoomScale(z, animated: false)
            canvas.contentSize = CGSize(width: contentSize.width * z, height: contentSize.height * z)
            layoutPage()
            let o = origin(i), inset = canvas.contentInset
            let x = (o.x + CGFloat(a[1]) * Self.pageSize.width) * z - canvas.bounds.width / 2
            let y = (o.y + CGFloat(a[2]) * pageHeight(id)) * z - canvas.bounds.height / 2
            let minX = -inset.left, maxX = max(minX, canvas.contentSize.width + inset.right - canvas.bounds.width)
            let minY = -inset.top, maxY = max(minY, canvas.contentSize.height + inset.bottom - canvas.bounds.height)
            currentPage = id
            canvas.contentOffset = CGPoint(x: min(max(x, minX), maxX), y: min(max(y, minY), maxY))
            return true
        }

        /// Doppeltipp wie `heft-viewport.js`: ab 1,9× zurück auf Passbreite, sonst auf mindestens 2,2×
        /// (bzw. 1,8× des jetzigen Zooms); der getippte Punkt bleibt dabei unter dem Finger. Die Faktoren
        /// gelten wie in der PWA relativ zur Passbreite (dort `view.k = 1`).
        @objc func handleDoubleTap(_ gesture: UITapGestureRecognizer) {
            guard let canvas, canvas.bounds.width > 0, canvas.bounds.height > 0 else { return }
            let fit = (canvas.bounds.width - 2 * Self.gutter) / Self.pageSize.width
            guard fit > 0 else { return }
            let k = canvas.zoomScale / fit
            let target = k >= 1.9 ? fit : min(canvas.maximumZoomScale, fit * max(2.2, k * 1.8))
            zoomer.zoom(canvas, to: target, at: gesture.location(in: canvas), contentSize: contentSize)
        }

        /// Eigenes Schieben oder Zoomen bricht den Doppeltipp-Zoom ab.
        func scrollViewWillBeginDragging(_ scrollView: UIScrollView) { zoomer.stop() }
        func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) {
            if !zoomer.stepping { zoomer.stop() }
        }

        /// Ebenen mitzoomen und die Seiten mittig halten, solange sie schmaler als der Canvas sind.
        private func layoutPage() {
            guard let canvas else { return }
            let z = canvas.zoomScale
            for v in papers.values { v.follow(zoom: z) }
            for v in inks.values { v.follow(zoom: z) }
            images.follow(zoom: z)
            texts.follow(zoom: z)
            select.follow(zoom: z)
            lasso.follow(zoom: z)
            laser.follow(zoom: z)
            eraser.follow(zoom: z)
            if inlineEdit != nil { inline.follow(zoom: z) }
            let w = Self.pageSize.width * z
            let side = max(Self.gutter, (canvas.bounds.width - w) / 2)
            let inset = UIEdgeInsets(top: Self.topInset, left: side, bottom: Self.gutter + 80, right: side)
            if canvas.contentInset != inset { canvas.contentInset = inset }
        }

        func scrollViewDidZoom(_ scrollView: UIScrollView) {
            layoutPage()
            windowChanged()
        }

        func scrollViewDidScroll(_ scrollView: UIScrollView) { windowChanged() }

        /// Hochziehen am Ende: neue Seite (`bindPullToAdd` in heft.js, ab 70 px).
        func scrollViewDidEndDragging(_ scrollView: UIScrollView, willDecelerate decelerate: Bool) {
            let inset = scrollView.contentInset
            let maxY = max(-inset.top, scrollView.contentSize.height + inset.bottom - scrollView.bounds.height)
            if scrollView.contentOffset.y - maxY > 70, !order.isEmpty { onPullAdd?() }
            if !decelerate { rememberView() }
        }

        func scrollViewDidEndDecelerating(_ scrollView: UIScrollView) { rememberView() }
        func scrollViewDidEndZooming(_ scrollView: UIScrollView, with view: UIView?, atScale scale: CGFloat) { rememberView() }

        // MARK: Abgleich Zeichnung → Kern

        /// Ein neuer Strich hebt die Auswahl auf (wie ein Stiftstrich in der PWA).
        func canvasViewDidBeginUsingTool(_ canvas: PKCanvasView) {
            clearSelection()
            LearningTracker.shared.poke() // Stiftstriche sind Eingabe (kein SwiftUI-Tap)
        }

        func canvasViewDrawingDidChange(_ canvas: PKCanvasView) {
            // Änderung mitten in einer Radier-Geste (z. B. Rückgängig per Fingertipp): erst die zurückgehaltenen
            // Radier-Schritte in die Zeichnung, damit der Abgleich den richtigen Stand vergleicht.
            if !applying { flushErase() }
            // Radierer, Lasso, Rückgängig: die sichtbaren Striche folgen der Zeichnung (nach dem Abgleich,
            // damit neu geschriebene Striche schon ihre Kerndaten haben). PERF: Ein neuer Stiftstrich ändert keine
            // gespeicherte Tinte (PencilKit zeigt ihn selbst) – dann kein Abgleich aller Seiten.
            if applying || sync(canvas) { updateInk() }
            refreshUndo()
            // Rückgängig, fremde Änderung: Auswahlrahmen folgt den verbliebenen Strichen.
            if !lassoSeeds.isEmpty { refreshLasso() }
        }

        /// Vergleicht die Zeichnung mit dem letzten Stand und schreibt die Unterschiede in den Kern.
        /// Rückgabe: Hat sich gespeicherte (von `HeftInkView` gezeigte) Tinte geändert?
        @discardableResult
        private func sync(_ canvas: PKCanvasView) -> Bool {
            let done = Profiler.shared.begin("heft.drawing-diff")
            defer { done() }
            let strokes = canvas.drawing.strokes
            var inkChanged = false
            var seen = Set<UInt32>()
            var moves: [String: (page: String, dx: Double, dy: Double, ids: [String])] = [:]
            var toRemove: [(page: String, id: String)] = []

            for stroke in strokes {
                let seed = stroke.randomSeed
                seen.insert(seed)
                // Rückgängig/Wiederholen holt einen Strich einer entladenen Seite zurück: wieder bekannt; eine
                // Lageänderung (z. B. Lasso-Verschieben zurückgenommen) erkennt der Vergleich darunter.
                if known[seed] == nil, let k = parked.removeValue(forKey: seed) { known[seed] = k; inkChanged = true }
                if var k = known[seed] {
                    // Unverändert, verschoben (Lasso) oder anders geändert → neu schreiben. Ohne Maske
                    // (Pixel-Radierer) und mit gleicher Lage ist der Strich unverändert – `renderBounds` für
                    // jeden Strich nach jedem neuen Strich kostete bei vollen Seiten spürbar Zeit.
                    let t = stroke.transform
                    if t == k.transform && stroke.mask == nil { continue }
                    let bounds = stroke.renderBounds
                    if t == k.transform && bounds == k.bounds { continue }
                    inkChanged = true
                    let rel = k.transform.inverted().concatenating(t)
                    let shifted = k.bounds.offsetBy(dx: bounds.minX - k.bounds.minX, dy: bounds.minY - k.bounds.minY)
                    if t != k.transform, rel.a == 1, rel.b == 0, rel.c == 0, rel.d == 1, shifted.size == bounds.size {
                        let key = "\(k.page)|\(rel.tx)|\(rel.ty)"
                        moves[key, default: (page: k.page, dx: Double(rel.tx), dy: Double(rel.ty), ids: [])].ids.append(k.id)
                        k.transform = t
                        k.bounds = bounds
                        known[seed] = k
                    } else {
                        toRemove.append((page: k.page, id: k.id))
                        known[seed] = nil
                        addStroke(stroke, original: (page: k.page, data: k.data))
                    }
                } else if let original = removed.removeValue(forKey: seed) {
                    inkChanged = true
                    addStroke(stroke, original: original)
                } else if pending.contains(where: { $0.randomSeed == seed }) {
                    continue
                } else if stroke.ink.inkType == .pen {
                    pending.append(stroke)
                } else {
                    if HeftInk.isHidden(stroke) { inkChanged = true }
                    addStroke(stroke, original: nil)
                }
            }
            for (seed, k) in known where !seen.contains(seed) {
                toRemove.append((page: k.page, id: k.id))
                removed[seed] = (page: k.page, data: k.data)
                known[seed] = nil
            }
            if !toRemove.isEmpty { removeStrokes(toRemove) }
            if !moves.isEmpty {
                // Verschieben braucht die Striche im Kern: erst das Gesammelte, dann die Verschiebung.
                flush()
                for move in moves.values {
                    write { core, pageId in
                        _ = attempt("heftMoveStrokes", { try core.heftMoveStrokes(pageId: pageId, heftPageId: move.page, ids: move.ids, dx: move.dx, dy: move.dy) })
                    }
                }
                for page in Set(moves.values.map { $0.page }) { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
            }
            // Erst nach dem Loslassen entscheiden, ob der Stift am Ende gehalten wurde (`HoldWatcher`).
            if !pending.isEmpty {
                DispatchQueue.main.async { [weak self] in self?.commitPending() }
            }
            return inkChanged || !toRemove.isEmpty || !moves.isEmpty
        }

        /// Wartende Stiftstriche schreiben; wurde ein einzelner Strich am Ende gehalten und erkennt der Kern
        /// darin eine Form (`heftFitShape`), wird er durch die Form ersetzt (`heftAddShape`, wie PWA/Android).
        private func commitPending() {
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

        /// Seite, auf der ein Strich beginnt.
        private func pageOf(_ stroke: PKStroke) -> String? {
            guard let first = stroke.path.first else { return nil }
            return pageAt(first.location.applying(stroke.transform))
        }

        private func replaceWithShape(_ stroke: PKStroke, in canvas: PKCanvasView) -> Bool {
            guard let page = pageOf(stroke) else { return false }
            let o = origin(of: page)
            let c = HeftInk.coreStroke(stroke, toolWidth: (canvas.tool as? PKInkingTool)?.width ?? HeftPalette.size, offset: o)
            guard let shape = heftFitShape(points: c.points),
                  let edit = attempt("heftAddShape", { try core.heftAddShape(pageId: pageId, heftPageId: page, color: c.color, size: c.size, shape: shape) }),
                  let id = edit.ids.first
            else { return false }
            let data = HeftStroke(id: id, tool: "shape", color: c.color, size: c.size, points: [], shape: shape)
            let seed = HeftInk.seed(id)
            guard let pk = HeftInk.pkStroke(data, seed: seed, hidden: true, offset: o) else { return false }
            // Erst merken, dann tauschen: so bleibt der Abgleich richtig, egal wann PencilKit die Änderung meldet.
            known[seed] = Known(id: id, page: page, data: data, transform: .identity, bounds: pk.renderBounds, drawn: .identity)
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

        // MARK: Präziser Radierer (HeftErase.swift)

        /// Laufende Radier-Geste: Seite, Kern-Radierer, Zeichnung davor (Rückgängig) und Strich-ID → Seed.
        /// PERF: Die PencilKit-Zeichnung neu zu setzen kostet bei vollen Seiten viel; je Bewegung zeichnet
        /// deshalb nur `HeftInkView` die eine Seite (ausschnittsweise) neu, die Zeichnung zieht am Ende einmal
        /// nach (`gone`/`added`). Nur wenn ein frischer, von PencilKit selbst gezeigter Strich getroffen wird,
        /// sofort – sonst bliebe er bis zum Absetzen stehen.
        private struct EraseRun {
            let page: String
            let origin: CGPoint
            let gesture: HeftEraseGesture
            let before: PKDrawing
            var seeds: [String: UInt32]
            var originals: Set<String>
            var changed = false
            /// Gespeicherte Tinte der Seite in Zeichenreihenfolge, wie `updateInk` sie liefert.
            var order: [UInt32] = []
            var ink: [UInt32: (data: HeftStroke, transform: CGAffineTransform)] = [:]
            /// Frische (sichtbare) Striche der Seite.
            var visible: Set<UInt32> = []
            /// Noch nicht in die Zeichnung übernommen: entfernte Seeds und neue Reste.
            var gone: Set<UInt32> = []
            var added: [PKStroke] = []

            func inkList() -> [(data: HeftStroke, transform: CGAffineTransform)] { order.compactMap { ink[$0] } }
        }
        private var eraseRun: EraseRun?

        /// Der Kern bekommt die Striche der Seite, wie sie gerade liegen (Daten plus Lasso-Verschiebung).
        private func eraseBegan(_ p: CGPoint) {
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
            eraseRun = EraseRun(page: page, origin: origin(of: page), gesture: gesture, before: canvas.drawing,
                                seeds: seeds, originals: Set(seeds.keys), order: order, ink: ink, visible: visible)
            eraseMoved(p)
        }

        /// Getroffene Striche in der Zeichnung gegen ihre Reste tauschen (wie `replaceWithShape`).
        private func eraseMoved(_ p: CGPoint) {
            guard var run = eraseRun else { return }
            let changes = run.gesture.eraseAt(x: Double(p.x - run.origin.x), y: Double(p.y - run.origin.y))
            guard !changes.isEmpty else { return }
            var gone = Set<UInt32>()
            var added: [PKStroke] = []
            var now = false
            for c in changes {
                guard let seed = run.seeds.removeValue(forKey: c.id) else { continue }
                gone.insert(seed)
                if run.visible.contains(seed) { now = true }
                // Originale merkt sich der Abgleich wie gelöschte Striche: Rückgängig holt sie zurück.
                if let k = known.removeValue(forKey: seed), run.originals.contains(c.id) { removed[seed] = (page: k.page, data: k.data) }
                for piece in c.pieces {
                    let s = HeftInk.seed(piece.id)
                    guard let pk = HeftInk.pkStroke(piece, seed: s, hidden: true, offset: run.origin) else { continue }
                    known[s] = Known(id: piece.id, page: run.page, data: piece, transform: .identity, bounds: pk.renderBounds, drawn: .identity)
                    run.seeds[piece.id] = s
                    run.ink[s] = (data: piece, transform: .identity)
                    run.order.append(s)
                    added.append(pk)
                }
            }
            run.changed = true
            run.order.removeAll { gone.contains($0) }
            for seed in gone { run.ink[seed] = nil }
            // Ein Rest, der noch gar nicht in der Zeichnung steht, fällt einfach aus der Sammlung.
            let unwritten = Set(run.added.map(\.randomSeed))
            run.added.removeAll { gone.contains($0.randomSeed) }
            run.gone.formUnion(gone.subtracting(unwritten))
            run.added += added
            eraseRun = run
            if now { flushErase() }
            updateInk(only: [run.page])
        }

        /// Zurückgehaltene Radier-Schritte in die PencilKit-Zeichnung übernehmen (ein Neusetzen).
        private func flushErase() {
            guard let canvas, var run = eraseRun, !run.gone.isEmpty || !run.added.isEmpty else { return }
            let (gone, added) = (run.gone, run.added)
            run.gone = []
            run.added = []
            eraseRun = run
            applying = true
            canvas.drawing = PKDrawing(strokes: canvas.drawing.strokes.filter { !gone.contains($0.randomSeed) } + added)
            applying = false
        }

        /// Ende der Geste: Netto-Änderung als ein Schreibvorgang, ein Rückgängig-Schritt.
        private func eraseEnded() {
            flushErase()
            guard let run = eraseRun else { return }
            eraseRun = nil
            guard run.changed, let canvas else { return }
            updateInk(only: [run.page])
            let net = run.gesture.net()
            if !net.removed.isEmpty { removeStrokes(net.removed.map { (page: run.page, id: $0) }) }
            if !net.added.isEmpty {
                batchAdd[run.page, default: []] += net.added
                scheduleFlush()
            }
            let old = run.before
            canvas.undoManager?.registerUndo(withTarget: self) { me in me.setDrawing(old) }
            refreshUndo()
            HeftOcr.schedule(core: core, pageId: pageId, heftPageId: run.page)
        }

        // MARK: Lasso (HeftLasso.swift)

        /// Striche, Bilder und Textfelder, die überwiegend im Lasso liegen, auswählen.
        private func lassoSelect(_ polygon: [CGPoint]) {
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

        /// Seiten der ausgewählten Striche (Lasso-Vorschau blendet nur dort Tinte aus).
        private func lassoPages() -> Set<String> { Set(lassoSeeds.compactMap { known[$0]?.page }) }

        private func lassoStrokes() -> [PKStroke] {
            guard let canvas, !lassoSeeds.isEmpty else { return [] }
            return canvas.drawing.strokes.filter { lassoSeeds.contains($0.randomSeed) }
        }

        /// Rahmen um die ausgewählten Striche, Bilder und Textfelder zeigen und die Leiste nachführen.
        private func refreshLasso() {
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

        /// Sichtbare Tinte der Auswahl als Bild (Vorschau beim Ziehen); die Originale werden so lange ausgeblendet.
        private func lassoSnapshot() -> UIImage? {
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

        /// Verschieben/Skalieren/Drehen übernehmen: Striche über die Zeichnung, Bilder/Textfelder über den Kern.
        private func lassoCommit(_ t: CGAffineTransform) {
            guard let canvas else { return }
            guard !t.isIdentity else {
                updateInk(only: lassoPages())
                refreshLasso()
                return
            }
            if !lassoSeeds.isEmpty {
                var all = canvas.drawing.strokes
                for i in all.indices where lassoSeeds.contains(all[i].randomSeed) {
                    all[i].transform = all[i].transform.concatenating(t)
                }
                setDrawing(PKDrawing(strokes: all))
            }
            if !lassoImageIds.isEmpty || !lassoTextIds.isEmpty {
                let s = hypot(t.a, t.b)
                let changedPages = Set(lassoImageIds.map(\.page) + lassoTextIds.map(\.page))
                for item in lassoImageIds {
                    guard let im = loaded[item.page]?.images.first(where: { $0.id == item.id }) else { continue }
                    let o = origin(of: item.page)
                    let center = CGPoint(x: o.x + im.x + im.w / 2, y: o.y + im.y + im.h / 2).applying(t)
                    let nw = max(24.0, im.w * Double(s))
                    let nh = max(24.0, im.h * Double(s))
                    _ = attempt("heftSetImageFrame", {
                        try core.heftSetImageFrame(pageId: pageId, heftPageId: item.page, imageId: im.id,
                                                   x: Double(center.x - o.x) - nw / 2, y: Double(center.y - o.y) - nh / 2, w: nw, h: nh)
                    })
                }
                for item in lassoTextIds {
                    guard var tb = loaded[item.page]?.texts.first(where: { $0.id == item.id }) else { continue }
                    let o = origin(of: item.page)
                    let w = tb.w ?? 200, h = tb.h ?? 36
                    let center = CGPoint(x: o.x + tb.x + w / 2, y: o.y + tb.y + h / 2).applying(t)
                    let nw = max(60.0, w * Double(s))
                    let nh = max(20.0, h * Double(s))
                    tb.x = Double(center.x - o.x) - nw / 2
                    tb.y = Double(center.y - o.y) - nh / 2
                    tb.w = nw
                    if tb.h != nil { tb.h = nh }
                    if abs(s - 1) > 0.001, let sz = tb.size { tb.size = min(96, max(10, sz * Double(s))) }
                    _ = attempt("heftSetText", { try core.heftSetText(pageId: pageId, heftPageId: item.page, text: tb) })
                }
                for p in changedPages { if let d = try? core.heftPage(pageId: pageId, heftPageId: p) { loaded[p] = d } }
                refreshObjects(force: true)
            }
            refreshLasso()
        }

        /// Zeichnung setzen wie eine Änderung mit dem Stift: Abgleich schreibt in den Kern, Rückgängig stellt her.
        private func setDrawing(_ drawing: PKDrawing) {
            guard let canvas else { return }
            let old = canvas.drawing
            canvas.undoManager?.registerUndo(withTarget: self) { me in me.setDrawing(old) }
            canvas.drawing = drawing
        }

        func lassoDelete() {
            guard let canvas, !lassoSeeds.isEmpty || !lassoImageIds.isEmpty || !lassoTextIds.isEmpty else { return }
            let seeds = lassoSeeds
            let imgsByPage = Dictionary(grouping: lassoImageIds, by: \.page).mapValues { $0.map(\.id) }
            let txtsByPage = Dictionary(grouping: lassoTextIds, by: \.page).mapValues { $0.map(\.id) }
            clearLasso()
            if !seeds.isEmpty {
                let keep = canvas.drawing.strokes.filter { !seeds.contains($0.randomSeed) }
                setDrawing(PKDrawing(strokes: keep))
            }
            for (page, ids) in imgsByPage {
                _ = attempt("heftRemoveImages", { try core.heftRemoveImages(pageId: pageId, heftPageId: page, ids: ids) })
            }
            for (page, ids) in txtsByPage {
                _ = attempt("heftRemoveTexts", { try core.heftRemoveTexts(pageId: pageId, heftPageId: page, ids: ids) })
            }
            if !imgsByPage.isEmpty || !txtsByPage.isEmpty {
                for p in Set(imgsByPage.keys).union(txtsByPage.keys) {
                    if let d = try? core.heftPage(pageId: pageId, heftPageId: p) { loaded[p] = d }
                }
                refreshObjects(force: true)
            }
        }

        func lassoCopy() {
            Self.clipboard = lassoStrokes().compactMap { s in known[s.randomSeed].map { (stroke: s, data: $0.data) } }
            link?.canPaste = !Self.clipboard.isEmpty
        }

        func lassoCut() {
            lassoCopy()
            lassoDelete()
        }

        /// Auswahl versetzt kopieren; die Kopie ist danach ausgewählt.
        func lassoDuplicate() {
            let items = lassoStrokes().compactMap { s in known[s.randomSeed].map { (stroke: s, data: $0.data) } }
            let imgsByPage = Dictionary(grouping: lassoImageIds, by: \.page).mapValues { $0.map(\.id) }
            let txtsByPage = Dictionary(grouping: lassoTextIds, by: \.page).mapValues { $0.map(\.id) }
            if !items.isEmpty { insert(items, by: CGPoint(x: 28, y: 28)) }
            var newImgs: [(page: String, id: String)] = []
            var newTxts: [(page: String, id: String)] = []
            let objPages = Set(imgsByPage.keys).union(txtsByPage.keys)
            for page in objPages {
                if let dup = attempt("heftDuplicateLasso", {
                    try core.heftDuplicateLasso(pageId: pageId, heftPageId: page, strokeIds: [],
                                                imageIds: imgsByPage[page] ?? [], textIds: txtsByPage[page] ?? [])
                }) {
                    newImgs.append(contentsOf: dup.imageIds.map { (page, $0) })
                    newTxts.append(contentsOf: dup.textIds.map { (page, $0) })
                    if let d = try? core.heftPage(pageId: pageId, heftPageId: page) { loaded[page] = d }
                }
            }
            if !objPages.isEmpty {
                lassoImageIds = newImgs
                lassoTextIds = newTxts
                refreshObjects(force: true)
                refreshLasso()
            }
        }

        /// Kopierte Striche mittig in den sichtbaren Ausschnitt einfügen.
        func lassoPaste() {
            guard let canvas, !Self.clipboard.isEmpty else { return }
            let z = max(canvas.zoomScale, 0.01)
            let c = CGPoint(x: (canvas.contentOffset.x + canvas.bounds.width / 2) / z,
                            y: (canvas.contentOffset.y + canvas.bounds.height / 2) / z)
            let b = Self.clipboard.reduce(CGRect.null) { $0.union($1.stroke.renderBounds) }
            insert(Self.clipboard, by: CGPoint(x: c.x - b.midX, y: c.y - b.midY))
        }

        private func insert(_ items: [(stroke: PKStroke, data: HeftStroke)], by d: CGPoint) {
            guard let canvas, !items.isEmpty else { return }
            let old = canvas.drawing
            var added: [PKStroke] = []
            for item in items {
                var c = item.stroke
                c.randomSeed = UInt32.random(in: 1...UInt32.max)
                c.transform = item.stroke.transform.concatenating(CGAffineTransform(translationX: d.x, y: d.y))
                added.append(c)
            }
            applying = true
            canvas.drawing = PKDrawing(strokes: old.strokes + added)
            applying = false
            for (c, item) in zip(added, items) {
                guard let page = pageOf(c) else { continue }
                addStroke(c, original: (page: page, data: item.data))
            }
            canvas.undoManager?.registerUndo(withTarget: self) { me in me.setDrawing(old) }
            updateInk()
            refreshUndo()
            lassoSeeds = Set(added.map(\.randomSeed))
            refreshLasso()
        }

        /// Farbe der Auswahl ändern (neu schreiben mit gleicher Lage; Rückgängig stellt die alten Farben her).
        func lassoColor(_ css: String) {
            var colors: [UInt32: String] = [:]
            for seed in lassoSeeds { colors[seed] = css }
            recolor(colors)
        }

        private func recolor(_ colors: [UInt32: String]) {
            guard let canvas else { return }
            var before: [UInt32: String] = [:]
            for s in canvas.drawing.strokes {
                guard let css = colors[s.randomSeed], let k = known[s.randomSeed], k.data.color != css else { continue }
                before[s.randomSeed] = k.data.color
                removeStrokes([(page: k.page, id: k.id)])
                known[s.randomSeed] = nil
                var data = k.data
                data.color = css
                addStroke(s, original: (page: k.page, data: data))
            }
            guard !before.isEmpty else { return }
            canvas.undoManager?.registerUndo(withTarget: self) { me in me.recolor(before) }
            updateInk()
            refreshUndo()
            for page in Set(before.keys.compactMap { known[$0]?.page }) { HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page) }
        }

        // MARK: Bilder und Textfelder

        /// Seite in der Mitte des sichtbaren Ausschnitts und der Mittelpunkt dort (Seitenkoordinaten) –
        /// dort landen neue Textfelder.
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

        /// Auswahl aufheben (Leiste „Fertig“, neuer Strich).
        func clearSelection() {
            guard select.selected != nil else { return }
            select.select(nil)
            link?.selection = nil
        }

        /// Element nach dem Einfügen auswählen (wie nach „Bild hinzufügen“ in der PWA).
        /// Die Seite wird gerade neu geladen; die Auswahl bleibt bestehen, sobald es das Element gibt.
        func selectAfterReload(_ item: HeftSelectLayer.Item) {
            select.select(item)
            link?.selection = item
        }

        private func preview(_ item: HeftSelectLayer.Item, _ frame: CGRect) {
            switch item {
            case .image(let id): images.preview(id, frame: frame)
            case .text(let id): texts.preview(id, frame: frame)
            }
        }

        /// Verschieben/Skalieren beendet: in Seitenkoordinaten der Seite des Elements speichern.
        private func commit(_ item: HeftSelectLayer.Item, _ frame: CGRect) {
            switch item {
            case .image(let id):
                guard let page = objectPage[id] else { return }
                let f = frame.offsetBy(dx: -origin(of: page).x, dy: -origin(of: page).y)
                _ = attempt("heftSetImageFrame", { try core.heftSetImageFrame(pageId: pageId, heftPageId: page, imageId: id,
                                                x: f.minX, y: f.minY, w: f.width, h: f.height) })
                load([page], force: true)
            case .text(let id):
                guard let page = objectPage[id], var t = text(id) else { return }
                let o = origin(of: page)
                t.x = frame.minX - o.x
                t.y = frame.minY - o.y
                t.w = frame.width
                _ = attempt("heftSetText", { try core.heftSetText(pageId: pageId, heftPageId: page, text: t) })
                load([page], force: true)
            }
        }

        /// Ausgewähltes Bild bzw. Textfeld löschen.
        func deleteSelection() {
            guard let item = select.selected else { return }
            switch item {
            case .image(let id):
                guard let page = objectPage[id] else { return }
                _ = attempt("heftRemoveImages", { try core.heftRemoveImages(pageId: pageId, heftPageId: page, ids: [id]) })
                load([page], force: true)
            case .text(let id):
                removeText(id)
            }
            select.select(nil)
            link?.selection = nil
        }

        /// Textfeld nach ID (aus den geladenen Seiten).
        func text(_ id: String) -> HeftText? {
            guard let page = objectPage[id] else { return nil }
            return loaded[page]?.texts.first { $0.id == id }
        }

        /// Text eines Textfelds ändern (leer: löschen).
        func setText(_ id: String, to text: String) {
            guard let page = objectPage[id], var t = self.text(id) else { return }
            if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                removeText(id)
                return
            }
            t.text = text
            _ = attempt("heftSetText", { try core.heftSetText(pageId: pageId, heftPageId: page, text: t) })
            load([page], force: true)
        }

        func removeText(_ id: String) {
            guard let page = objectPage[id] else { return }
            _ = attempt("heftRemoveTexts", { try core.heftRemoveTexts(pageId: pageId, heftPageId: page, ids: [id]) })
            load([page], force: true)
        }

        /// Neues Textfeld mitten im sichtbaren Bereich; danach ausgewählt.
        func addText(_ text: String) {
            guard let target = visibleTarget() else { return }
            let c = target.point
            let new = attempt("heftAddText", { try core.heftAddText(pageId: pageId, heftPageId: target.heftPageId, text: text,
                                                  x: Double(c.x) - 200, y: Double(c.y) - 30, w: 400, color: currentColor, size: 30) })
            load([target.heftPageId], force: true)
            if let tid = new?.ids.first { selectAfterReload(.text(tid)) }
        }

        /// Antippen eines ausgewählten Textfelds: direkt auf der Seite weiterschreiben.
        func editText(_ id: String) {
            guard let t = text(id), let page = objectPage[id] else { return }
            clearSelection()
            beginInline(textId: id, page: page, at: CGPoint(x: t.x, y: t.y), text: t.text,
                        width: CGFloat(t.w ?? 400), size: CGFloat(t.size ?? 30), color: t.color ?? currentTextColor)
        }

        // MARK: Text direkt auf der Seite (HeftTextInline.swift)

        /// Farbe neuer Textfelder: die zuletzt gewählte Stiftfarbe.
        private var currentTextColor: String { appliedTools?.color ?? HeftPalette.colors[0].css }

        /// Text-Werkzeug: Antippen eines Textfelds bearbeitet es, sonst entsteht dort ein neues.
        @objc private func textTapped(_ g: UITapGestureRecognizer) {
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
            // Erste Zeile so, dass der Tipp in ihrer Mitte liegt.
            let x = min(max(c.x - o.x - HeftTextStyle.pad, 0), Self.pageSize.width - 120)
            let y = min(max(c.y - o.y - HeftTextStyle.pad - 21, 0), pageHeight(page) - 60)
            beginInline(textId: nil, page: page, at: CGPoint(x: x, y: y), text: "",
                        width: min(400, Self.pageSize.width - x), size: 30, color: currentTextColor)
        }

        /// Neues Textfeld mitten im sichtbaren Bereich (Menü „+“ → Text).
        func newInlineText() {
            guard let target = visibleTarget() else { return }
            let x = max(0, target.point.x - 200), y = max(0, target.point.y - 30)
            beginInline(textId: nil, page: target.heftPageId, at: CGPoint(x: x, y: y), text: "",
                        width: 400, size: 30, color: currentTextColor)
        }

        private func beginInline(textId: String?, page: String, at p: CGPoint, text: String, width: CGFloat, size: CGFloat, color: String) {
            guard let canvas else { return }
            endInline()
            inlineEdit = (textId: textId, page: page, origin: p)
            texts.hiddenId = textId
            let o = origin(of: page)
            inline.begin(text: text, origin: CGPoint(x: p.x + o.x, y: p.y + o.y), width: width, size: size,
                         color: UIColor(css: color), zoom: canvas.zoomScale)
            if inline.superview == nil { canvas.addSubview(inline) }
            inline.becomeFirstResponder()
        }

        /// Bearbeitung beenden (Werkzeugwechsel, Tipp daneben); übernimmt den Text.
        func endInline() {
            guard inlineEdit != nil else { return }
            if inline.isFirstResponder { _ = inline.resignFirstResponder() } else { finishInline(inline.text ?? "") }
        }

        private func finishInline(_ text: String) {
            guard let edit = inlineEdit else { return }
            inlineEdit = nil
            inline.removeFromSuperview()
            texts.hiddenId = nil
            let empty = text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            if let id = edit.textId {
                // Leer = Feld löschen (in `setText`).
                if self.text(id)?.text != text { setText(id, to: text) }
            } else if !empty {
                _ = attempt("heftAddText", { try core.heftAddText(pageId: pageId, heftPageId: edit.page, text: text,
                                                  x: Double(edit.origin.x), y: Double(edit.origin.y), w: 400,
                                                  color: currentTextColor, size: 30) })
                load([edit.page], force: true)
            }
            canvas?.becomeFirstResponder()
        }


        // MARK: Schreiben

        /// Strich in den Kern schreiben. Mit `original` (Rückgängig, gedrehter/skalierter Strich) bleiben
        /// Seite, Werkzeug, Farbe und Breite erhalten; die Punkte kommen aus der aktuellen Lage.
        private func addStroke(_ stroke: PKStroke, original: (page: String, data: HeftStroke)?) {
            guard let page = original?.page ?? pageOf(stroke), slot[page] != nil else { return }
            // Mit Original dessen Breite, damit der Druck aus den Punktbreiten richtig zurückgerechnet wird.
            let toolWidth = original.map { CGFloat($0.data.tool == "marker" ? $0.data.size * 3 : $0.data.size) }
                ?? (canvas?.tool as? PKInkingTool)?.width ?? 2.5
            var c = HeftInk.coreStroke(stroke, toolWidth: toolWidth, keepSize: original != nil, offset: origin(of: page))
            if let o = original?.data {
                c.tool = o.tool == "shape" ? "pen" : o.tool
                c.color = o.color
                c.size = o.size
            }
            guard !c.points.isEmpty else { return }
            // Kern-IDs sind kleingeschriebene UUIDs (wie `uuid::Uuid::new_v4` im Kern).
            let id = UUID().uuidString.lowercased()
            let data = HeftStroke(id: id, tool: c.tool, color: c.color, size: c.size, points: c.points, shape: nil)
            known[stroke.randomSeed] = Known(id: id, page: page, data: data, transform: stroke.transform,
                                             bounds: stroke.renderBounds, drawn: stroke.transform)
            batchAdd[page, default: []].append(data)
            scheduleFlush()
        }

        /// Striche entfernen; noch nicht geschriebene fallen einfach aus der Sammlung.
        private func removeStrokes(_ items: [(page: String, id: String)]) {
            for (page, list) in Dictionary(grouping: items, by: { $0.page }) {
                let ids = Set(list.map { $0.id })
                let unwritten = Set((batchAdd[page] ?? []).map(\.id))
                batchAdd[page]?.removeAll { ids.contains($0.id) }
                batchRemove[page, default: []] += ids.filter { !unwritten.contains($0) }
            }
            scheduleFlush()
        }

        private func scheduleFlush() {
            HeftActivity.noteWrite()
            flushTask?.cancel()
            flushTask = Task { [weak self] in
                try? await Task.sleep(for: Self.flushDelay)
                guard !Task.isCancelled else { return }
                self?.flush()
            }
        }

        /// Gesammelte Strich-Änderungen jetzt als ein Event je Seite schreiben (im Hintergrund).
        func flush() {
            flushTask?.cancel()
            flushTask = nil
            let pages = Set(batchAdd.keys).union(batchRemove.keys)
            let (adds, removes) = (batchAdd, batchRemove)
            batchAdd.removeAll()
            batchRemove.removeAll()
            for page in pages {
                let add = adds[page] ?? [], remove = removes[page] ?? []
                guard !add.isEmpty || !remove.isEmpty else { continue }
                write { core, pageId in
                    _ = attempt("heftCommitStrokes", { try core.heftCommitStrokes(pageId: pageId, heftPageId: page, add: add, remove: remove) })
                }
                HeftOcr.schedule(core: core, pageId: pageId, heftPageId: page)
            }
            // Heft-Verlauf: höchstens alle 10 Minuten ein Stand, hinter den Schreibvorgängen.
            if !pages.isEmpty { write { core, pageId in HeftHistory.maybeSnapshot(core: core, pageId: pageId) } }
        }

        /// Offene Striche schreiben und `op` dahinter in der Schreib-Warteschlange ausführen, z. B. einen
        /// Stand aus dem Heft-Verlauf übernehmen: Nichts Älteres landet danach noch über dem Ergebnis.
        func afterWrites<T>(_ op: @escaping @Sendable (ImpalaCore, String) -> T) async -> T {
            flush()
            let (core, pageId) = (core, pageId)
            return await withCheckedContinuation { cont in
                writer.async { cont.resume(returning: op(core, pageId)) }
            }
        }

        /// Kern-Aufruf in der Schreib-Warteschlange (feste Reihenfolge, auch vor jedem Laden).
        private func write(_ op: @escaping @Sendable (ImpalaCore, String) -> Void) {
            let (core, pageId) = (core, pageId)
            writer.async { op(core, pageId) }
        }
    }
}

/// Wann zuletzt im Heft geschrieben wurde (wie `heft:is-writing` der PWA): Sync und Handschrift-Erkennung
/// warten, solange geschrieben wird, statt mitten im Schreiben die Kern-Sperre zu belegen.
@MainActor
enum HeftActivity {
    private(set) static var lastWrite: Date = .distantPast
    static func noteWrite() { lastWrite = .now }
    /// Ob in den letzten `seconds` Sekunden geschrieben wurde.
    static func isWriting(within seconds: TimeInterval) -> Bool { Date.now.timeIntervalSince(lastWrite) < seconds }
}

/// Canvas, der nach jedem Layout Bescheid gibt (erst dann ist die Breite bekannt).
final class HeftCanvasView: PKCanvasView {
    var onLayout: (() -> Void)?
    override func layoutSubviews() {
        super.layoutSubviews()
        onLayout?()
    }
}

/// Merkt sich, ob der Stift am Strichende kurz stillgehalten wurde (wie das Halten für die Formerkennung
/// in heft.js). Beobachtet nur: erkennt nie selbst und lässt alle Berührungen an PencilKit durch.
final class HoldWatcher: UIGestureRecognizer, UIGestureRecognizerDelegate {
    /// Mindestdauer des Stillhaltens und erlaubtes Zittern (Bildschirmpunkte).
    private static let holdTime: TimeInterval = 0.45
    private static let slop: CGFloat = 4

    private var anchor = CGPoint.zero
    private var anchorTime: TimeInterval = 0
    private var travelled: CGFloat = 0
    private var held = false
    private var endedAt: TimeInterval = 0

    /// Ob der zuletzt beendete Strich gehalten wurde; danach zurückgesetzt.
    func takeHold() -> Bool {
        defer { held = false }
        return held && ProcessInfo.processInfo.systemUptime - endedAt < 1.5
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first, let view else { return }
        anchor = t.location(in: view)
        anchorTime = t.timestamp
        travelled = 0
        held = false
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first, let view else { return }
        let p = t.location(in: view)
        let d = hypot(p.x - anchor.x, p.y - anchor.y)
        guard d > Self.slop else { return }
        travelled += d
        anchor = p
        anchorTime = t.timestamp
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let t = touches.first else { return }
        held = travelled > 20 && t.timestamp - anchorTime >= Self.holdTime
        endedAt = t.timestamp
        state = .failed
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        held = false
        state = .failed
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }
}
