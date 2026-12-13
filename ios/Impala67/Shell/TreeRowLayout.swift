import SwiftUI

/// Maße des Seitenbaums (`#tree`/`.row` in nav.css): Rand, Einzug je Ebene, Zeilenhöhe; Kompakt etwas enger.
/// Dazu eine feine Führungslinie je Ebene unter der Mitte des Symbolplatzes der Elternzeile (`.row::after`).
// funktion: shell.seitenbaum-kompakt
struct TreeRowLayout: ViewModifier {
    let depth: Int
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    func body(content: Content) -> some View {
        let compact = density == AppDensity.compact.rawValue
        let pad: CGFloat = compact ? 3 : 4
        let indent: CGFloat = compact ? 10 : 12
        content
            .padding(.leading, pad + CGFloat(depth) * indent)
            .padding(.vertical, compact ? 2 : 4)
            .frame(minHeight: compact ? 30 : 34)
            .background {
                if depth > 0 {
                    Canvas { ctx, size in
                        for i in 0..<depth {
                            let x = pad + 10 + CGFloat(i) * indent
                            ctx.fill(Path(CGRect(x: x, y: 0, width: 1, height: size.height)), with: .color(Impala.text.opacity(0.07)))
                        }
                    }
                    .allowsHitTesting(false)
                }
            }
    }
}

extension View {
    func treeRowLayout(depth: Int) -> some View { modifier(TreeRowLayout(depth: depth)) }
}
