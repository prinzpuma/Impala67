import SwiftUI
import UIKit

/// Blätter-Mappe (`.hv-tray`): die zuletzt bearbeiteten Seiten als Blätter. Zeigen (Trackpad, Stift) oder
/// seitlich darüberwischen hebt ein Blatt an und beschriftet die Mappe; Antippen öffnet die Seite.
// funktion: lernen.startseite-mappe
struct HomeTray: View {
    let sheets: [HomeSheet]
    let width: CGFloat
    let height: CGFloat
    let compact: Bool
    let onOpen: (String) -> Void
    /// Angehobenes Blatt; gilt, solange vorn dieselbe Seite liegt.
    @State private var up: String?
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion

    private static let left: CGFloat = 24
    private var sheetSize: CGSize { CGSize(width: (height - 46) * 0.72, height: height - 46) }
    private var step: CGFloat { (width - 2 * Self.left - sheetSize.width) / 6 }

    var body: some View {
        let raised = sheets.firstIndex { $0.page.id == up } ?? 0
        ZStack(alignment: .topLeading) {
            Impala.text.opacity(0.06)
            ForEach(Array(sheets.enumerated()), id: \.element.page.id) { i, sheet in
                Button { onOpen(sheet.page.id) } label: { SheetFace(sheet: sheet, size: sheetSize) }
                    .buttonStyle(.plain)
                    .onHover { if $0 { up = sheet.page.id } }
                    .accessibilityLabel(PageStyle.title(sheet.page))
                    .offset(x: Self.left + CGFloat(i) * step, y: 28 - (i == raised ? 14 : 0))
            }
            .animation(systemReduceMotion || AppMotion.isReduced ? nil : .easeOut(duration: 0.22), value: raised)
            if let sheet = sheets[safe: raised] {
                VStack(spacing: 0) {
                    Spacer(minLength: 0)
                    TrayLip(sheet: sheet, compact: compact) { onOpen(sheet.page.id) }
                }
            }
        }
        .frame(width: width, height: height)
        .clipShape(RoundedRectangle(cornerRadius: Radius.xl, style: .continuous))
        .gesture(HorizontalPan { x in
            let i = min(max(Int((x - Self.left) / max(step, 1)), 0), sheets.count - 1)
            up = sheets[safe: i]?.page.id
        })
        .onChange(of: sheets.first?.page.id) { _, _ in up = nil }
    }
}

/// Leere Mappe (`.hv-tray-empty`); die Startseite legt das Menü „Neue Seite“ darüber.
struct EmptyTray: View {
    let width: CGFloat
    let height: CGFloat

    var body: some View {
        VStack(spacing: Space.s2) {
            Text("Erste Seite anlegen").font(.system(size: TextSize.lg, weight: .semibold)).foregroundStyle(Impala.text)
            Text("Hier liegen später deine zuletzt bearbeiteten Seiten.")
                .font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).multilineTextAlignment(.center)
        }
        .padding(Space.s4)
        .frame(width: width, height: height)
        .background(Impala.text.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.xl, style: .continuous))
        .contentShape(RoundedRectangle(cornerRadius: Radius.xl, style: .continuous))
    }
}

