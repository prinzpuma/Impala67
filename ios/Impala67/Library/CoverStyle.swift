import SwiftUI
import UIKit

/// Cover-Farben der PWA (`COVER_PRESETS`) für die Auswahl.
/// Auf dem Regal macht `CoverLook` daraus je Heft ein ruhiges, mattes Cover.
enum HeftCover {
    static let presets = ["sunset", "ocean", "forest", "grape", "mono"]

    static func colors(_ name: String) -> [Color] {
        let pair: (UInt32, UInt32) = switch name {
        case "sunset": (0xFF9A4D, 0xFF5F6D)
        case "ocean": (0x2B5876, 0x4E4376)
        case "forest": (0x134E5E, 0x71B280)
        case "grape": (0x6A11CB, 0x2575FC)
        default: (0x3A3A3A, 0x101010)
        }
        return [Color(uiColor: UIColor(hex: pair.0)), Color(uiColor: UIColor(hex: pair.1))]
    }
}

/// Je Heft eigenes Cover wie `coverLook` in web/library.js (FNV-1a 32-Bit):
/// gedämpfte Farbtöne, feine Muster (0…4) und optionales Gummiband. Gleiche ID = gleiches Cover.
struct CoverLook {
    let top: Color
    let bottom: Color
    let pattern: Int
    let band: Bool

    private static let hues: [String: Int] = [
        "sunset": 18,
        "ocean": 214,
        "forest": 148,
        "grape": 282,
    ]

    init(_ p: PageSummary) {
        let s = p.id.isEmpty ? p.title : p.id
        var h: UInt32 = 2166136261
        for c in s.utf16 {
            h = (h ^ UInt32(c)) &* 16777619
        }
        let hue: Int
        let sat: Int
        let light: Int
        if p.cover == "mono" {
            hue = 220
            sat = 6
            light = 22 + Int((h &>> 10) % 8)
        } else {
            if let base = Self.hues[p.cover] {
                hue = base + Int(h % 29) - 14
            } else {
                hue = Int((h &* 47) % 360)
            }
            sat = 20 + Int((h &>> 6) % 14)
            light = 28 + Int((h &>> 10) % 10)
        }
        top = Shelf.hsl(Double(hue), Double(sat) / 100, Double(light + 5) / 100)
        bottom = Shelf.hsl(Double(hue), Double(sat) / 100, Double(light - 6) / 100)
        pattern = Int((h &>> 14) % 5)
        band = (h &>> 21) % 3 == 0
    }
}

/// Modernes Notizbuch-Cover im GoodNotes-6-Stil (`libCoverHtml` in web/library.js):
/// feiner 10-pt-Buchfalz links, matte Fläche mit Muster und zentrierter Banderole oder randloses Foto.
struct NotebookCover: View {
    @Environment(\.colorScheme) private var colorScheme
    let page: PageSummary
    var height: CGFloat = 244

    private var bookShape: UnevenRoundedRectangle {
        UnevenRoundedRectangle(
            topLeadingRadius: 5,
            bottomLeadingRadius: 5,
            bottomTrailingRadius: 14,
            topTrailingRadius: 14,
            style: .continuous
        )
    }

