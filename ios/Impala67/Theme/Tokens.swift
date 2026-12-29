import SwiftUI
import UIKit

/// Farben der PWA (`web/css/tokens.css`), gleiche Werte wie `Tokens.kt` der Android-App.
/// Hell: warmgrauer Hintergrund mit weißem Papier; Dunkel: folgt dem gewählten `AppDarkStyle`.
// funktion: design.leseschrift-papier
enum Impala {
    static var panel: Color { dynamic(light: 0xFFFFFF) { ($0.panelHex, 1) } }
    static var bg0: Color { dynamic(light: 0xE4E1DA) { ($0.bg0Hex, 1) } }
    static var text: Color { dynamic(light: 0x1D1C1A) { ($0.textHex, $0.textAlpha) } }
    static var text2: Color { dynamic(light: 0x5F5D57) { ($0.text2Hex, $0.text2Alpha) } }
    /// Folgt der gewählten Akzentfarbe (Einstellungen → Darstellung).
    static var accent: Color {
        Color(uiColor: UIColor { traits in
            let cur = AppAccent.current
            return traits.userInterfaceStyle == .dark ? UIColor(hex: cur.darkHex) : UIColor(hex: cur.lightHex)
        })
    }
    static let danger = dynamic(light: 0xB8322D, dark: 0xEE7066)
    static let success = dynamic(light: 0x34784E, dark: 0x4ACA80)
    static let warn = dynamic(light: 0xC58A14, dark: 0xE8C65A)
    /// Schrift auf Akzentflächen.
    static let onAccent = dynamic(light: 0xFFFFFF, dark: 0x0F1114)
    static var edge: Color { dynamic(light: 0x3C321E, lightAlpha: 0.20) { ($0.edgeHex, $0.edgeAlpha) } }
    static var edgeSoft: Color { dynamic(light: 0x3C321E, lightAlpha: 0.11) { ($0.edgeSoftHex, $0.edgeSoftAlpha) } }
    /// Seitenleiste: im Hellen warmgrau #EFEDE8, dunkel aus dem gewählten Dunkel-Stil.
    static var sidebar: Color { dynamic(light: 0xEFEDE8) { ($0.sidebarHex, 1) } }
    static var surface: Color { dynamic(light: 0x3C321E, lightAlpha: 0.06) { ($0.surfaceHex, $0.surfaceAlpha) } }
    static var surfaceHover: Color { dynamic(light: 0x3C321E, lightAlpha: 0.08) { ($0.surfaceHex, $0.surfaceHoverAlpha) } }
    static var surfaceActive: Color { dynamic(light: 0x3C321E, lightAlpha: 0.14) { ($0.surfaceHex, $0.surfaceActiveAlpha) } }
    static var surfaceSubtle: Color { dynamic(light: 0x3C321E, lightAlpha: 0.04) { ($0.surfaceHex, 0.04) } }
    /// --accent-soft: dezente Akzentfläche (Heft-Kachel, Heft-Marke).
    static var accentSoft: Color { accent.opacity(0.14) }
    /// --selected: aktive Zeile, aktive Pille, aktiver Tab.
    static var activeTint: Color { accent.opacity(0.16) }
    /// --accent-border (Rückseite der Lernkarte, „Heute fällig“, aktiver Filter-Chip).
    static var accentBorder: Color { accent.opacity(0.36) }
    /// --seg-on: aktiver Knopf in einem Segment-Umschalter.
    static var segOn: Color {
        Color(uiColor: UIColor { traits in
            if traits.userInterfaceStyle == .dark {
                let s = AppDarkStyle.current
                func ch(_ v: UInt32, _ sh: UInt32) -> CGFloat { CGFloat((v >> sh) & 0xFF) / 255 }
                return UIColor(
                    red: ch(s.textHex, 16) * 0.12 + ch(s.panelHex, 16) * 0.88,
                    green: ch(s.textHex, 8) * 0.12 + ch(s.panelHex, 8) * 0.88,
                    blue: ch(s.textHex, 0) * 0.12 + ch(s.panelHex, 0) * 0.88,
                    alpha: 1
                )
            }
            return UIColor(hex: 0xFFFFFF)
        })
    }
    /// Heftpapier (in beiden Modi hell, wie in der PWA).
    static let paper = Color(uiColor: UIColor(hex: 0xFBF8F1))

