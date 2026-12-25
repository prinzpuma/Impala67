import SwiftUI
import UIKit

/// Inline-Markdown der PWA (web/editor-inline.js `inlineHtml`, wie `InlineMarkdown.kt`): fett, kursiv,
/// durchgestrichen, unterstrichen, Markierung `==…==`, Farben `{red}…{/}` / `{bg-red}…{/}`, Code,
/// Formeln `$…$`, Links und `[[Wiki-Links]]`. Einmal in Läufe zerlegt, daraus entstehen Anzeige
/// (Marker verschwinden), Live-Formatierung im Eingabefeld (Marker abgeblendet) und HTML für Formeln.
struct InlineStyle: Equatable {
    var bold = false
    var italic = false
    var strike = false
    var underline = false
    var code = false
    var color: String?
    var bg: String?
    var link: String?
}

struct InlineRun {
    enum Kind { case text, marker, math }
    let range: NSRange
    let kind: Kind
    let style: InlineStyle
}

/// Text in Läufe zerlegen (UTF-16-Bereiche des Originals, lückenlos) – Regeln im Kern (`mdInlineRuns`).
func inlineRuns(_ text: String) -> [InlineRun] {
    mdInlineRuns(text: text).map { r in
        let st = r.style
        let kind: InlineRun.Kind = switch r.kind {
        case .text: .text
        case .marker: .marker
        case .math: .math
        }
        return InlineRun(
            range: NSRange(location: Int(r.start), length: Int(r.end - r.start)),
            kind: kind,
            style: InlineStyle(bold: st.bold, italic: st.italic, strike: st.strike, underline: st.underline,
                               code: st.code, color: st.color, bg: st.bg, link: st.link)
        )
    }
}

/// Ob der Text Inline-Formeln enthält (dann zeigt die Anzeige ihn mit KaTeX, `RichView`).
func hasInlineMath(_ text: String) -> Bool {
    text.contains("$") || text.contains("\\(") ? inlineRuns(text).contains { $0.kind == .math } : false
}

/// Link-Ziel als URL für SwiftUI-`Text`: Seiten über `impala://page/<id>`, Wiki-Links über
/// `impala://wiki/<titel>`; `NoteBody` fängt beide ab und öffnet die Seite.
func inlineLinkURL(_ target: String) -> URL? {
    if target.hasPrefix("wiki:") {
        let title = String(target.dropFirst(5)).addingPercentEncoding(withAllowedCharacters: .urlPathAllowed) ?? ""
        return URL(string: "impala://wiki/" + title)
    }
    if target.hasPrefix("#") { return URL(string: "impala://page/" + target.dropFirst()) }
    return URL(string: target)
}

/// Anzeige: Marker entfallen, Links sind antippbar.
func inlineMarkdown(_ text: String, linkColor: Color = Impala.accent) -> AttributedString {
    let s = text as NSString
    var out = AttributedString()
    for run in inlineRuns(text) where run.kind != .marker {
        var a = AttributedString(s.substring(with: run.range))
        let st = run.style
        var intent: InlinePresentationIntent = []
        if st.bold { intent.insert(.stronglyEmphasized) }
        if st.italic || run.kind == .math { intent.insert(.emphasized) }
        if st.strike { intent.insert(.strikethrough) }
        if st.code { intent.insert(.code) }
        if !intent.isEmpty { a.inlinePresentationIntent = intent }
        if st.code {
            a.foregroundColor = noteColor("red")
            a.backgroundColor = Impala.surface
        }
        if st.underline { a.underlineStyle = .single }
        if let c = st.color { a.foregroundColor = noteColor(c) }
        if let b = st.bg { a.backgroundColor = noteColor(b).opacity(0.28) }
        if let l = st.link, let url = inlineLinkURL(l) {
            a.link = url
            a.foregroundColor = linkColor
            a.underlineStyle = .single
        }
        out.append(a)
    }
    return out
}

