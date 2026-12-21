import SwiftUI
import UIKit

/// Bilder, Textfelder und gezeichnete Formen im Heft direkt auswählen (wie heft-input.js der PWA): Zeichnet der Finger nicht,
/// wählt ein Fingertipp aus; Halten mit dem Finger wählt immer aus (auch seitenfüllende Scans) und
/// verschiebt gleich weiter. Der Stift zeichnet immer. Auf der Auswahl verschiebt Ziehen, der Griff unten
/// rechts skaliert (Bilder mit festem Seitenverhältnis, Textfelder nur in der Breite), Antippen eines
/// ausgewählten Textfelds bearbeitet den Text. Griffe und Umformen einer Form: `HeftShapeEdit.swift`. Liegt in Seitenkoordinaten über allen Ebenen und nimmt nur
/// auf der Auswahl Berührungen an; sonst geht alles an die Leinwand.
final class HeftSelectLayer: UIView, UIGestureRecognizerDelegate {
    enum Item: Equatable, Hashable {
        case image(String)
        case text(String)
        case shape(String)
    }

    /// Gewähltes Element (nil = nichts) – nach Antippen oder Halten.
    var onSelect: ((Item?) -> Void)?
    /// Während des Ziehens: neue Lage zur Vorschau.
    var onPreview: ((Item, CGRect) -> Void)?
    /// Ziehen beendet: neue Lage speichern.
    var onCommit: ((Item, CGRect) -> Void)?
    /// Antippen eines ausgewählten Textfelds.
    var onEditText: ((String) -> Void)?
    /// Halten hat ein Element gegriffen: angefangenen Fingerstrich verwerfen.
    var onHoldBegan: (() -> Void)?
    /// Zeichnet der Finger gerade? Dann wählt nur das Halten aus.
    var fingerDraws: () -> Bool = { false }
    /// Strich-Erkennung der Leinwand; Halten darf neben ihr anlaufen und bricht sie dann ab.
    weak var drawingRecognizer: UIGestureRecognizer?
    /// Oberste gezeichnete Form unter einem Punkt bzw. mit dieser ID.
    var shapeAt: (CGPoint) -> HeftShapeLayer.Target? = { _ in nil }
    var shapeTarget: (String) -> HeftShapeLayer.Target? = { _ in nil }
    /// Zeigt die Griffe der ausgewählten Form.
    weak var shapes: HeftShapeLayer?

    let pan = UIPanGestureRecognizer()
    /// Auf der Leinwand: Fingertipp bzw. Halten auf ein noch nicht gewähltes Element.
    let canvasTap = UITapGestureRecognizer()
    let canvasHold = UILongPressGestureRecognizer()
    private struct Target {
        let item: Item
        let frame: CGRect
        let pageOrigin: CGPoint
        let pageHeight: Double
    }
    private struct HitPage {
        let origin: CGPoint
        let height: Double
        let imageFrames: [HeftObjFrame]
        let imageBackgrounds: [Bool]
        let imageItems: [Item]
        let textFrames: [HeftObjFrame]
        let textItems: [Item]
    }
    private var targets: [Target] = []
    private var hitPages: [HitPage] = []
    private(set) var selected: Item? {
        didSet { if selected != oldValue { refreshShape() } }
    }
    private var frame0: CGRect?
    private var dragTarget: Target?
    private var current: CGRect?
    private var holdStart: CGPoint?
    private var grip: HeftObjGrip = .move
    private var touchIsFinger = true
    private var zoom: CGFloat = 1
    private let outline = CAShapeLayer()
    private let handle = CAShapeLayer()