    /// Leseschrift Literata für Notizen, Karteikarten und Titel (`--font-read` / `--font-display`).
    static func readFont(size: CGFloat, weight: Font.Weight = .regular, italic: Bool = false) -> Font {
        let ui: UIFont.Weight = switch weight {
        case .medium: .medium
        case .semibold: .semibold
        case .bold: .bold
        default: .regular
        }
        return Font(readUIFont(size: size, weight: ui, italic: italic) as CTFont)
    }

    /// Literata ist eine variable Schrift ohne benannte Schnitte: Über das Gewicht allein findet das System
    /// keinen fetten Schnitt und zeichnet Titel mager. Darum die Achse `wght` direkt setzen.
    static func readUIFont(size: CGFloat, weight: UIFont.Weight = .regular, italic: Bool = false) -> UIFont {
        if weight != .regular || italic {
            let wght: CGFloat = switch weight {
            case .medium: 500
            case .semibold: 600
            case .bold: 700
            default: 400
            }
            let variation = UIFontDescriptor.AttributeName(rawValue: kCTFontVariationAttribute as String)
            let desc = UIFontDescriptor(fontAttributes: [
                .name: italic ? "Literata-Italic" : "Literata-Regular",
                variation: [0x7767_6874: wght],
            ])
            return UIFont(descriptor: desc, size: size)
        }
        let desc = UIFontDescriptor(fontAttributes: [
            .family: "Literata",
            .traits: [UIFontDescriptor.TraitKey.weight: weight],
        ])
        return UIFont(descriptor: desc, size: size)
    }

    private static func dynamic(light: UInt32, dark: UInt32, darkAlpha: CGFloat = 1) -> Color {
        Color(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? UIColor(hex: dark, alpha: darkAlpha) : UIColor(hex: light)
        })
    }

    private static func dynamic(light: UInt32, lightAlpha: CGFloat = 1, dark: @escaping (AppDarkStyle) -> (UInt32, CGFloat)) -> Color {
        Color(uiColor: UIColor { traits in
            if traits.userInterfaceStyle == .dark {
                let (hex, alpha) = dark(AppDarkStyle.current)
                return UIColor(hex: hex, alpha: alpha)
            }
            return UIColor(hex: light, alpha: lightAlpha)
        })
    }
}

/// Dunkel-Stile der PWA (`tokens.css` Abschnitt 2b, `impala67DarkStyle`), Standard: Graphit.
// funktion: design.dunkel-stil
enum AppDarkStyle: String, CaseIterable, Identifiable {
    case graphit, oled, schiefer, charcoal

    static let key = "impala67DarkStyle"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .graphit: "Graphit"
        case .oled: "OLED"
        case .schiefer: "Schiefer"
        case .charcoal: "Charcoal"
        }
    }

    var bg0Hex: UInt32 {
        switch self {
        case .graphit: 0x0C0D0F
        case .oled: 0x050506
        case .schiefer: 0x090D14
        case .charcoal: 0x0F0E0D
        }
    }

    var sidebarHex: UInt32 {
        switch self {
        case .graphit: 0x131518
        case .oled: 0x0C0C0E
        case .schiefer: 0x0F1520
        case .charcoal: 0x161514
        }
    }

    var panelHex: UInt32 {
        switch self {
        case .graphit: 0x1A1C20
        case .oled: 0x141417
        case .schiefer: 0x161D29
        case .charcoal: 0x1E1D1B
        }
    }

    var textHex: UInt32 {
        switch self {
        case .graphit: 0xF3F5F8
        case .oled: 0xF7F7FA
        case .schiefer: 0xEEF3FA
        case .charcoal: 0xF6F4F0
        }
    }

    var textAlpha: CGFloat { self == .oled ? 0.95 : 0.94 }

    var text2Hex: UInt32 {
        switch self {
        case .graphit: 0xCDD4DE
        case .oled: 0xC6C6D2
        case .schiefer: 0xBAC7DA
        case .charcoal: 0xE0DBD2
        }
    }

    var text2Alpha: CGFloat {
        switch self {
        case .oled: 0.65
        case .graphit, .charcoal: 0.66
        case .schiefer: 0.68
        }
    }

    var surfaceHex: UInt32 {
        switch self {
        case .graphit, .oled: 0xFFFFFF
        case .schiefer: 0xBED7FF
        case .charcoal: 0xFFFAF2
        }
    }

    var surfaceAlpha: CGFloat { self == .oled ? 0.06 : 0.055 }

    var surfaceHoverAlpha: CGFloat { self == .oled ? 0.085 : 0.08 }
    var surfaceActiveAlpha: CGFloat { self == .oled ? 0.15 : 0.14 }

    var edgeHex: UInt32 {
        switch self {
        case .graphit, .oled: 0xFFFFFF
        case .schiefer: 0xBED4F5
        case .charcoal: 0xFFF8EE
        }
    }

    var edgeAlpha: CGFloat {
        switch self {
        case .graphit, .charcoal: 0.17
        case .oled, .schiefer: 0.19
        }
    }

    var edgeSoftHex: UInt32 { edgeHex }

    var edgeSoftAlpha: CGFloat {
        switch self {
        case .graphit, .charcoal: 0.09
        case .oled, .schiefer: 0.10
        }
    }

    static var current: AppDarkStyle {
        let raw = UserDefaults.standard.string(forKey: key) ?? "graphit"
        return AppDarkStyle(rawValue: raw) ?? .graphit
    }
}

