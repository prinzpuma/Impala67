import PDFKit
import SwiftUI
import UIKit
import VisionKit

/// Bilder, Fotos, Scans und PDFs ins Heft holen, wie heft-import.js der PWA:
/// - „Bild hinzufügen“/„Bild aufnehmen“: auf die aktuelle Seite, höchstens 70 % der Seite, mittig
///   (`insertImageFile`, längere Seite 1400 px).
/// - „Bild als Seite“, „PDF oder Bild importieren“, „Dokument scannen“: je Bild bzw. PDF-Seite eine neue
///   Seite im Format des Bildes (`heftAddBackgroundPage`; 1800 px, JPEG 0,78). Eingebetteter
///   PDF-Text wird als Texterkennung der Seite übernommen (ab 20 Zeichen), damit die Suche ihn findet.
@MainActor
enum HeftImport {
    nonisolated static let insertMaxEdge: CGFloat = 1400
    nonisolated static let pageMaxEdge: CGFloat = 2400
    nonisolated static let jpegQuality: CGFloat = 0.82

    /// Bild auf die Seite `heftPageId` legen; liefert die Bild-ID.
    @discardableResult
    static func insertImage(core: ImpalaCore, pageId: String, heftPageId: String, image: UIImage) -> String? {
        guard let page = attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: heftPageId) }),
              let (data, size) = jpeg(image, maxEdge: insertMaxEdge) else { return nil }
        let sw = Double(size.width), sh = Double(size.height)
        let k = min(page.width * 0.7 / sw, page.height * 0.7 / sh, 1)
        let w = sw * k, h = sh * k
        return attempt("heftAddImage", { try core.heftAddImage(
            pageId: pageId, heftPageId: heftPageId, bytes: data, mime: "image/jpeg",
            x: (page.width - w) / 2, y: (page.height - h) / 2, w: w, h: h
        ) })?.ids.first
    }

    // funktion: heft.seitenhintergrund
    /// Neue Seite im Format von `image` an Stelle `at` (nil = am Ende). Das Bild wird Seitenhintergrund
    /// (liegt fest, wie in der PWA); `text`: eingebetteter PDF-Text. Liefert die Seiten-ID.
    @discardableResult
    nonisolated static func addImagePage(core: ImpalaCore, pageId: String, image: UIImage, at: Int?, text: String? = nil) -> String? {
        guard let (data, size) = jpeg(image, maxEdge: pageMaxEdge) else { return nil }
        let pageText = text.flatMap { $0.count >= 20 ? $0 : nil }
        return attempt("heftAddBackgroundPage", { try core.heftAddBackgroundPage(
            pageId: pageId, at: at.map { UInt32($0) }, bytes: data, mime: "image/jpeg",
            width: Double(size.width), height: Double(size.height), ocr: pageText
        ) })
    }

    /// Dateien aus dem Dateiimporter: PDFs seitenweise, Bilder je als Seite, ab Stelle `at`.
    /// Liefert die ID der letzten neuen Seite. Rendern dauert je Seite: aus einem Hintergrund-Task rufen.
    nonisolated static func importFiles(core: ImpalaCore, pageId: String, urls: [URL], at: Int?) -> String? {
        var next = at
        var last: String?
        let before = core.heftPageIds(pageId: pageId)
        defer { if last != nil, before.count == 1 { removeIfBlank(core: core, pageId: pageId, heftPageId: before[0]) } }
        for url in urls {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            if url.pathExtension.lowercased() == "pdf" {
                guard let doc = PDFDocument(url: url) else { continue }
                for i in 0..<doc.pageCount {
                    // Je Seite aufräumen: Ein gerendertes Bild belegt gut 15 MB.
                    let id = autoreleasepool { () -> String? in
                        guard let p = doc.page(at: i), let img = render(p) else { return nil }
                        return addImagePage(core: core, pageId: pageId, image: img, at: next, text: p.string.map(cleanText))
                    }
                    if let id {
                        last = id
                        next = next.map { $0 + 1 }
                    }
                }
            } else if let data = try? Data(contentsOf: url), let img = UIImage(data: data) {
                if let id = addImagePage(core: core, pageId: pageId, image: img, at: next) {
                    last = id
                    next = next.map { $0 + 1 }
                }
            }
        }
        return last
    }

    /// „Als neue Notiz-Seite(n)“: je PDF eine Seite (`import_pdf_page` im Kern). Liefert die letzte neue
    /// Seite, `nil`, sobald eine Datei nicht lesbar war.
    nonisolated static func importNotes(core: ImpalaCore, urls: [URL]) -> String? {
        var last: String?
        var ok = true
        for url in urls {
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            if let data = try? Data(contentsOf: url),
               let id = attempt("importPdf", { try core.importPdf(name: url.lastPathComponent, bytes: data) }) {
                last = id
            } else {
                ok = false
            }
        }
        return ok ? last : nil
    }

    /// Neues Heft (nur eine leere Seite): Die Vorlagen ersetzen diese Seite (wie heft-import.js).
    nonisolated private static func removeIfBlank(core: ImpalaCore, pageId: String, heftPageId: String) {
        guard let pg = attempt("heftPage", { try core.heftPage(pageId: pageId, heftPageId: heftPageId) }),
              pg.strokes.isEmpty, pg.images.isEmpty, pg.texts.isEmpty else { return }
        _ = attempt("heftRemovePage", { try core.heftRemovePage(pageId: pageId, heftPageId: heftPageId) })
    }

    /// Gescannte Seiten (VisionKit, schon entzerrt) als randlose Seiten ab `at`.
    nonisolated static func addScans(core: ImpalaCore, pageId: String, scan: DocumentScan, at: Int?) -> String? {
        var next = at
        var last: String?
        for i in 0..<scan.count {
            // Je Seite holen und aufräumen: Ein Kamerabild belegt gut 40 MB.
            if let id = autoreleasepool(invoking: { addImagePage(core: core, pageId: pageId, image: scan.image(i), at: next) }) {
                last = id
                next = next.map { $0 + 1 }
            }
        }
        return last
    }

    /// PDF-Seite weiß hinterlegt rendern, längere Seite höchstens 1800 px (höchstens dreifach vergrößert).
    nonisolated private static func render(_ page: PDFPage) -> UIImage? {
        // Sichtbarer Ausschnitt wie in PWA und Android. `draw` dreht gedrehte Seiten selbst, `bounds` nicht:
        // Ohne den Tausch wären quer gescannte PDFs abgeschnitten.
        var box = page.bounds(for: .cropBox).size
        if page.rotation % 180 != 0 { box = CGSize(width: box.height, height: box.width) }
        guard box.width > 0, box.height > 0 else { return nil }
        let k = min(4, pageMaxEdge / max(box.width, box.height))
        let size = CGSize(width: (box.width * k).rounded(), height: (box.height * k).rounded())
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        return UIGraphicsImageRenderer(size: size, format: format).image { ctx in
            UIColor.white.setFill()
            ctx.fill(CGRect(origin: .zero, size: size))
            ctx.cgContext.translateBy(x: 0, y: size.height)
            ctx.cgContext.scaleBy(x: k, y: -k)
            page.draw(with: .cropBox, to: ctx.cgContext)
        }
    }

    /// Text wie `cleanOcrText`: Leerraum je Zeile zusammenfassen, leere Zeilen weg.
    nonisolated private static func cleanText(_ s: String) -> String {
        s.components(separatedBy: .newlines)
            .map { $0.split(whereSeparator: \.isWhitespace).joined(separator: " ") }
            .filter { !$0.isEmpty }
            .joined(separator: "\n")
    }

    /// Weiß hinterlegtes JPEG mit höchstens `maxEdge` Pixeln an der längeren Seite und dessen Größe.
    nonisolated static func jpeg(_ image: UIImage, maxEdge: CGFloat) -> (Data, CGSize)? {
        let px = CGSize(width: image.size.width * image.scale, height: image.size.height * image.scale)
        guard px.width > 0, px.height > 0 else { return nil }
        let k = min(1, maxEdge / max(px.width, px.height))
        let size = CGSize(width: max(1, (px.width * k).rounded()), height: max(1, (px.height * k).rounded()))
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        format.opaque = true
        let out = UIGraphicsImageRenderer(size: size, format: format).image { ctx in
            UIColor.white.setFill()
            ctx.fill(CGRect(origin: .zero, size: size))
            image.draw(in: CGRect(origin: .zero, size: size))
        }
        guard let data = out.jpegData(compressionQuality: jpegQuality) else { return nil }
        return (data, size)
    }
}

