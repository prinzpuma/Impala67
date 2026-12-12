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

    /// Abgestimmte Icon-Farben für Dark- und Lightmode (identisch zu PWA `--ic-*` und Android).
    static func color(_ name: String, scheme: ColorScheme, fallback: Color = Impala.text2) -> Color {
        let dark = scheme == .dark
        switch name {
        case "accent": return Impala.accent
        case "blue": return dark ? Color(red: 0.376, green: 0.647, blue: 0.980) : Color(red: 0.145, green: 0.388, blue: 0.922)
        case "violet": return dark ? Color(red: 0.655, green: 0.545, blue: 0.980) : Color(red: 0.486, green: 0.227, blue: 0.929)
        case "green": return dark ? Color(red: 0.290, green: 0.871, blue: 0.502) : Color(red: 0.086, green: 0.639, blue: 0.290)
        case "orange": return dark ? Color(red: 0.984, green: 0.573, blue: 0.235) : Color(red: 0.918, green: 0.345, blue: 0.047)
        case "red": return dark ? Color(red: 0.973, green: 0.443, blue: 0.443) : Color(red: 0.863, green: 0.149, blue: 0.149)
        case "teal": return dark ? Color(red: 0.176, green: 0.831, blue: 0.749) : Color(red: 0.051, green: 0.580, blue: 0.533)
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