    var body: some View {
        let look = CoverLook(page)
        GeometryReader { g in
            let w = g.size.width
            let h = g.size.height
            let spineW: CGFloat = 15
            let coverW = max(0, w - 8)
            ZStack(alignment: .leading) {
                // Hintergrundverlauf 155° über das ganze Buch
                LinearGradient(
                    colors: [look.top, look.bottom],
                    startPoint: UnitPoint(x: 0.29, y: 0.05),
                    endPoint: UnitPoint(x: 0.71, y: 0.95)
                )

                if let img = page.coverImg {
                    CoverImage(id: img)
                        .frame(width: w, height: h)
                        .clipped()
                    LinearGradient(
                        stops: [
                            .init(color: .white.opacity(0.12), location: 0),
                            .init(color: .clear, location: 0.42),
                            .init(color: .black.opacity(0.12), location: 1),
                        ],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                } else {
                    CoverPattern(kind: look.pattern)
                        .frame(width: w, height: h)

                    if look.band {
                        HStack(spacing: 0) {
                            LinearGradient(
                                colors: [.black.opacity(0.26), .black.opacity(0.16)],
                                startPoint: .leading,
                                endPoint: .trailing
                            )
                            .frame(width: 7)
                            Color.white.opacity(0.07)
                                .frame(width: 1)
                        }
                        .offset(x: w * 0.89 - 7)
                    }

                    CoverLabel(title: Self.short(page.title))
                        .padding(.vertical, h * 0.18)
                        .padding(.horizontal, coverW * 0.12)
                        .frame(width: coverW, height: h, alignment: .center)
                        .offset(x: 8)
                }

                // Farbiger Buchfalz als lichtdurchlässiges Overlay (15 pt, GoodNotes-6-Stil)
                LinearGradient(
                    stops: [
                        .init(color: .black.opacity(0.28), location: 0),
                        .init(color: .black.opacity(0.10), location: 0.56),
                        .init(color: .black.opacity(0.28), location: 0.72),
                        .init(color: .white.opacity(0.18), location: 0.82),
                        .init(color: .clear, location: 1),
                    ],
                    startPoint: .leading,
                    endPoint: .trailing
                )
                .frame(width: spineW, height: h)

                // Feiner oberer Lichtglanz auf dem Einband
                VStack {
                    Color.white.opacity(0.16).frame(height: 1)
                    Spacer(minLength: 0)
                }
            }
        }
        .frame(height: height)
        .clipShape(bookShape)
        .overlay(
            bookShape.stroke(
                colorScheme == .dark ? Color.white.opacity(0.10) : Color.black.opacity(0.08),
                lineWidth: 1
            )
        )
        .shadow(
            color: colorScheme == .dark
                ? .black.opacity(0.46)
                : Color(red: 40 / 255, green: 32 / 255, blue: 20 / 255, opacity: 0.22),
            radius: colorScheme == .dark ? 11 : 9,
            y: colorScheme == .dark ? 10 : 8
        )
    }

    static func short(_ title: String) -> String {
        let t = title.trimmingCharacters(in: .whitespaces)
        if t.isEmpty { return "Ohne Titel" }
        return t.count > 34 ? String(t.prefix(34)) + "…" : t
    }
}

/// Ruhige Cover-Banderole im GoodNotes-6-Stil (`.lib-cover-label`):
/// helles Papier im Hellmodus, warmes Papier im Dunkelmodus, keine Doppelrahmen-Linien.
struct CoverLabel: View {
    @Environment(\.colorScheme) private var colorScheme
    let title: String

    private var fill: Color {
        if colorScheme == .dark {
            Color(red: 236 / 255, green: 233 / 255, blue: 226 / 255, opacity: 0.90)
        } else {
            Color.white.opacity(0.92)
        }
    }

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
        Text(title)
            .font(.system(size: TextSize.xs, weight: .semibold))
            .tracking(-0.005 * TextSize.xs)
            .foregroundStyle(Color(uiColor: UIColor(hex: 0x1D1F24)))
            .multilineTextAlignment(.center)
            .lineSpacing(2)
            .lineLimit(3)
            .frame(maxWidth: .infinity)
            .padding(12)
            .background(fill, in: shape)
            .overlay(alignment: .top) {
                shape.stroke(.white.opacity(0.5), lineWidth: 1)
                    .mask(
                        LinearGradient(colors: [.white, .clear], startPoint: .top, endPoint: .center)
                    )
            }
            .shadow(color: .black.opacity(0.18), radius: 7, y: 4)
    }
}

/// Die fünf matten Cover-Muster (`.lib-cover.pat-0…4` in library.css).
struct CoverPattern: View {
    let kind: Int