    init() {
        super.init(frame: .zero)
        backgroundColor = .clear
        layer.anchorPoint = .zero
        outline.fillColor = UIColor.clear.cgColor
        outline.strokeColor = UIColor(Impala.accent).cgColor
        handle.fillColor = UIColor.white.cgColor
        handle.strokeColor = UIColor(Impala.accent).cgColor
        layer.addSublayer(outline)
        layer.addSublayer(handle)
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped(_:)))
        pan.addTarget(self, action: #selector(panned(_:)))
        pan.delegate = self
        pan.maximumNumberOfTouches = 1
        for g in [tap, pan] as [UIGestureRecognizer] { addGestureRecognizer(g) }
        let finger = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        canvasTap.addTarget(self, action: #selector(canvasTapped(_:)))
        canvasTap.allowedTouchTypes = finger
        canvasTap.cancelsTouchesInView = false
        canvasTap.delegate = self
        canvasHold.addTarget(self, action: #selector(held(_:)))
        canvasHold.allowedTouchTypes = finger
        canvasHold.minimumPressDuration = 0.45
        canvasHold.delegate = self
    }

    /// Nur die Auswahl samt Griff fängt Berührungen; alles andere zeichnet bzw. scrollt die Leinwand.
    override func point(inside point: CGPoint, with event: UIEvent?) -> Bool {
        guard let r = current ?? selected.flatMap(frame(of:)) else { return false }
        let pad = 26 / zoom
        return r.insetBy(dx: -pad, dy: -pad).contains(point)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    /// Elemente der geladenen Seiten (Koordinaten der durchlaufenden Heft-Ansicht); eine Auswahl bleibt,
    /// solange es das Element noch gibt.
    func configure(size: CGSize, pages: [HeftPlaced]) {
        bounds = CGRect(origin: .zero, size: size)
        targets = []
        hitPages = []
        for page in pages {
            let (o, data) = (page.origin, page.data)
            let h = Double(data.height)
            var imgFrames: [HeftObjFrame] = []
            var imgBgs: [Bool] = []
            var imgItems: [Item] = []
            // Der Seitenhintergrund ist kein Element: Rust (`heftHitObject`) filtert `background == true`.
            for im in data.images {
                imgFrames.append(HeftObjFrame(x: Double(im.x), y: Double(im.y), w: Double(im.w), h: Double(im.h)))
                imgBgs.append(im.background)
                imgItems.append(.image(im.id))
                if !im.background {
                    targets.append(Target(
                        item: .image(im.id),
                        frame: CGRect(x: im.x + o.x, y: im.y + o.y, width: im.w, height: im.h),
                        pageOrigin: o,
                        pageHeight: h
                    ))
                }
            }
            var txtFrames: [HeftObjFrame] = []
            var txtItems: [Item] = []
            for t in data.texts where !t.text.isEmpty {
                let f = HeftTextStyle.frame(t)
                txtFrames.append(Self.objFrame(f))
                txtItems.append(.text(t.id))
                targets.append(Target(
                    item: .text(t.id),
                    frame: f.offsetBy(dx: o.x, dy: o.y),
                    pageOrigin: o,
                    pageHeight: h
                ))
            }
            hitPages.append(HitPage(
                origin: o,
                height: h,
                imageFrames: imgFrames,
                imageBackgrounds: imgBgs,
                imageItems: imgItems,
                textFrames: txtFrames,
                textItems: txtItems
            ))
        }
        if case .shape(let id) = selected {
            if shapeTarget(id) == nil { selected = nil } else { refreshShape() }
        } else if let s = selected, !targets.contains(where: { $0.item == s }) {
            selected = nil
        }
        current = nil
        redraw()
    }

    func follow(zoom: CGFloat) {
        self.zoom = zoom
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        transform = CGAffineTransform(scaleX: zoom, y: zoom)
        layer.position = .zero
        CATransaction.commit()
        redraw()
    }

    func select(_ item: Item?) {
        selected = item
        current = nil
        redraw()
    }

    /// Griffe an den aktuellen Stand der ausgewählten Form anpassen (oder wegnehmen).
    func refreshShape() {
        if case .shape(let id) = selected { shapes?.show(shapeTarget(id)) } else { shapes?.show(nil) }
    }

    private static func objFrame(_ r: CGRect) -> HeftObjFrame {
        HeftObjFrame(x: Double(r.minX), y: Double(r.minY), w: Double(r.width), h: Double(r.height))
    }

    private func target(of item: Item) -> Target? { targets.first { $0.item == item } }
    private func frame(of item: Item) -> CGRect? { target(of: item)?.frame }

    /// Oberstes Element unter `p` (Textfelder liegen über Bildern); `tap`: ohne seitenfüllende Bilder.
    /// Eine getroffene Linie gewinnt: Formen liegen über den Bildern und meist um einen Text herum.
    private func hit(_ p: CGPoint, tap: Bool = false) -> Item? {
        if let shape = shapeAt(p) { return .shape(shape.stroke.id) }
        for page in hitPages.reversed() {
            guard let found = heftHitObject(
                images: page.imageFrames,
                imageBackgrounds: page.imageBackgrounds,
                texts: page.textFrames,
                x: Double(p.x - page.origin.x),
                y: Double(p.y - page.origin.y),
                pageHeight: page.height,
                tap: tap
            ) else { continue }
            let idx = Int(found.index)
            switch found.kind {
            case .image:
                if page.imageItems.indices.contains(idx) { return page.imageItems[idx] }
            case .text:
                if page.textItems.indices.contains(idx) { return page.textItems[idx] }
            }
        }
        return nil
    }

    private var handleRadius: CGFloat { 9 / zoom }

    /// Griff über den Rust-Kern bestimmen; ohne sichtbaren Löschgriff auf der Fläche bleibt `allowDelete: false`.
    private func grab(_ p: CGPoint, for r: CGRect, finger: Bool) -> HeftObjGrip? {
        guard let g = heftObjectGrip(
            frame: Self.objFrame(r),
            x: Double(p.x),
            y: Double(p.y),
            finger: finger,
            allowDelete: false
        ) else { return nil }
        return g == .delete ? nil : g
    }

    /// Neuer Rahmen (in Heft-Koordinaten) über den Kern in Seitenkoordinaten inklusive Seitengrenzen und Mindestbreiten.
    private func dragged(_ item: Item, from r0: CGRect, target: Target, dx: CGFloat, dy: CGFloat, grip: HeftObjGrip) -> CGRect {
        let kind: HeftObjKind
        switch item {
        case .image: kind = .image
        case .text: kind = .text
        case .shape: return r0
        }
        let local0 = r0.offsetBy(dx: -target.pageOrigin.x, dy: -target.pageOrigin.y)
        let next = heftDragObject(
            orig: Self.objFrame(local0),
            kind: kind,
            grip: grip,
            dx: Double(dx),
            dy: Double(dy),
            pageHeight: target.pageHeight
        )
        return CGRect(
            x: CGFloat(next.x) + target.pageOrigin.x,
            y: CGFloat(next.y) + target.pageOrigin.y,
            width: CGFloat(next.w),
            height: CGFloat(next.h)
        )
    }

    private func redraw() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        guard let r = current ?? selected.flatMap(frame(of:)) else {
            outline.path = nil
            handle.path = nil
            return
        }
        outline.lineWidth = 2 / zoom
        outline.lineDashPattern = [NSNumber(value: Double(6 / zoom)), NSNumber(value: Double(4 / zoom))]
        outline.path = UIBezierPath(rect: r).cgPath
        handle.lineWidth = 2 / zoom
        let h = handleRadius
        handle.path = UIBezierPath(ovalIn: CGRect(x: r.maxX - h, y: r.maxY - h, width: 2 * h, height: 2 * h)).cgPath
    }

    private func choose(_ item: Item?) {
        guard item != selected else { return }
        select(item)
        onSelect?(item)
    }

    /// Antippen der Auswahl: ein Textfeld öffnet sich zum Bearbeiten.
    @objc private func tapped(_ g: UITapGestureRecognizer) {
        if case .text(let id) = selected { onEditText?(id) }
    }

    /// Fingertipp auf die Leinwand (Finger zeichnet nicht): Element wählen, daneben die Auswahl aufheben.
    @objc private func canvasTapped(_ g: UITapGestureRecognizer) {
        let p = g.location(in: self)
        // Auf der Auswahl samt Griff gilt der Tipp ihr (Text bearbeiten), nicht dem Abwählen.
        if self.point(inside: p, with: nil) || shapes?.gripAt(p, pen: false) != nil { return }
        choose(hit(p, tap: true))
    }

    /// Halten: Element wählen und mit demselben Finger gleich verschieben.
    @objc private func held(_ g: UILongPressGestureRecognizer) {
        let p = g.location(in: self)
        switch g.state {
        case .began:
            guard let item = hit(p) else { return }
            onHoldBegan?()
            choose(item)
            if case .shape = item {
                shapes?.begin(.body, at: p)
                if AppHaptics.isEnabled { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
                return
            }
            guard let target = target(of: item) else { return }
            frame0 = target.frame
            dragTarget = target
            holdStart = p
            if AppHaptics.isEnabled { UIImpactFeedbackGenerator(style: .medium).impactOccurred() }
        case .changed, .ended, .cancelled:
            if case .shape = selected {
                if g.state == .changed { shapes?.move(to: p) } else { shapes?.end(at: g.state == .ended ? p : nil) }
                return
            }
            guard let item = selected, let r0 = frame0, let target = dragTarget, let s = holdStart else { return }
            let r = dragged(item, from: r0, target: target, dx: p.x - s.x, dy: p.y - s.y, grip: .move)
            let moved = hypot(p.x - s.x, p.y - s.y) > 2
            if g.state == .changed {
                current = r
                redraw()
                onPreview?(item, r)
                return
            }
            holdStart = nil
            dragTarget = nil
            if g.state == .ended, moved {
                current = r
                redraw()
                onCommit?(item, r)
            } else {
                current = nil
                redraw()
                if moved { onPreview?(item, r0) }
            }
        default: break
        }
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if g === pan { touchIsFinger = touch.type == .direct }
        return true
    }

    override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
        let p = g.location(in: self)
        if g === canvasTap { return !fingerDraws() && (selected != nil || hit(p, tap: true) != nil) }
        if g === canvasHold { return shapes?.busy != true && hit(p) != nil }
        guard g === pan else { return true }
        guard let s = selected, let t = target(of: s) else { return false }
        let r = current ?? t.frame
        guard let hitGrip = grab(p, for: r, finger: touchIsFinger) else { return false }
        grip = hitGrip
        frame0 = r
        dragTarget = t
        return true
    }

    /// Halten läuft neben dem Fingerstrich an (der dann abbricht), nie neben dem Scrollen.
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        (g === canvasHold && other === drawingRecognizer) || (g === canvasTap && other !== canvasHold)
    }

    @objc private func panned(_ g: UIPanGestureRecognizer) {
        guard let item = selected, let r0 = frame0, let target = dragTarget else { return }
        switch item {
        case .shape: return
        case .image, .text: break
        }
        let t = g.translation(in: self)
        let r = dragged(item, from: r0, target: target, dx: t.x, dy: t.y, grip: grip)
        switch g.state {
        case .changed:
            current = r
            redraw()
            onPreview?(item, r)
        case .ended:
            dragTarget = nil
            current = r
            redraw()
            onCommit?(item, r)
        case .cancelled, .failed:
            dragTarget = nil
            current = nil
            redraw()
            onPreview?(item, r0)
        default: break
        }
    }
}

