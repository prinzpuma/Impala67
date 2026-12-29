import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Eingabefeld des aktiven Blocks. `UITextView`, weil SwiftUI weder die Rücktaste am Anfang noch Auswahl
/// und Tastenkürzel meldet; wächst mit dem Text (kein eigenes Scrollen). Enter landet als Zeilenumbruch
/// im Text – das Teilen übernimmt `NoteModel.edit`. Inline-Markdown wird live formatiert (Marker
/// abgeblendet), Code nach seiner Sprache gefärbt, Formeln bleiben roh.
struct BlockTextView: UIViewRepresentable {
    let text: String
    let font: BlockFont
    let color: UIColor
    /// Code und Formeln: keine Autokorrektur, keine typografischen Anführungszeichen, kein Inline-Markdown.
    let raw: Bool
    /// Sprache eines Codeblocks für die Farben, sonst nil.
    let codeLanguage: String?
    /// nil: Der Block ist nicht mehr aktiv (Feld verschwindet gleich) und darf den Fokus nicht zurückholen.
    let focusToken: Int?
    let cursor: Int?
    let onChange: (String, Int) -> Void
    let onSelection: (NSRange) -> Void
    let onBackspaceAtStart: () -> Void
    let onBlur: (Int) -> Void
    /// Ob die Taste hier etwas tut (sonst normales Verhalten des Textfelds), und was sie tut.
    let wants: (BlockKey, String) -> Bool
    let onKey: (BlockKey) -> Void
    /// Bilder in der Zwischenablage (ohne Text) werden nicht in den Text, sondern als Bildblock eingefügt.
    let onPasteImages: ([(data: Data, mime: String)]) -> Void
    /// Letzte Farbe erneut anwenden, auf die Auswahl oder den Block (⇧⌘H).
    let onRepeatColor: (() -> Void)?
    /// Seite der Notiz, die der Schreibmarke folgt.
    let scroll: NoteScroll?

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> BlockUITextView {
        let v = BlockUITextView()
        v.isScrollEnabled = false
        v.backgroundColor = .clear
        v.textContainerInset = .zero
        v.textContainer.lineFragmentPadding = 0
        v.delegate = context.coordinator
        v.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        weak var c = context.coordinator
        v.onBackspaceAtStart = { c?.parent.onBackspaceAtStart() }
        v.wants = { key, text in c?.parent.wants(key, text) ?? false }
        v.onKey = { c?.parent.onKey($0) }
        v.onPasteImages = { c?.parent.onPasteImages($0) }
        v.scroll = scroll
        return v
    }

    func updateUIView(_ v: BlockUITextView, context: Context) {
        let c = context.coordinator
        c.parent = self
        v.onRepeatColor = onRepeatColor == nil ? nil : { [weak c] in
            if let fn = c?.parent.onRepeatColor { fn() }
        }
        // Neu setzen nur bei anderem Text oder anderer Schrift – sonst stört es Autokorrektur und Diktat.
        let style = "\(font.size)|\(font.weight.rawValue)|\(font.mono)|\(raw)|\(codeLanguage ?? "")"
        if v.text != text || c.style != style {
            let selection = v.selectedRange
            v.attributedText = NSAttributedString(string: text, attributes: baseAttributes)
            v.selectedRange = NSRange(location: min(selection.location, (text as NSString).length), length: 0)
            c.style = style
            c.restyle(v)
        }
        v.typingAttributes = baseAttributes
        v.autocorrectionType = raw ? .no : .default
        v.smartQuotesType = raw ? .no : .default
        v.smartDashesType = raw ? .no : .default
        v.autocapitalizationType = raw ? .none : .sentences
        if let focusToken, c.focusToken != focusToken {
            c.focusToken = focusToken
            let target = cursor
            DispatchQueue.main.async { [weak v, weak c] in
                if c?.parent.focusToken == focusToken { v?.focus(at: target) }
            }
        }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: BlockUITextView, context: Context) -> CGSize? {
        let width = proposal.width ?? 600
        let fit = uiView.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
        return CGSize(width: width, height: ceil(fit.height))
    }

    fileprivate var baseAttributes: [NSAttributedString.Key: Any] {
        let p = NSMutableParagraphStyle()
        p.lineSpacing = font.lineSpacing
        return [.font: font.uiFont, .foregroundColor: color, .kern: font.kern, .paragraphStyle: p]
    }

    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: BlockTextView
        var focusToken = -1
        var style = ""

        init(_ parent: BlockTextView) { self.parent = parent }

        func restyle(_ tv: UITextView) {
            guard tv.markedTextRange == nil else { return }
            if let language = parent.codeLanguage {
                styleCode(tv.textStorage, language: language, base: parent.baseAttributes, font: parent.font)
                return
            }
            guard !parent.raw else { return }
            styleInline(tv.textStorage, base: parent.baseAttributes, font: parent.font)
        }

        func textViewDidChange(_ tv: UITextView) {
            restyle(tv)
            parent.onChange(tv.text, tv.selectedRange.location)
            (tv as? BlockUITextView)?.followCaret()
        }

        func textViewDidChangeSelection(_ tv: UITextView) {
            parent.onSelection(tv.selectedRange)
        }

        func textViewDidEndEditing(_ tv: UITextView) {
            parent.onBlur(focusToken)
        }
    }
}

