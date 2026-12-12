import SwiftUI
import UIKit

/// Farben und Maße des GoodNotes-Regals wie `web/css/shelf.css` und `web/css/tokens.css`:
/// folgen dem gewählten Thema und Dunkel-Stil (neutral, kein Holzbraun).
enum Shelf {
    /// `--gn-wood-top`: 14 % Textfarbe in `panel`.
    static var woodTop: Color {
        Color(uiColor: UIColor { t in
            if t.userInterfaceStyle == .dark {
                let s = AppDarkStyle.current
                return UIColor(Shelf.mix(s.textHex, s.panelHex, 0.14))
            }
            return UIColor(Shelf.mix(0x1D1C1A, 0xFFFFFF, 0.14))
        })
    }

    /// `--gn-wood`: 8 % Textfarbe in `panel`.
    static var wood: Color {
        Color(uiColor: UIColor { t in
            if t.userInterfaceStyle == .dark {
                let s = AppDarkStyle.current
                return UIColor(Shelf.mix(s.textHex, s.panelHex, 0.08))
            }
            return UIColor(Shelf.mix(0x1D1C1A, 0xFFFFFF, 0.08))
        })
    }

    static let ledge: CGFloat = 10

    /// `color-mix(in srgb, a t, b)`.
    static func mix(_ a: UInt32, _ b: UInt32, _ t: Double) -> Color {
        func ch(_ v: UInt32, _ s: UInt32) -> Double { Double((v >> s) & 0xFF) / 255 }
        return Color(
            red: ch(a, 16) * t + ch(b, 16) * (1 - t),
            green: ch(a, 8) * t + ch(b, 8) * (1 - t),
            blue: ch(a, 0) * t + ch(b, 0) * (1 - t)
        )
    }

    /// CSS `hsl()` (Farbton in Grad, Sättigung und Helligkeit 0…1).
    static func hsl(_ h: Double, _ s: Double, _ l: Double) -> Color {
        let c = (1 - abs(2 * l - 1)) * s
        let hp = (h.truncatingRemainder(dividingBy: 360) + 360).truncatingRemainder(dividingBy: 360) / 60
        let x = c * (1 - abs(hp.truncatingRemainder(dividingBy: 2) - 1))
        let (r, g, b): (Double, Double, Double) = switch Int(hp) {
        case 0: (c, x, 0)
        case 1: (x, c, 0)
        case 2: (0, c, x)
        case 3: (0, x, c)
        case 4: (x, 0, c)
        default: (c, 0, x)
        }
        let m = l - c / 2
        return Color(red: r + m, green: g + m, blue: b + m)
    }
}

/// Maße des Regals je Breite (`shelf.css`: schmal ≤ 600, Standard, breit ≥ 1800).
struct ShelfMetrics: Equatable {
    var book: CGFloat = 244
    var folder: CGFloat = 152
    var row: CGFloat = 314
    var rowGap: CGFloat = 32
    var gap: CGFloat = 32
    var columns = 1
    var cell: CGFloat = 176
    var narrow = false

    init(width: CGFloat = 0) {
        let minCell: CGFloat
        if width > 0 && width <= 600 {
            narrow = true
            book = 176
            folder = 108
            row = 244
            rowGap = 20
            gap = 16
            minCell = 104
        } else if width >= 1800 {
            book = 268
            folder = 168
            row = 340
            rowGap = 36
            gap = 36
            minCell = 194
        } else {
            minCell = 176
        }
        let avail = max(width, minCell)
        columns = max(1, Int((avail + gap) / (minCell + gap)))
        cell = (avail - gap * CGFloat(columns - 1)) / CGFloat(columns)
    }
}

// MARK: Ordner, Brett, Deko

/// Moderner GoodNotes-6 / iPadOS-Ordner (`.lib-folder` in shelf.css):
/// matte Rückwand mit Lasche, abgerundete Vorderseite, kein Namensschild auf dem Ordner.
struct FolderVisual: View {
    @Environment(\.colorScheme) private var colorScheme
    let tone: UInt32

    var body: some View {
        GeometryReader { g in
            let w = g.size.width
            let h = g.size.height
            let back = Shelf.mix(tone, 0x0F131A, 0.74)
            let frontShape = UnevenRoundedRectangle(
                topLeadingRadius: 10,
                bottomLeadingRadius: 14,
                bottomTrailingRadius: 14,
                topTrailingRadius: 14,
                style: .continuous
            )
            ZStack(alignment: .topLeading) {
                // Lasche oben links
                UnevenRoundedRectangle(
                    topLeadingRadius: 10,
                    bottomLeadingRadius: 0,
                    bottomTrailingRadius: 0,
                    topTrailingRadius: 12,
                    style: .continuous
                )
                .fill(back)
                .frame(width: w * 0.42, height: 22)
                .offset(y: 4)

                // Rückwand ab 16 pt
                UnevenRoundedRectangle(
                    topLeadingRadius: 6,
                    bottomLeadingRadius: 14,
                    bottomTrailingRadius: 14,
                    topTrailingRadius: 14,
                    style: .continuous
                )
                .fill(back)
                .frame(width: w, height: max(0, h - 16))
                .offset(y: 16)

                // Vorderseite ab 28 pt, Verlauf 170°
                frontShape
                    .fill(
                        LinearGradient(
                            colors: [Shelf.mix(tone, 0xFFFFFF, 0.88), Color(uiColor: UIColor(hex: tone))],
                            startPoint: UnitPoint(x: 0.41, y: 0),
                            endPoint: UnitPoint(x: 0.59, y: 1)
                        )
                    )
                    .overlay(alignment: .top) {
                        frontShape.stroke(.white.opacity(0.24), lineWidth: 1)
                            .mask(
                                LinearGradient(colors: [.white, .clear], startPoint: .top, endPoint: UnitPoint(x: 0.5, y: 0.18))
                            )
                    }
                    .shadow(color: .black.opacity(0.16), radius: 2, y: -1)
                    .frame(width: w, height: max(0, h - 28))
                    .offset(y: 28)
            }
        }
        .compositingGroup()
        .shadow(
            color: colorScheme == .dark
                ? .black.opacity(0.36)
                : Color(red: 40 / 255, green: 32 / 255, blue: 20 / 255, opacity: 0.20),
            radius: colorScheme == .dark ? 11 : 9,
            y: colorScheme == .dark ? 12 : 10
        )
    }