/// Text eines Heft-Textfelds schreiben bzw. ändern (ausgewähltes Feld antippen, „Text schreiben“).
struct HeftTextSheet: View {
    let title: String
    let initial: String
    let canDelete: Bool
    let onSave: (String) -> Void
    let onDelete: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var text = ""
    @FocusState private var focused: Bool

    var body: some View {
        NavigationStack {
            TextEditor(text: $text)
                .font(.system(size: TextSize.lg, design: .rounded))
                .focused($focused)
                .padding(Space.s3)
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Abbrechen") { dismiss() } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Fertig") {
                            onSave(text)
                            dismiss()
                        }
                        .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !canDelete)
                    }
                    if canDelete {
                        ToolbarItem(placement: .bottomBar) {
                            Button("Textfeld löschen", role: .destructive) {
                                onDelete()
                                dismiss()
                            }
                        }
                    }
                }
        }
        .onAppear {
            text = initial
            focused = true
        }
    }
}

/// Verbindung zwischen Heft-Leiste (SwiftUI) und Leinwand: Modi, Auswahl und offene Blätter.
@MainActor @Observable
final class HeftCanvasLink {
    var selection: HeftSelectLayer.Item?
    /// Textfeld wird geschrieben bzw. bearbeitet.
    var textEdit: HeftTextEdit?
    /// Rückgängig/Wiederholen möglich (Knöpfe der Werkzeug-Pille).
    var canUndo = false
    var canRedo = false
    /// Mit dem Lasso ausgewählte Elemente; enthält Bilder/Textfelder; Einfügen über Kern-Zwischenablage möglich.
    var lassoCount = 0
    var lassoHasObjects = false
    var canPaste = false
    @ObservationIgnored weak var coordinator: HeftCanvas.Coordinator?
}

/// Textfeld im Blatt `HeftTextSheet`: `id` nil = neues Feld.
struct HeftTextEdit: Identifiable {
    var textId: String?
    var text: String
    var id: String { textId ?? "new" }
}