/// Tab-Stil wie `impala67TabStyle` der PWA (Kopfzeile vs. Reiter).
enum AppTabStyle: String, CaseIterable, Identifiable {
    case kopf, reiter

    static let key = "impala67TabStyle"
    /// Standard, solange nichts gewählt ist (PWA `DEFAULT_TAB_STYLE`).
    static let standard = AppTabStyle.reiter

    var id: String { rawValue }

    var label: String {
        switch self {
        case .kopf: "Kopfzeile"
        case .reiter: "Reiter"
        }
    }

    var isReiter: Bool { self == .reiter }
}

/// Akzentfarben wie `ACCENT_THEMES` in `settings.js` der PWA.
enum AppAccent: String, CaseIterable, Identifiable {
    case blue, violet, green, orange

    static let key = "impala67Accent"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .blue: "Blau"
        case .violet: "Violett"
        case .green: "Grün"
        case .orange: "Orange"
        }
    }

    var lightHex: UInt32 {
        switch self {
        case .blue: 0x2668B0
        case .violet: 0x7054AA
        case .green: 0x34784E
        case .orange: 0xC45420
        }
    }

    var darkHex: UInt32 {
        switch self {
        case .blue: 0x5CA2F6
        case .violet: 0xA888F8
        case .green: 0x4ACA80
        case .orange: 0xF48A48
        }
    }

    var color: Color {
        Color(uiColor: UIColor { traits in
            traits.userInterfaceStyle == .dark ? UIColor(hex: darkHex) : UIColor(hex: lightHex)
        })
    }

    static var current: AppAccent {
        let raw = UserDefaults.standard.string(forKey: key) ?? "blue"
        return AppAccent(rawValue: raw) ?? .blue
    }
}

/// Darstellungsdichte wie `impala67Density` der PWA (Kompakt vs. Komfortabel).
enum AppDensity: String, CaseIterable, Identifiable {
    case compact, comfortable

    static let key = "impala67Density"
    /// Standard, solange nichts gewählt ist (PWA `DEFAULT_DENSITY`).
    static let standard = AppDensity.comfortable

    var id: String { rawValue }

    var label: String {
        switch self {
        case .compact: "Kompakt"
        case .comfortable: "Komfortabel"
        }
    }

    var isCompact: Bool { self == .compact }

    /// Rand zum Bildschirm und Abstand zwischen den Spalten im Komfortabel-Modus (`--app-gap` in layout.css).
    static let appGap: CGFloat = 6

    /// Standardbreite der Seitenleiste: kompakt 236 pt, komfortabel 260 pt (`--sidebar-w`).
    var sidebarWidth: CGFloat { isCompact ? 236 : 260 }

    /// Radius der schwebenden Panel-Karten im Komfortabel-Modus (layout.css `var(--radius-lg)` = 16 pt; kompakt = 0).
    var cardRadius: CGFloat { isCompact ? 0 : Radius.lg }

    static var current: AppDensity {
        let raw = UserDefaults.standard.string(forKey: key) ?? standard.rawValue
        return AppDensity(rawValue: raw) ?? standard
    }
}

/// Schriftgröße wie `impala67FontSize` der PWA (s, m, l).
enum AppFontSize: String, CaseIterable, Identifiable {
    case small = "s"
    case medium = "m"
    case large = "l"

