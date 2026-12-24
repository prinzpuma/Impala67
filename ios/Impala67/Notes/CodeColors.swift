import SwiftUI
import UIKit

/// Farbiger Code wie in der PWA (highlight.js mit den GitHub-Farben). Das Zerlegen macht der Kern
/// (`codeSpans`), hier stehen nur die Farben je Gruppe.
extension CodeTone {
    fileprivate var hex: (light: UInt32, dark: UInt32)? {
        switch self {
        case .keyword: (0xD73A49, 0xFF7B72)
        case .title: (0x6F42C1, 0xD2A8FF)
        case .constant: (0x005CC5, 0x79C0FF)
        case .literal: (0x032F62, 0xA5D6FF)
        case .builtin: (0xE36209, 0xFFA657)
        case .comment: (0x6A737D, 0x8B949E)
        case .tag: (0x22863A, 0x7EE787)
        case .section: (0x005CC5, 0x1F6FEB)
        case .bullet: (0x735C0F, 0xF2CC60)
        case .addition: (0x22863A, 0xAFF5B4)
        case .deletion: (0xB31D28, 0xFFDCD7)
        case .emphasis, .strong: nil
        }
    }

    fileprivate var backgroundHex: (light: UInt32, dark: UInt32)? {
        switch self {
        case .addition: (0xF0FFF4, 0x033A16)
        case .deletion: (0xFFEEF0, 0x67060C)
        default: nil
        }
    }

    fileprivate var color: UIColor? { hex.map(dynamicColor) }
    fileprivate var background: UIColor? { backgroundHex.map(dynamicColor) }
    fileprivate var isBold: Bool { self == .section || self == .strong }
}

private func dynamicColor(_ hex: (light: UInt32, dark: UInt32)) -> UIColor {
    UIColor { UIColor(hex: $0.userInterfaceStyle == .dark ? hex.dark : hex.light) }
}

/// Code für die Anzeige; unbekannte Sprache bleibt einfarbig.
func highlightedCode(_ text: String, language: String) -> AttributedString {
    let s = text as NSString
    var out = AttributedString()
    var at = 0
    for span in codeSpans(language: language, text: text) {
        let (start, end) = (Int(span.start), Int(span.end))
        if start > at { out.append(AttributedString(s.substring(with: NSRange(location: at, length: start - at)))) }
        var part = AttributedString(s.substring(with: NSRange(location: start, length: end - start)))
        if let c = span.tone.color { part.foregroundColor = Color(uiColor: c) }
        if let b = span.tone.background { part.backgroundColor = Color(uiColor: b) }
        if span.tone.isBold { part.inlinePresentationIntent = .stronglyEmphasized }
        if span.tone == .emphasis { part.inlinePresentationIntent = .emphasized }
        out.append(part)
        at = end
    }
    if at < s.length { out.append(AttributedString(s.substring(from: at))) }
    return out
}

/// Live-Färbung im Eingabefeld: ändert nur Attribute, nicht den Text. Sehr langer Code bleibt beim Tippen
/// einfarbig, er würde bei jedem Zeichen neu zerlegt.
func styleCode(_ storage: NSTextStorage, language: String, base: [NSAttributedString.Key: Any], font: BlockFont) {
    storage.beginEditing()
    storage.setAttributes(base, range: NSRange(location: 0, length: storage.length))
    if storage.length <= 20_000 {
        for span in codeSpans(language: language, text: storage.string) {
            var attrs: [NSAttributedString.Key: Any] = [:]
            if let c = span.tone.color { attrs[.foregroundColor] = c }
            if let b = span.tone.background { attrs[.backgroundColor] = b }
            if span.tone.isBold { attrs[.font] = UIFont.monospacedSystemFont(ofSize: font.size, weight: .bold) }
            storage.addAttributes(attrs, range: NSRange(location: Int(span.start), length: Int(span.end - span.start)))
        }
    }
    storage.endEditing()
}