/// Live-Formatierung im Eingabefeld: der Text bleibt zeichengleich (Caret-Positionen stimmen),
/// Marker sind abgeblendet. Ändert nur Attribute, nicht den Text.
func styleInline(_ storage: NSTextStorage, base: [NSAttributedString.Key: Any], font: BlockFont) {
    let full = NSRange(location: 0, length: storage.length)
    storage.beginEditing()
    storage.setAttributes(base, range: full)
    for run in inlineRuns(storage.string) {
        let st = run.style
        var attrs: [NSAttributedString.Key: Any] = [:]
        var traits: UIFontDescriptor.SymbolicTraits = []
        if st.bold { traits.insert(.traitBold) }
        if st.italic { traits.insert(.traitItalic) }
        if st.code || run.kind == .math {
            attrs[.font] = UIFont.monospacedSystemFont(ofSize: font.size * 0.92, weight: st.bold ? .bold : .regular)
        } else if !traits.isEmpty, let d = font.uiFont.fontDescriptor.withSymbolicTraits(traits) {
            attrs[.font] = UIFont(descriptor: d, size: font.size)
        }
        if st.code { attrs[.foregroundColor] = UIColor(noteColor("red")) }
        if let c = st.color { attrs[.foregroundColor] = UIColor(noteColor(c)) }
        if let b = st.bg { attrs[.backgroundColor] = UIColor(noteColor(b).opacity(0.28)) }
        if st.strike { attrs[.strikethroughStyle] = NSUnderlineStyle.single.rawValue }
        if st.underline || st.link != nil { attrs[.underlineStyle] = NSUnderlineStyle.single.rawValue }
        if st.link != nil { attrs[.foregroundColor] = UIColor(Impala.text) }
        if run.kind == .marker { attrs[.foregroundColor] = UIColor(Impala.text2).withAlphaComponent(0.55) }
        if !attrs.isEmpty { storage.addAttributes(attrs, range: run.range) }
    }
    storage.endEditing()
}

/// HTML eines Textblocks für die Anzeige mit gesetzten Inline-Formeln (KaTeX in `RichView`).
func inlineHTML(_ text: String, accentLinks: Bool = true) -> String {
    let s = text as NSString
    var html = ""
    for run in inlineRuns(text) where run.kind != .marker {
        let t = htmlEscape(s.substring(with: run.range))
        if run.kind == .math {
            html += "<span class=\"m\" data-tex=\"\(t)\">\(t)</span>"
            continue
        }
        let st = run.style
        var open = "", close = ""
        func tag(_ name: String, _ attrs: String = "") {
            open += "<\(name)\(attrs)>"
            close = "</\(name)>" + close
        }
        if st.bold { tag("b") }
        if st.italic { tag("i") }
        if st.strike { tag("s") }
        if st.underline || st.link != nil { tag("u") }
        if st.code { tag("code") }
        if let c = st.color { tag("span", " class=\"c-\(c)\"") }
        if let b = st.bg { tag("span", " class=\"bg-\(b)\"") }
        if st.link != nil, accentLinks { tag("span", " class=\"a\"") }
        html += open + t.replacingOccurrences(of: "\n", with: "<br>") + close
    }
    return html
}

func htmlEscape(_ s: String) -> String {
    s.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
        .replacingOccurrences(of: ">", with: "&gt;").replacingOccurrences(of: "\"", with: "&quot;")
}

/// Inline-Formate der Tastenkürzel und der Leiste (editor.js 1228–1237), Marker wie im Markdown.
enum InlineFormat: CaseIterable {
    case bold, italic, underline, strike, code, highlight

    var markers: (before: String, after: String) {
        switch self {
        case .bold: ("**", "**")
        case .italic: ("*", "*")
        case .underline: ("<u>", "</u>")
        case .strike: ("~~", "~~")
        case .code: ("`", "`")
        case .highlight: ("{bg-yellow}", "{/}")
        }
    }

    var label: String {
        switch self {
        case .bold: "Fett"
        case .italic: "Kursiv"
        case .underline: "Unterstrichen"
        case .strike: "Durchgestrichen"
        case .code: "Code"
        case .highlight: "Markieren"
        }
    }
}

/// `wrapSelection` (editor.js): Auswahl mit Markern umschließen – oder, wenn sie schon umschlossen ist,
/// die Marker entfernen. Ohne Auswahl entsteht ein leeres Markerpaar mit dem Caret dazwischen.
/// Positionen in UTF-16; liefert neuen Text und Caret.
func wrapMarkers(_ text: String, _ start: Int, _ end: Int, _ before: String, _ after: String) -> (String, Int) {
    let res = mdWrapMarkers(text: text, startUtf16: UInt32(max(start, 0)), endUtf16: UInt32(max(end, 0)), before: before, after: after)
    return (res.text, Int(res.caret))
}