    static let key = "impala67FontSize"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .small: "Klein"
        case .medium: "Normal"
        case .large: "Groß"
        }
    }

    var dynamicTypeSize: DynamicTypeSize {
        switch self {
        case .small: .medium
        case .medium: .large
        case .large: .xLarge
        }
    }

    static var current: AppFontSize {
        let raw = UserDefaults.standard.string(forKey: key) ?? "m"
        return AppFontSize(rawValue: raw) ?? .medium
    }
}

/// Performance-Modus / Bewegung reduzieren wie `impala67Motion` der PWA.
enum AppMotion: String, CaseIterable, Identifiable {
    case full, reduced

    static let key = "impala67Motion"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .full: "Voll"
        case .reduced: "Reduziert"
        }
    }

    static var isReduced: Bool {
        let raw = UserDefaults.standard.string(forKey: key) ?? "full"
        return raw == "reduced"
    }
}

/// Statusleiste (Uhrzeit, Akku) oben ausblenden – nur iPad, für mehr Platz.
enum AppStatusBar {
    static let hiddenKey = "impala67HideStatusBar"
}

/// Tab-Anordnung wie `impala67TabsPosition` der PWA (Oben vs. Seitenleiste).
enum AppTabsPosition: String, CaseIterable, Identifiable {
    case top, sidebar

    static let key = "impala67TabsPosition"

    var id: String { rawValue }

    var label: String {
        switch self {
        case .top: "Oben"
        case .sidebar: "Seitenleiste"
        }
    }

    var isSidebar: Bool { self == .sidebar }

    static var current: AppTabsPosition {
        let raw = UserDefaults.standard.string(forKey: key) ?? "top"
        return AppTabsPosition(rawValue: raw) ?? .top
    }
}

/// --radius-*.
enum Radius {
    static let xs: CGFloat = 6
    static let sm: CGFloat = 10
    static let md: CGFloat = 12
    static let lg: CGFloat = 16
    static let xl: CGFloat = 22
    /// Eckenradius einer Heftseite: Komfortabel wie `--radius-xs` (6), Kompakt eckig (0) wie in der PWA.
    static var page: CGFloat { AppDensity.current.isCompact ? 0 : xs }
}

/// --text-* (pt = px der PWA).
enum TextSize {
    static let xxs: CGFloat = 11
    static let xs: CGFloat = 12
    static let sm: CGFloat = 13
    static let base: CGFloat = 14
    static let md: CGFloat = 15
    static let lg: CGFloat = 20
    static let xl: CGFloat = 30
}

/// --space-*: 8-px-Raster mit Halbschritten.
enum Space {
    static let s1: CGFloat = 4
    static let s2: CGFloat = 8
    static let s3: CGFloat = 12
    static let s4: CGFloat = 16
    static let s5: CGFloat = 20
    static let s6: CGFloat = 24

    /// Dichte-abhängiger vertikaler Abstand (Kompakt vs. Komfortabel wie in der PWA).
    static var rowPadding: CGFloat { AppDensity.current.isCompact ? 4 : 8 }
}

extension UIColor {
    convenience init(hex: UInt32, alpha: CGFloat = 1) {
        self.init(
            red: CGFloat((hex >> 16) & 0xFF) / 255,
            green: CGFloat((hex >> 8) & 0xFF) / 255,
            blue: CGFloat(hex & 0xFF) / 255,
            alpha: alpha
        )
    }

    /// CSS-Farbe aus dem Heft (`#rgb`, `#rrggbb`, `#rrggbbaa`); unbekannt → Schwarz.
    convenience init(css: String) {
        var s = css.trimmingCharacters(in: .whitespaces)
        if s.hasPrefix("#") { s.removeFirst() }
        if s.count == 3 { s = s.map { "\($0)\($0)" }.joined() }
        var alpha: CGFloat = 1
        if s.count == 8, let a = UInt32(s.suffix(2), radix: 16) {
            alpha = CGFloat(a) / 255
            s = String(s.prefix(6))
        }
        self.init(hex: UInt32(s, radix: 16) ?? 0, alpha: alpha)
    }

    /// `#rrggbb` für das Heft (Deckkraft regelt der Kern über das Werkzeug).
    var cssHex: String {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        // Dynamische Farben (aus dem Werkzeug-Picker) im hellen Modus auflösen: das Papier ist hell.
        resolvedColor(with: UITraitCollection(userInterfaceStyle: .light)).getRed(&r, green: &g, blue: &b, alpha: &a)
        let v = (Int(round(r * 255)) << 16) | (Int(round(g * 255)) << 8) | Int(round(b * 255))
        return String(format: "#%06x", v)
    }
}
