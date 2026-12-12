import SwiftUI

/// Titel, Symbol und Farbe einer Seite über den Rust-Kern (`core/impala-model/src/icon.rs`).
enum PageStyle {
    static func title(_ p: PageSummary) -> String {
        let clean = displayPageTitle(title: p.title).trimmingCharacters(in: .whitespaces)
        return clean.isEmpty ? "Unbenannt" : clean
    }

    static func resolve(_ p: PageSummary, isDb: Bool = false, hasKids: Bool = false) -> ResolvedPageIcon {
        resolvePageIcon(
            rawIcon: p.icon,
            title: p.title,
            kind: p.kind == .heft ? "heft" : "note",
            isDb: isDb,
            hasPdf: false,
            isDaily: false,
            hasKids: hasKids
        )
    }

    static func hasCustomIcon(_ p: PageSummary) -> Bool {
        !p.icon.trimmingCharacters(in: .whitespaces).isEmpty || displayPageTitle(title: p.title) != p.title
    }

    /// Abgestimmte, gedämpfte Icon-Farben für Dark- und Lightmode (identisch zu PWA `--ic-*` und Android).
    static func color(_ name: String, scheme: ColorScheme, fallback: Color = Impala.text2) -> Color {
        let dark = scheme == .dark
        switch name {
        case "accent": return Impala.accent
        case "blue": return dark ? Color(red: 0.490, green: 0.651, blue: 0.839) : Color(red: 0.231, green: 0.431, blue: 0.647)
        case "violet": return dark ? Color(red: 0.651, green: 0.576, blue: 0.788) : Color(red: 0.427, green: 0.349, blue: 0.580)
        case "green": return dark ? Color(red: 0.486, green: 0.702, blue: 0.557) : Color(red: 0.239, green: 0.478, blue: 0.333)
        case "orange": return dark ? Color(red: 0.831, green: 0.604, blue: 0.416) : Color(red: 0.690, green: 0.416, blue: 0.212)
        case "red": return dark ? Color(red: 0.812, green: 0.510, blue: 0.510) : Color(red: 0.651, green: 0.302, blue: 0.302)
        case "teal": return dark ? Color(red: 0.447, green: 0.690, blue: 0.678) : Color(red: 0.212, green: 0.478, blue: 0.471)
        default: return fallback
        }
    }

    static func emoji(_ p: PageSummary) -> String? { nil }

    static func iconName(_ p: PageSummary) -> String {
        resolve(p).name
    }
}

/// Einheitliches SVG-Symbol einer Seite mit optionaler Fach-/Icon-Farbe.
struct PageIcon: View {
    let page: PageSummary
    var size: CGFloat = 15
    var isDb: Bool = false
    var hasKids: Bool = false
    var defaultColor: Color? = nil
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let res = PageStyle.resolve(page, isDb: isDb, hasKids: hasKids)
        if !res.color.isEmpty {
            Icon(res.name, size: size)
                .foregroundStyle(PageStyle.color(res.color, scheme: scheme))
        } else if let defaultColor {
            Icon(res.name, size: size)
                .foregroundStyle(defaultColor)
        } else {
            Icon(res.name, size: size)
        }
    }
}