    var body: some View {
        Canvas { ctx, size in
            let w = size.width
            let h = size.height
            switch kind {
            case 1:
                var p = Path()
                let r: CGFloat = 1.1
                for y in stride(from: CGFloat(8), to: h, by: 16) {
                    for x in stride(from: CGFloat(8), to: w, by: 16) {
                        p.addEllipse(in: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r))
                    }
                }
                ctx.fill(p, with: .color(.white.opacity(0.09)))
            case 2:
                var p = Path()
                for x in stride(from: CGFloat(0), to: w, by: 16) { p.addRect(CGRect(x: x, y: 0, width: 1, height: h)) }
                for y in stride(from: CGFloat(0), to: h, by: 16) { p.addRect(CGRect(x: 0, y: y, width: w, height: 1)) }
                ctx.fill(p, with: .color(.white.opacity(0.055)))
            case 3:
                ctx.fill(
                    Path(CGRect(x: 0, y: h * 0.74, width: w, height: h * 0.10)),
                    with: .color(.black.opacity(0.14))
                )
            case 4:
                let r = max(w, h) * 0.42
                ctx.fill(
                    Path(ellipseIn: CGRect(x: w * 0.85 - r, y: h * 0.90 - r, width: 2 * r, height: 2 * r)),
                    with: .color(.white.opacity(0.09))
                )
            default:
                let grad = Gradient(stops: [
                    .init(color: .white.opacity(0.05), location: 0),
                    .init(color: .clear, location: 0.40),
                    .init(color: .black.opacity(0.08), location: 1),
                ])
                ctx.fill(
                    Path(CGRect(origin: .zero, size: size)),
                    with: .linearGradient(grad, startPoint: .zero, endPoint: CGPoint(x: 0, y: h))
                )
            }
        }
        .allowsHitTesting(false)
    }
}

// MARK: Eigenes Cover-Bild

/// Lädt ein Cover-Bild (`coverImg`, Blob `cover:…`) aus dem Kern, verkleinert es für die Anzeige und merkt es
/// sich. Blob-IDs ändern sich nie (neues Bild = neue ID), deshalb darf der Zwischenspeicher bleiben.
enum CoverImages {
    static let cache = NSCache<NSString, UIImage>()

    /// Auf höchstens `maxSide` Punkte verkleinern (Seitenverhältnis bleibt, Ausrichtung wird übernommen).
    static func resized(_ img: UIImage, maxSide: CGFloat) -> UIImage {
        let s = min(1, maxSide / max(img.size.width, img.size.height, 1))
        let size = CGSize(width: max(1, (img.size.width * s).rounded()), height: max(1, (img.size.height * s).rounded()))
        let format = UIGraphicsImageRendererFormat.default()
        format.scale = 1
        return UIGraphicsImageRenderer(size: size, format: format).image { _ in img.draw(in: CGRect(origin: .zero, size: size)) }
    }

    /// Gewähltes Foto als JPEG für den Kern (höchstens 1600 px, damit der Sync klein bleibt).
    static func jpeg(_ data: Data) -> Data? {
        guard let img = UIImage(data: data) else { return nil }
        return resized(img, maxSide: 1600).jpegData(compressionQuality: 0.85)
    }
}

struct CoverImage: View {
    @Environment(ImpalaStore.self) private var store
    let id: String
    @State private var image: UIImage?

    init(id: String) {
        self.id = id
    }

    var body: some View {
        Group {
            if let shown = image ?? CoverImages.cache.object(forKey: id as NSString) {
                Image(uiImage: shown).resizable().scaledToFill()
            } else {
                Color.clear
            }
        }
        // Fehlt das Bild noch (Sync lädt es nach), bei jeder fremden Änderung erneut versuchen.
        .task(id: "\(id)|\(image == nil ? store.remoteRevision : -1)") {
            if image != nil { return }
            if let hit = CoverImages.cache.object(forKey: id as NSString) {
                image = hit
                return
            }
            let core = store.core, id = id
            let loaded = await Task.detached(priority: .utility) { () -> UIImage? in
                guard let file = attempt("file", { try core.file(id: id) }) ?? nil, let img = UIImage(data: file.bytes) else { return nil }
                return CoverImages.resized(img, maxSide: 640)
            }.value
            if let loaded {
                CoverImages.cache.setObject(loaded, forKey: id as NSString)
                image = loaded
            }
        }
    }
}