    /// Farbton je Ordner exakt wie `folder_tone` im Rust-Kern (UTF-16-Hash über die ID, sechs Töne).
    static func tone(_ key: String) -> UInt32 {
        // Reihenfolge wie FOLDER_TONES: sky, mint, lilac, sand, rose, slate
        let tones: [UInt32] = [0x5F7EA1, 0x5A8A70, 0x7B6C94, 0x9C825A, 0x9C6B6B, 0x646C78]
        var h: UInt32 = 0
        for c in key.utf16 {
            h = h &* 31 &+ UInt32(c)
        }
        return tones[Int(h % UInt32(tones.count))]
    }
}

/// Dezentes Regalbrett unter jeder Zeile: 2 pt Oberkante, Brett (`ledge`), weicher Schatten 10 pt.
struct ShelfBoard: View {
    var body: some View {
        VStack(spacing: 0) {
            Shelf.woodTop.frame(height: 2)
            Shelf.wood.frame(height: Shelf.ledge - 2)
            LinearGradient(colors: [.black.opacity(0.16), .clear], startPoint: .top, endPoint: .bottom)
                .frame(height: 10)
        }
        .allowsHitTesting(false)
    }
}

/// Deko am Ende des letzten Bretts: Topfpflanze oder Bücherstapel (Zeichnungen aus shelf.css, 80 × 100).
struct ShelfDeco: View {
    let books: Bool

    var body: some View {
        Canvas { ctx, size in
            var c = ctx
            let s = size.width / 80
            c.translateBy(x: 0, y: size.height - 100 * s)
            c.scaleBy(x: s, y: s)
            func fill(_ p: Path, _ hex: UInt32) { c.fill(p, with: .color(Color(uiColor: UIColor(hex: hex)))) }
            func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat = 0) -> Path {
                Path(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerRadius: r)
            }
            if books {
                fill(rect(8, 84, 64, 16, 2.5), 0x7F98B4); fill(rect(60, 87, 12, 10), 0xFBF7EE)
                fill(rect(14, 69, 54, 15, 2.5), 0xC48E84); fill(rect(14, 72, 11, 9), 0xFBF7EE)
                fill(rect(11, 56, 52, 13, 2.5), 0xCFA970); fill(rect(52, 59, 11, 7), 0xFBF7EE)
                fill(Path(ellipseIn: CGRect(x: 26, y: 32, width: 24, height: 24)), 0xC98562)
                fill(Path { p in
                    p.move(to: CGPoint(x: 38, y: 32))
                    p.addCurve(to: CGPoint(x: 46, y: 16), control1: CGPoint(x: 36, y: 24), control2: CGPoint(x: 40, y: 18))
                    p.addCurve(to: CGPoint(x: 38, y: 32), control1: CGPoint(x: 45, y: 23), control2: CGPoint(x: 43, y: 28))
                }, 0x6F9A6A)
            } else {
                fill(Path { p in
                    p.move(to: CGPoint(x: 12, y: 30))
                    p.addCurve(to: CGPoint(x: 40, y: 66), control1: CGPoint(x: 14, y: 46), control2: CGPoint(x: 24, y: 58))
                    p.addCurve(to: CGPoint(x: 12, y: 30), control1: CGPoint(x: 38, y: 44), control2: CGPoint(x: 26, y: 34))
                }, 0x6F9A6A)
                fill(Path { p in
                    p.move(to: CGPoint(x: 40, y: 66))
                    p.addCurve(to: CGPoint(x: 68, y: 22), control1: CGPoint(x: 42, y: 40), control2: CGPoint(x: 54, y: 26))
                    p.addCurve(to: CGPoint(x: 40, y: 66), control1: CGPoint(x: 68, y: 42), control2: CGPoint(x: 56, y: 58))
                }, 0x85B07C)
                fill(Path { p in
                    p.move(to: CGPoint(x: 40, y: 68))
                    p.addCurve(to: CGPoint(x: 42, y: 12), control1: CGPoint(x: 36, y: 48), control2: CGPoint(x: 38, y: 28))
                    p.addCurve(to: CGPoint(x: 40, y: 68), control1: CGPoint(x: 50, y: 30), control2: CGPoint(x: 48, y: 52))
                }, 0x5D8A5C)
                fill(Path { p in
                    p.move(to: CGPoint(x: 25, y: 66))
                    p.addLine(to: CGPoint(x: 55, y: 66))
                    p.addLine(to: CGPoint(x: 51, y: 100))
                    p.addLine(to: CGPoint(x: 29, y: 100))
                    p.closeSubpath()
                }, 0xC98562)
                fill(rect(21, 60, 38, 9, 3), 0xD99A76)
            }
        }
        .shadow(color: .black.opacity(0.2), radius: 1, y: 2)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
