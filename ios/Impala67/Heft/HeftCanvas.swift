import PencilKit
import SwiftUI
import UIKit.UIGestureRecognizerSubclass

/// Das ganze Heft als eine durchlaufende Fläche wie in der PWA (`.heft-pages`): alle Seiten untereinander,
/// frei scrollen und zoomen über Seitengrenzen hinweg, ein PencilKit-Canvas für alles. Der Kern ist die
/// einzige Quelle: Seiten in der Nähe des sichtbaren Bereichs werden aus `heftPage` geladen; Stift- und
/// Objektänderungen werden über die PencilKit-Delegates und eigenen Werkzeuge in den Kern geschrieben und
/// über den gemeinsamen Kern-Undo-Stapel (`heftUndo`/`heftRedo`) rückgängig gemacht.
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
    /// Darstellungsdichte (Komfortabel: abgerundete Seitenecken wie PWA, Kompakt: eckig).
    let density: AppDensity
    /// Die Seite in der Mitte der Ansicht hat gewechselt (Seitenanzeige „n / m“).
    let onCurrentPage: (String) -> Void
    /// Über das Ende der letzten Seite hinaus gezogen (Hochziehen für eine neue Seite wie in der PWA).
    let onPullAdd: () -> Void
    /// Seitenstruktur hat sich durch Undo/Redo geändert (hinzufügen, löschen, umsortieren).
    let onStructureChanged: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(core: core, pageId: pageId, initialPageId: initialPageId) }

    func makeUIView(context: Context) -> PKCanvasView {
        let canvas = HeftCanvasView()
        canvas.delegate = context.coordinator
        canvas.drawingPolicy = .pencilOnly
        canvas.overrideUserInterfaceStyle = .light
        canvas.isOpaque = false
        canvas.backgroundColor = .clear
        canvas.minimumZoomScale = 0.25
        canvas.maximumZoomScale = 5
        canvas.bouncesZoom = false
        canvas.alwaysBounceVertical = true
        let doubleTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleDoubleTap(_:)))
        doubleTap.numberOfTapsRequired = 2
        doubleTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvas.addGestureRecognizer(doubleTap)
        let undoTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleUndoTap(_:)))
        undoTap.numberOfTouchesRequired = 2
        undoTap.numberOfTapsRequired = 2
        undoTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvas.addGestureRecognizer(undoTap)
        let redoTap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.handleRedoTap(_:)))
        redoTap.numberOfTouchesRequired = 3
        redoTap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvas.addGestureRecognizer(redoTap)
        canvas.addInteraction(UIPencilInteraction(delegate: context.coordinator))
        context.coordinator.attach(canvas)
        canvas.onLayout = { [weak coordinator = context.coordinator] in coordinator?.layoutChanged() }
        return canvas
    }

    func updateUIView(_ canvas: PKCanvasView, context: Context) {
        let c = context.coordinator
        let linked = c.link === link
        c.link = link
        link.coordinator = c
        c.onCurrentPage = onCurrentPage
        c.onPullAdd = onPullAdd
        c.onStructureChanged = onStructureChanged
        c.apply(tools)
        c.applyDensity(density)
        c.setPages(pageIds, revision: revision)
        if !linked {
            c.refreshUndoState()
            c.refreshClipboardState()
        }
    }

    static func dismantleUIView(_ canvas: PKCanvasView, coordinator: Coordinator) {
        coordinator.rememberView()
        // Offenes Textfeld und den gerade beendeten Strich (wartet bis zu einem Durchlauf in `pending`) mitnehmen.
        coordinator.endInline()
        coordinator.commitPending()
        coordinator.flush()
        coordinator.stopObserving()
    }

    @MainActor
    final class Coordinator: NSObject, PKCanvasViewDelegate, UIPencilInteractionDelegate {
        let core: ImpalaCore
        let pageId: String
        weak var canvas: PKCanvasView?
        weak var link: HeftCanvasLink?
        var onCurrentPage: ((String) -> Void)?
        var onPullAdd: (() -> Void)?
        var onStructureChanged: (() -> Void)?
        let zoomer = HeftZoomAnimator()

        // MARK: Layout-Zustand (`HeftCanvasLayout.swift`, `HeftCanvasViewport.swift`)

        static let pageSize = CGSize(width: 1000, height: 1414)
        static let gap: CGFloat = 34
        static let gutter: CGFloat = 18
        static let topInset: CGFloat = 72
        static let keepPages = 4

        var order: [String] = []
        var slot: [String: Int] = [:]
        var initialPageId: String?
        var currentPage: String?
        var pendingScroll: (id: String, animated: Bool)?
        var heights: [String: CGFloat] = [:]
        var fetchingHeights: Set<String> = []
        var tops: [CGFloat] = []

        // MARK: Ebenen (`HeftCanvasObjects.swift`, `HeftCanvasLasso.swift`, `HeftCanvasErase.swift`)

        let under = UIView()
        let paperBox = UIView()
        let inkBox = UIView()
        let images = HeftObjectsView(.images)
        let texts = HeftObjectsView(.texts)
        let select = HeftSelectLayer()
        let lasso = HeftLassoLayer()
        let laser = HeftLaserLayer()
        let eraser = HeftEraseLayer()
        let shapes = HeftShapeLayer()
        let inline = HeftInlineText()
        var inlineEdit: (textId: String?, page: String, origin: CGPoint, width: CGFloat)?
        let textTap = UITapGestureRecognizer()
        var panDefaults: (types: [NSNumber], min: Int)?
        var lassoSeeds: Set<UInt32> = []
        var lassoImageIds: [(page: String, id: String)] = []
        var lassoTextIds: [(page: String, id: String)] = []
        /// Zähler gegen veraltete async-Abschlüsse nach `clearLasso()` oder neuer Auswahl.
        var lassoToken: UInt64 = 0
        var papers: [String: HeftPaperView] = [:]
        var inks: [String: HeftInkView] = [:]
        let hold = HoldWatcher(target: nil, action: nil)
        /// Form unter dem noch liegenden Stift (`HeftCanvasShapes.swift`).
        var held: HeldShape?
        /// Der abgebrochene Strich einer erkannten Form: Liefert PencilKit ihn noch ab, fällt er weg.
        var dropsStroke = false
        /// Schlüssel der Form, die gerade gezogen wird (die Vorschau zeigt sie statt der Seiten-Bitmap).
        var hiddenShape: UInt32?

        // MARK: Geladene Seiten & Ink-Sync (`HeftCanvasPages.swift`, `HeftCanvasInkSync.swift`)

        var loaded: [String: HeftPageData] = [:]
        var loading: Set<String> = []
        /// Seiten, für die während eines laufenden Ladens ein `force`-Neuladen angefordert wurde (z. B. Undo/Redo).
        var reloadPending: Set<String> = []
        var objectPages: [String] = []
        var objectVisible: ClosedRange<Int>?
        var objectPage: [String: String] = [:]
        var loadedRevision = -1
        var imageLoad: Task<Void, Never>?
        var applying = false
        var fitted = false
        var lastWidth: CGFloat = 0

        /// Bekannte Striche je PencilKit-Schlüssel (`randomSeed`): Kern-ID, Seite, Daten und Lage beim Schreiben.
        struct Known {
            var id: String
            var page: String
            var data: HeftStroke
            var drawn: CGAffineTransform
        }
        var known: [UInt32: Known] = [:]
        var evictTask: Task<Void, Never>?
        var pending: [PKStroke] = []
        /// Strichzahl vor Beginn der laufenden PencilKit-Geste (O(1)-Erkennung neuer Stiftstriche).
        var strokeCountBeforeTool: Int?
        var batchAdd: [String: [HeftStroke]] = [:]
        var batchRemove: [String: [String]] = [:]
        /// Strich-IDs, die gerade über `flush()` auf `writer` geschrieben werden (dürfen bei einem älteren `load()` bleiben).
        var flushingIds: [String: Set<String>] = [:]
        /// Entfernte Strich-IDs auf dem Weg in den Kern (ein älteres `load()` darf sie nicht zurückbringen).
        var flushingRemoved: [String: Set<String>] = [:]
        var flushTask: Task<Void, Never>?
        static let flushDelay: Duration = .milliseconds(350)
        /// Laufende präzise Radier-Geste (`HeftCanvasErase.swift`).
        var eraseRun: EraseRun?
        /// Während der Radier-Geste kam ein neuer Stand ihrer Seite: danach neu laden.
        var reloadAfterErase = false
        /// Kern-Schreiben und -Lesen in fester Reihenfolge im Hintergrund.
        let writer = DispatchQueue(label: "impala.heft.write", qos: .userInitiated)
        var resignObserver: NSObjectProtocol?
        var backgroundObserver: NSObjectProtocol?
        var appliedTools: HeftToolSetting?
        var appliedDensity: AppDensity?

        var pageCornerRadius: CGFloat { (appliedDensity ?? AppDensity.current).isCompact ? 0 : Radius.xs }

        func applyDensity(_ density: AppDensity) {
            guard density != appliedDensity else { return }
            appliedDensity = density
            let r = pageCornerRadius
            for v in papers.values { v.setCornerRadius(r) }
            for v in inks.values { v.setCornerRadius(r) }
            images.pageCornerRadius = r
            refreshObjects(force: true)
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

        func stopObserving() {
            if let o = resignObserver { NotificationCenter.default.removeObserver(o) }
            resignObserver = nil
            if let o = backgroundObserver { NotificationCenter.default.removeObserver(o) }
            backgroundObserver = nil
        }

        func apply(_ s: HeftToolSetting) {
            guard s != appliedTools, let canvas else { return }
            if s.tool != appliedTools?.tool, case .shape = select.selected {
                select.select(nil)
                DispatchQueue.main.async { [weak self] in self?.link?.selection = self?.select.selected }
            }
            let wasLasso = appliedTools?.tool == .lasso
            appliedTools = s
            canvas.tool = s.pkTool
            let lassoOn = s.tool == .lasso
            let textOn = s.tool == .text
            let erasing = s.tool == .eraser
            let customTool = lassoOn || s.tool == .laser || textOn || erasing
            canvas.drawingGestureRecognizer.isEnabled = !customTool
            eraser.radius = s.eraserSize
            eraser.mode = s.eraserMode
            eraser.active = erasing
            textTap.isEnabled = textOn
            select.canvasTap.isEnabled = !customTool
            select.canvasHold.isEnabled = !customTool
            if !textOn { endInline() }
            if !lassoOn {
                clearLasso()
            } else if !wasLasso {
                refreshClipboardState()
            }
            lasso.active = lassoOn
            laser.active = s.tool == .laser
            let pan = canvas.panGestureRecognizer
            if customTool {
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

        func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveTap tap: UIPencilInteraction.Tap) {
            HeftTools.shared.pencil(UIPencilInteraction.preferredTapAction)
        }

        func pencilInteraction(_ interaction: UIPencilInteraction, didReceiveSqueeze squeeze: UIPencilInteraction.Squeeze) {
            guard squeeze.phase == .ended else { return }
            HeftTools.shared.pencil(UIPencilInteraction.preferredSqueezeAction)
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
            eraser.onCancel = { [weak self] in self?.eraseCancelled() }
            textTap.addTarget(self, action: #selector(textTapped(_:)))
            textTap.isEnabled = false
            canvas.addGestureRecognizer(textTap)
            inline.onEnd = { [weak self] text in self?.finishInline(text) }
            canvas.panGestureRecognizer.require(toFail: lasso.pan)
            canvas.addGestureRecognizer(lasso.draw)
            canvas.addGestureRecognizer(lasso.tap)
            lasso.onLasso = { [weak self] polygon in self?.lassoSelect(polygon) }
            lasso.onBegin = { [weak self] in self?.lassoSnapshot() }
            lasso.onCommit = { [weak self] op in self?.lassoCommit(op) }
            lasso.onCancel = { [weak self] in
                guard let self else { return }
                self.updateInk(hiding: [], only: self.lassoPages())
            }
            lasso.onClear = { [weak self] in self?.clearLasso() }
            lasso.pageBounds = { [weak self] rect in
                guard let self, let topPage = self.pageAt(CGPoint(x: rect.midX, y: rect.minY)) else {
                    return (originY: 0, height: Self.pageSize.height)
                }
                let topOrigin = self.origin(of: topPage)
                let botPage = self.pageAt(CGPoint(x: rect.midX, y: rect.maxY)) ?? topPage
                let botOrigin = self.origin(of: botPage)
                return (originY: topOrigin.y, height: botOrigin.y + self.pageHeight(botPage) - topOrigin.y)
            }
            canvas.panGestureRecognizer.require(toFail: select.pan)
            select.onSelect = { [weak self] item in self?.link?.selection = item }
            select.onPreview = { [weak self] item, frame in self?.preview(item, frame) }
            select.onCommit = { [weak self] item, frame in self?.commit(item, frame) }
            select.onEditText = { [weak self] id in self?.editText(id) }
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
            select.onHoldBegan = { [weak self] in self?.cancelTouchInput() }
            attachShapes(canvas)
            canvas.addGestureRecognizer(select.canvasTap)
            canvas.addGestureRecognizer(select.canvasHold)
            hold.cancelsTouchesInView = false
            hold.delaysTouchesBegan = false
            hold.delaysTouchesEnded = false
            hold.delegate = hold
            canvas.addGestureRecognizer(hold)
            resignObserver = NotificationCenter.default.addObserver(
                forName: UIApplication.willResignActiveNotification, object: nil, queue: .main
            ) { [weak self] _ in MainActor.assumeIsolated {
                self?.commitPending()
                self?.flush()
            } }
            // Ein offenes Textfeld steht bis zum Schließen nur im Eingabefeld: im Hintergrund (nicht schon beim
            // Kontrollzentrum) übernehmen, sonst wäre der Text weg, wenn das System die App beendet.
            backgroundObserver = NotificationCenter.default.addObserver(
                forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
            ) { [weak self] _ in MainActor.assumeIsolated { self?.endInline() } }
            DispatchQueue.main.async { [weak canvas] in canvas?.becomeFirstResponder() }
        }
    }
}
