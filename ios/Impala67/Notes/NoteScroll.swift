import SwiftUI

/// Scrollstand einer Notiz: Beim Ziehen von Blöcken läuft die Seite am oberen und unteren Rand mit, beim
/// Schreiben bleibt die Schreibmarke über Tastatur und Block-Leiste.
@MainActor @Observable
final class NoteScroll {
    var position = ScrollPosition(edge: .top)
    @ObservationIgnored fileprivate(set) var offset: CGFloat = 0
    @ObservationIgnored fileprivate var end: CGFloat = 0
    /// Lage der Seite auf dem Bildschirm.
    @ObservationIgnored fileprivate var frame: CGRect = .zero

    /// So nah am Rand läuft die Seite mit.
    private static let edge: CGFloat = 90

    /// Ein Bild weiter scrollen, wenn der Finger (Bildschirmkoordinate) am Rand steht.
    func follow(_ y: CGFloat) {
        let past = y < frame.minY + Self.edge ? y - (frame.minY + Self.edge)
            : y > frame.maxY - Self.edge ? y - (frame.maxY - Self.edge) : 0
        guard past != 0 else { return }
        let next = min(max(offset + past / Self.edge * 14, 0), max(end, 0))
        if abs(next - offset) >= 0.5 { position.scrollTo(y: next) }
    }

    /// Höhe von Tastatur, Block-Leiste und Menü, die unten über der Seite liegen.
    @ObservationIgnored var covered: CGFloat = 0
    /// Schreibmarke des Eingabefelds in Fensterkoordinaten; nil, wenn es den Fokus nicht (mehr) hat.
    @ObservationIgnored var caret: (() -> CGRect?)?

    /// Luft zwischen Schreibmarke und Rand bzw. Leiste.
    private static let gap: CGFloat = 12

    /// Rollt die Schreibmarke ins Bild. Ohne Animation: Die Höhe von Tastatur und Leiste ändert sich schon
    /// animiert, und jeder Zwischenstand rückt nach.
    func showCaret() {
        guard let rect = caret?(), frame.height > 0 else { return }
        let below = rect.maxY + Self.gap - (frame.maxY - covered)
        let above = rect.minY - Self.gap - frame.minY
        // Passt beides nicht (hohes Menü), zählt der obere Rand.
        let by = above < 0 ? above : min(max(below, 0), above)
        if abs(by) >= 0.5 { position.scrollTo(y: max(offset + by, 0)) }
    }
}

private struct ScrollSpan: Equatable {
    let offset: CGFloat
    let end: CGFloat
}

extension View {
    /// Verbindet die `ScrollView` der Notiz mit `scroll`.
    func tracked(by scroll: NoteScroll) -> some View {
        @Bindable var bound = scroll
        return scrollPosition($bound.position)
            .onScrollGeometryChange(for: ScrollSpan.self) { g in
                ScrollSpan(offset: g.contentOffset.y + g.contentInsets.top,
                           end: g.contentSize.height + g.contentInsets.top + g.contentInsets.bottom - g.containerSize.height)
            } action: { _, span in
                scroll.offset = span.offset
                scroll.end = span.end
            }
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { scroll.frame = $0 }
    }
}