/// Meldet die Rücktaste am Textanfang und Tastenkürzel der Hardware-Tastatur.
final class BlockUITextView: UITextView {
    var onBackspaceAtStart: (() -> Void)?
    var wants: ((BlockKey, String) -> Bool)?
    var onKey: ((BlockKey) -> Void)?
    var onPasteImages: (([(data: Data, mime: String)]) -> Void)?
    var onRepeatColor: (() -> Void)?
    weak var scroll: NoteScroll?
    private var focusLater: (() -> Void)?

    /// Fokus mit dem Cursor an `position` (nil: ans Ende). Eine neue Zeile hängt oft noch nicht im Fenster;
    /// dann nimmt UIKit den Fokus nicht an, und er folgt beim Einhängen.
    func focus(at position: Int?) {
        guard window != nil else {
            focusLater = { [weak self] in self?.focus(at: position) }
            return
        }
        focusLater = nil
        becomeFirstResponder()
        let len = (text as NSString).length
        selectedRange = NSRange(location: min(position ?? len, len), length: 0)
        scroll?.caret = { [weak self] in self?.caretInWindow }
        followCaret()
    }

    /// Erst nach dem Layout: Eine neue Zeile macht das Feld höher bzw. liegt noch nicht an ihrem Platz.
    func followCaret() {
        DispatchQueue.main.async { [weak self] in self?.scroll?.showCaret() }
    }

    private var caretInWindow: CGRect? {
        guard isFirstResponder, window != nil, let end = selectedTextRange?.end else { return nil }
        let rect = caretRect(for: end)
        // UIKit liefert ohne fertiges Layout ein unendliches Rechteck.
        guard rect.minY.isFinite, rect.maxY.isFinite else { return nil }
        return convert(rect, to: nil)
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil, let focusLater { DispatchQueue.main.async(execute: focusLater) }
    }

    /// Nur Bilder in der Zwischenablage: als Bildblöcke einfügen (PNG bleibt PNG, sonst JPEG).
    override func paste(_ sender: Any?) {
        let pb = UIPasteboard.general
        guard pb.hasImages, !pb.hasStrings, !pb.hasURLs, let onPasteImages else { return super.paste(sender) }
        let images: [(data: Data, mime: String)] = pb.itemProviders.indices.compactMap { i in
            if let png = pb.data(forPasteboardType: UTType.png.identifier, inItemSet: IndexSet(integer: i))?.first { return (png, "image/png") }
            return pb.images.flatMap { $0.indices.contains(i) ? $0[i].jpegData(compressionQuality: 0.85) : nil }.map { ($0, "image/jpeg") }
        }
        if !images.isEmpty { onPasteImages(images) }
    }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(paste(_:)), UIPasteboard.general.hasImages { return true }
        return super.canPerformAction(action, withSender: sender)
    }

    override func deleteBackward() {
        if selectedRange.location == 0, selectedRange.length == 0 {
            onBackspaceAtStart?()
            return
        }
        super.deleteBackward()
    }

    private static let bindings: [(String, UIKeyModifierFlags, BlockKey, String?)] = [
        ("\t", [], .tab, nil),
        ("\t", .shift, .shiftTab, nil),
        (UIKeyCommand.inputUpArrow, [], .up, nil),
        (UIKeyCommand.inputDownArrow, [], .down, nil),
        (UIKeyCommand.inputEscape, [], .escape, nil),
        ("\r", .shift, .softBreak, nil),
        (UIKeyCommand.inputDelete, [], .deleteForward, nil),
        ("b", .command, .format(.bold), "Fett"),
        ("i", .command, .format(.italic), "Kursiv"),
        ("u", .command, .format(.underline), "Unterstrichen"),
        ("e", .command, .format(.code), "Code"),
        ("s", [.command, .shift], .format(.strike), "Durchgestrichen"),
        ("k", .command, .link, "Link einfügen"),
        ("z", .command, .undo, "Rückgängig"),
        ("z", [.command, .shift], .redo, "Wiederholen"),
        ("d", .command, .duplicate, "Duplizieren"),
        ("a", .command, .selectAll, "Alle Blöcke auswählen"),
        (UIKeyCommand.inputUpArrow, [.command, .shift], .moveUp, "Nach oben"),
        (UIKeyCommand.inputDownArrow, [.command, .shift], .moveDown, "Nach unten"),
    ]

    override var keyCommands: [UIKeyCommand]? {
        guard isFirstResponder else { return super.keyCommands }
        let current = text ?? ""
        var out: [UIKeyCommand] = []
        for (i, b) in Self.bindings.enumerated() where wants?(b.2, current) == true {
            let cmd = UIKeyCommand(title: b.3 ?? "", action: #selector(runKey(_:)), input: b.0, modifierFlags: b.1,
                                   propertyList: i)
            cmd.wantsPriorityOverSystemBehavior = true
            out.append(cmd)
        }
        if onRepeatColor != nil {
            let cmd = UIKeyCommand(title: "Farbe wiederholen", action: #selector(runRepeatColor(_:)),
                                   input: "h", modifierFlags: [.command, .shift])
            cmd.wantsPriorityOverSystemBehavior = true
            out.append(cmd)
        }
        return out + (super.keyCommands ?? [])
    }

    @objc private func runKey(_ sender: UIKeyCommand) {
        guard let i = sender.propertyList as? Int, Self.bindings.indices.contains(i) else { return }
        onKey?(Self.bindings[i].2)
    }

    @objc private func runRepeatColor(_ sender: UIKeyCommand) {
        onRepeatColor?()
    }
}