/// Fertiger Scan. Die Seiten werden einzeln geholt: Alle auf einmal als Bild im Speicher beendeten bei
/// längeren Dokumenten die App.
struct DocumentScan: @unchecked Sendable {
    fileprivate let scan: VNDocumentCameraScan
    var count: Int { scan.pageCount }
    func image(_ i: Int) -> UIImage { scan.imageOfPage(at: i) }
}

/// „Dokument scannen“: Dokumentenkamera von VisionKit (Kanten finden, entzerren, mehrere Seiten).
struct DocumentScanner: UIViewControllerRepresentable {
    /// `nil`: abgebrochen oder gescheitert.
    let onDone: (DocumentScan?) -> Void

    static var isAvailable: Bool { VNDocumentCameraViewController.isSupported }

    func makeCoordinator() -> Coordinator { Coordinator(onDone) }

    func makeUIViewController(context: Context) -> VNDocumentCameraViewController {
        let vc = VNDocumentCameraViewController()
        vc.delegate = context.coordinator
        return vc
    }

    func updateUIViewController(_ vc: VNDocumentCameraViewController, context: Context) {}

    final class Coordinator: NSObject, VNDocumentCameraViewControllerDelegate {
        let onDone: (DocumentScan?) -> Void
        init(_ onDone: @escaping (DocumentScan?) -> Void) { self.onDone = onDone }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFinishWith scan: VNDocumentCameraScan) {
            onDone(DocumentScan(scan: scan))
        }

        func documentCameraViewControllerDidCancel(_ controller: VNDocumentCameraViewController) { onDone(nil) }

        func documentCameraViewController(_ controller: VNDocumentCameraViewController, didFailWithError error: Error) { onDone(nil) }
    }
}

/// „Bild aufnehmen“: Kamera (`UIImagePickerController`, ein Foto).
struct CameraPicker: UIViewControllerRepresentable {
    let onDone: (UIImage?) -> Void

    static var isAvailable: Bool { UIImagePickerController.isSourceTypeAvailable(.camera) }

    func makeCoordinator() -> Coordinator { Coordinator(onDone) }

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let vc = UIImagePickerController()
        vc.sourceType = .camera
        vc.delegate = context.coordinator
        return vc
    }

    func updateUIViewController(_ vc: UIImagePickerController, context: Context) {}

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let onDone: (UIImage?) -> Void
        init(_ onDone: @escaping (UIImage?) -> Void) { self.onDone = onDone }

        func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
            onDone(info[.originalImage] as? UIImage)
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { onDone(nil) }
    }
}