/// Ein Blatt: Farbstreifen des Fachs, darunter Heftseite, „PDF“ oder die ersten Textzeilen.
private struct SheetFace: View {
    let sheet: HomeSheet
    let size: CGSize

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
        ZStack(alignment: .topLeading) {
            if sheet.page.kind == .heft {
                Impala.paper
                HeftFace(sheet: sheet, size: size)
            } else {
                Impala.panel
                lines
            }
            Impala.fachColor(sheet.color).frame(height: 6)
        }
        .frame(width: size.width, height: size.height, alignment: .top)
        .clipShape(shape)
        .overlay(shape.stroke(Impala.edgeSoft, lineWidth: 1))
        .shadow(color: .black.opacity(0.18), radius: 7, y: 5)
        .contentShape(shape)
    }

    private var lines: some View {
        VStack(alignment: .leading, spacing: 5) {
            if sheet.page.pdfId != nil {
                Text("PDF").font(.system(size: TextSize.md, weight: .semibold))
            } else {
                let texts = sheet.excerpt.isEmpty ? ["Leere Seite"] : sheet.excerpt
                ForEach(Array(texts.enumerated()), id: \.offset) { _, line in
                    Text(line).font(.system(size: 10)).lineLimit(1)
                }
            }
        }
        .foregroundStyle(Impala.text2)
        .padding(.horizontal, Space.s3)
        .padding(.top, 20)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Zuletzt angesehene Seite eines Hefts als Bild, oben beginnend.
private struct HeftFace: View {
    let sheet: HomeSheet
    let size: CGSize
    @Environment(ImpalaStore.self) private var store
    @Environment(\.displayScale) private var displayScale
    @State private var image: UIImage?

    var body: some View {
        let index = sheet.lastPage
        Color.clear
            .overlay(alignment: .top) {
                if let image { Image(uiImage: image).resizable().aspectRatio(contentMode: .fill).frame(width: size.width) }
            }
            .task(id: "\(sheet.page.id)|\(index)|\(sheet.page.updated)|\(Int(size.width))") {
                let next = await HomeThumbnails.shared.image(
                    core: store.core, pageId: sheet.page.id, index: index, updated: sheet.page.updated, width: size.width, scale: displayScale
                )
                if !Task.isCancelled { image = next }
            }
    }
}

/// Rendert Heft-Vorschauen nacheinander (eine volle Seite dauert, und der Kern hat eine Sperre) und merkt sie
/// sich: Die Startseite wird bei jedem Tabwechsel neu gebaut.
private actor HomeThumbnails {
    static let shared = HomeThumbnails()
    private let cache = NSCache<NSString, UIImage>()

    init() { cache.countLimit = 16 }

    func image(core: ImpalaCore, pageId: String, index: Int, updated: String, width: CGFloat, scale: CGFloat) -> UIImage? {
        let key = "\(pageId)|\(index)|\(updated)|\(Int(width))" as NSString
        if let hit = cache.object(forKey: key) { return hit }
        guard !Task.isCancelled else { return nil }
        let ids = core.heftPageIds(pageId: pageId)
        guard let id = ids[safe: index] ?? ids.first,
              let image = HeftExport.renderPage(core: core, pageId: pageId, heftPageId: id, width: width, scale: scale, imagePixels: 512)
        else { return nil }
        cache.setObject(image, forKey: key)
        return image
    }
}

/// Vorderkante der Mappe (`.hv-lip`): Titel, Fach, Ort und Zeit des angehobenen Blatts.
private struct TrayLip: View {
    let sheet: HomeSheet
    let compact: Bool
    let onOpen: () -> Void

    var body: some View {
        Button(action: onOpen) {
            HStack(spacing: Space.s4) {
                VStack(alignment: .leading, spacing: 3) {
                    PageLabel(page: sheet.page, size: 19, weight: .semibold)
                    HStack(spacing: Space.s2) {
                        FachSwatch(color: sheet.color)
                        Text(sheet.meta).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                Text("Weitermachen").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.accent).fixedSize()
            }
            .padding(.horizontal, 24)
            .frame(maxWidth: .infinity)
            .frame(height: compact ? 62 : 78)
            .background(Impala.panel.shadow(.drop(color: .black.opacity(0.16), radius: 9, y: -4)))
            .overlay(alignment: .top) { Impala.edgeSoft.frame(height: 1) }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// Selbst gewähltes Seitensymbol und Titel (`title()` in home-view.js), einzeilig gekürzt.
struct PageLabel: View {
    let page: PageSummary
    let size: CGFloat
    let weight: Font.Weight

    var body: some View {
        HStack(spacing: 6) {
            if !page.icon.trimmingCharacters(in: .whitespaces).isEmpty { PageIcon(page: page, size: size * 0.85, defaultColor: Impala.text2) }
            Text(PageStyle.title(page)).font(.system(size: size, weight: weight)).foregroundStyle(Impala.text).lineLimit(1)
        }
    }
}

/// Farbpunkt eines Fachs (`.hv-swatch`).
struct FachSwatch: View {
    let color: UInt8
    var body: some View { RoundedRectangle(cornerRadius: 3).fill(Impala.fachColor(color)).frame(width: 10, height: 10) }
}

extension Impala {
    /// Fachfarbe aus der Nummer des Kerns (0 = ohne Fach).
    static func fachColor(_ n: UInt8) -> Color { fach[min(Int(n), fach.count - 1)] }
}

private extension HomeSheet {
    /// Zuletzt angesehene Heftseite, ab 0.
    @MainActor var lastPage: Int { min(max(0, HeftLastPage.index[page.id] ?? 0), max(1, Int(heftPages)) - 1) }

    /// „Mathematik, Seite 3 von 12, vor 5 Min.“
    @MainActor var meta: String {
        let place = page.kind == .heft ? "Seite \(lastPage + 1) von \(max(1, heftPages))" : page.pdfId != nil ? "PDF" : "Notiz"
        return [subject, place, HomeFormat.whenText(page.updated)].filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

/// Waagerechtes Wischen in einer senkrecht scrollenden Ansicht: beginnt nur bei seitlicher Bewegung, sonst scrollt
/// die Seite. `onEnd` kommt nach dem Loslassen, `cancelled` bei Abbruch durch das System.
struct HorizontalPan: UIGestureRecognizerRepresentable {
    let onMove: (CGFloat) -> Void
    var onEnd: (_ x: CGFloat, _ cancelled: Bool) -> Void = { _, _ in }

    init(_ onMove: @escaping (CGFloat) -> Void) { self.onMove = onMove }

    init(onMove: @escaping (CGFloat) -> Void, onEnd: @escaping (_ x: CGFloat, _ cancelled: Bool) -> Void) {
        self.onMove = onMove
        self.onEnd = onEnd
    }

    func makeCoordinator(converter: CoordinateSpaceConverter) -> Coordinator { Coordinator() }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = UIPanGestureRecognizer()
        pan.maximumNumberOfTouches = 1
        pan.delegate = context.coordinator
        return pan
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let x = context.converter.localLocation.x
        switch pan.state {
        case .began, .changed: onMove(x)
        case .ended: onEnd(x, false)
        case .cancelled, .failed: onEnd(x, true)
        default: break
        }
    }

    final class Coordinator: NSObject, UIGestureRecognizerDelegate {
        func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
            guard let pan = recognizer as? UIPanGestureRecognizer else { return true }
            let v = pan.velocity(in: pan.view)
            return abs(v.x) > abs(v.y)
        }
    }
}
