import Foundation
import UIKit

// Befehle des Editors über `NoteModel` (wie EditorBlockCommands.kt, EditorKeys.kt, InlineFormat.kt).

/// Offenes Menü am Eingabefeld: „/befehl“ oder „[[suche“ vor dem Caret (`end` = Caret, UTF-16).
struct MenuQuery: Equatable {
    enum Kind { case slash, link }
    let kind: Kind
    let blockId: String
    let query: String
    let end: Int
    var selected = 0
}

/// Link-Adresse für die Auswahl `start`–`end` im Block `id` abfragen.
struct LinkPrompt: Equatable {
    let id: String
    let start: Int
    let end: Int
}

/// Slash „Bild“, „PDF“, „Datei / Medien“.
enum MediaKind: Equatable { case image, pdf, file }

/// Befehle des Slash-Menüs, Texte wörtlich aus SLASH in web/editor-menus.js.
enum SlashCmd: CaseIterable {
    case paragraph, h1, h2, h3, todo, bullet, number, toggle, quote, callout, code, math, mermaid, svg,
         table, columns, divider, image, pdf, file, heft, link

    var key: String {
        switch self {
        case .paragraph: "p"
        case .h1: "h1"
        case .h2: "h2"
        case .h3: "h3"
        case .todo: "todo"
        case .bullet: "bullet"
        case .number: "number"
        case .toggle: "toggle"
        case .quote: "quote"
        case .callout: "callout"
        case .code: "code"
        case .math: "math"
        case .mermaid: "mermaid"
        case .svg: "svg"
        case .table: "table"
        case .columns: "columns"
        case .divider: "divider"
        case .image: "image"
        case .pdf: "pdf"
        case .file: "file"
        case .heft: "heft"
        case .link: "link"
        }
    }

    /// Texte und Icon aus dem Kern-Katalog (`slashCommands`).
    private static let catalog: [String: SlashCommand] =
        Dictionary(uniqueKeysWithValues: slashCommands(query: "").map { ($0.key, $0) })
    private var info: SlashCommand? { Self.catalog[key] }
    var label: String { info?.label ?? key }
    var hint: String { info?.hint ?? "" }
    /// Sprite-Icon oder (nil) das Zeichen aus `glyph`.
    var icon: String? { info?.icon }
    var glyph: String { info?.glyph ?? "" }

    var type: BlockType? {
        switch self {
        case .paragraph: .text
        case .h1: .h1
        case .h2: .h2
        case .h3: .h3
        case .todo: .todo
        case .bullet: .bullet
        case .number: .number
        case .quote: .quote
        case .code: .code
        default: nil
        }
    }
}

/// Befehle, deren Name oder Schlüssel `query` enthält (leer = alle) – Suche im Kern.
func slashItems(_ query: String) -> [SlashCmd] {
    slashCommands(query: query).compactMap { c in SlashCmd.allCases.first { $0.key == c.key } }
}

/// Ziele von „Umwandeln in“ (TURN_TYPES in editor-menus.js); Toggle und Callout sind keine Textblöcke.
enum TurnInto: CaseIterable {
    case text, h1, h2, h3, todo, bullet, number, toggle, quote, callout, code

    var label: String {
        switch self {
        case .text: "Text"
        case .h1: "Überschrift 1"
        case .h2: "Überschrift 2"
        case .h3: "Überschrift 3"
        case .todo: "To-do-Liste"
        case .bullet: "Aufzählung"
        case .number: "Nummerierte Liste"
        case .toggle: "Toggle-Liste"
        case .quote: "Zitat"
        case .callout: "Callout"
        case .code: "Code"
        }
    }

    var type: BlockType? {
        switch self {
        case .text: .text
        case .h1: .h1
        case .h2: .h2
        case .h3: .h3
        case .todo: .todo
        case .bullet: .bullet
        case .number: .number
        case .quote: .quote
        case .code: .code
        case .toggle, .callout: nil
        }
    }

    /// Typname für den Kern (`mdTurnInto`).
    var key: String {
        switch self {
        case .text: "p"
        case .h1: "h1"
        case .h2: "h2"
        case .h3: "h3"
        case .todo: "todo"
        case .bullet: "bullet"
        case .number: "number"
        case .toggle: "toggle"
        case .quote: "quote"
        case .callout: "callout"
        case .code: "code"
        }
    }
}

/// Tasten der Hardware-Tastatur im Eingabefeld (web/editor-keys.js).
enum BlockKey {
    case tab, shiftTab, up, down, escape, softBreak, deleteForward
    case format(InlineFormat), link, undo, redo, duplicate, moveUp, moveDown
    /// ⌘A, wenn der Text schon ganz markiert ist: alle Blöcke wählen.
    case selectAll
}

extension NoteModel {
    // MARK: Menüs

    /// Nach jeder Eingabe: „/befehl“ bzw. „[[suche“ direkt vor dem Caret öffnet oder filtert das Menü
    /// (Erkennung im Kern, `editorTrigger`).
    func updateMenu(_ id: String, text: String, caret: Int) {
        let prefix = (text as NSString).substring(to: caret)
        switch editorTrigger(beforeCaret: prefix) {
        case .link(let query):
            if menuAllowed(id, "[[", caret - query.utf16.count) { open(.link, id, query, caret) } else { menu = nil }
        case .slash(let query):
            if menuAllowed(id, "/", caret - query.utf16.count) { open(.slash, id, query, caret) } else { menu = nil }
        case nil:
            menuDismissed = nil
            menu = nil
        }
    }

    /// Esc: Menü zu und für denselben Auslöser zu lassen.
    func dismissMenu() {
        if let m = menu {
            menuDismissed = "\(m.blockId):\(m.kind == .slash ? "/" : "[["):\(m.end - m.query.utf16.count)"
        }
        menu = nil
    }

    private func menuAllowed(_ id: String, _ kind: String, _ start: Int) -> Bool {
        let key = "\(id):\(kind):\(start)"
        if menuDismissed != key { menuDismissed = nil }
        return menuDismissed == nil
    }

    private func open(_ kind: MenuQuery.Kind, _ id: String, _ query: String, _ end: Int) {
        let keep = menu?.kind == kind && menu?.blockId == id && menu?.query == query
        menu = MenuQuery(kind: kind, blockId: id, query: query, end: end, selected: keep ? menu?.selected ?? 0 : 0)
    }

    /// Seiten für das Link-Menü: höchstens 8 ohne die aktuelle, Titel enthält die Suche (`openLinkMenu`).
    func linkItems(_ query: String) -> [PageSummary] {
        // Filtern und Kürzen im Kern: vorher kamen bei jedem Tastendruck alle Seiten herüber.
        core.linkCandidates(query: query, exclude: pageId, limit: 8)
    }

    private var menuCount: Int {
        guard let m = menu else { return 0 }
        return m.kind == .slash ? slashItems(m.query).count : linkItems(m.query).count
    }

    /// Menü am Block offen und mit Treffern. Ohne Treffer („[[xyz“) zeigt es nichts an: Dann wirken Enter,
    /// Tab und Pfeile normal (wie PWA und Android), statt verschluckt zu werden.
    func menuOpen(_ id: String) -> Bool { menu?.blockId == id && menuCount > 0 }

    func moveMenuSelection(_ d: Int) {
        let n = menuCount
        guard n > 0, var m = menu else { return }
        m.selected = (m.selected + d + n) % n
        menu = m
    }

    /// Enter/Tab im offenen Menü: markierten Eintrag übernehmen.
    func pickMenuItem() {
        guard let m = menu else { return }
        switch m.kind {
        case .slash: if let cmd = slashItems(m.query)[safe: m.selected] { applySlash(cmd) }
        case .link: if let page = linkItems(m.query)[safe: m.selected] { applyLink(page) }
        }
    }

    /// Slash-Befehl gewählt: „/suchbegriff“ vor dem Caret entfällt, dann wirkt der Befehl.
    func applySlash(_ cmd: SlashCmd) {
        guard let q = menu, q.kind == .slash, let b = blocks.deep(q.blockId) else { return }
        menu = nil
        let id = b.id
        let full = b.text as NSString
        let end = min(q.end, full.length)
        let start = end - (q.query as NSString).length - 1
        let cut = start >= 0 && full.character(at: start) == 47 // "/"
        let rest = cut ? full.replacingCharacters(in: NSRange(location: start, length: end - start), with: "") : b.text
        let caret = cut ? start : end
        if let type = cmd.type {
            mutate(structural: true) { list in list.mapDeep(id) { $0.withText(rest).converted(to: type) } }
            activate(id, at: caret)
            return
        }
        switch cmd {
        case .divider:
            guard let (_, i) = place(id) else { return }
            let after = MdBlock.paragraph(rest)
            mutateSiblings(of: id) { list in Array(list[..<i]) + [MdBlock.make(.divider), after] + Array(list[(i + 1)...]) }
            activate(after.id, at: 0)
        case .link:
            // „[[“ an die Caret-Stelle, dann sofort das Link-Menü.
            let ns = rest as NSString
            let withLink = ns.substring(to: caret) + "[[" + ns.substring(from: caret)
            setTextAt(id, withLink, caret + 2)
            open(.link, id, "", caret + 2)
        case .heft:
            setTextAt(id, rest, caret)
            insertHeft(after: id)
        case .image, .pdf, .file:
            setTextAt(id, rest, caret)
            mediaAfter = id
            mediaRequest = cmd == .image ? .image : cmd == .pdf ? .pdf : .file
        default:
            insertStructure(id, rest: rest, cmd: cmd)
        }
    }

    /// Strukturblock (`newBlock` in editor.js): Callout und Toggle nehmen den Resttext auf, sonst bleibt
    /// er als eigener Block davor. Danach wird der neue Block bearbeitet, soweit er ein Eingabefeld hat.
    private func insertStructure(_ id: String, rest: String, cmd: SlashCmd) {
        guard let (sib, i) = place(id) else { return }
        let kind: MdBlockKind = switch cmd {
        case .toggle: .toggle(summary: rest, open: true, children: [.paragraph()])
        case .callout: .callout(color: "blue", children: [.paragraph(rest)])
        case .mermaid: .code(language: "mermaid", text: "")
        case .svg: .code(language: "svg", text: "")
        case .table: .table(rows: [["", ""], ["", ""]])
        case .columns: .columns(columns: [[.paragraph()], [.paragraph()]])
        default: .math(text: "")
        }
        let nb = MdBlock.make(kind)
        let keep = !rest.isEmpty && cmd != .toggle && cmd != .callout
        let current = sib[i]
        mutateSiblings(of: id) { list in
            Array(list[..<i]) + (keep ? [current.withText(rest), nb] : [nb]) + Array(list[(i + 1)...])
        }
        if nb.isEditable || cmd == .table { activate(nb.id, at: 0) } else { endEditing() }
    }

    /// Plus im Griff: neuer Absatz mit „/“ darunter, das Slash-Menü öffnet sofort (wie in PWA & Android).
    func insertSlashBelow(_ id: String) {
        guard let (_, i) = place(id) else { return }
        let b = MdBlock.paragraph("/")
        mutateSiblings(of: id) { list in
            var copy = list
            let target = list.firstIndex(where: { $0.id == id }).map { $0 + 1 } ?? (i + 1)
            copy.insert(b, at: min(target, copy.count))
            return copy
        }
        activate(b.id, at: 1)
        menu = MenuQuery(kind: .slash, blockId: b.id, query: "", end: 1, selected: 0)
    }

    /// `applyLink` (editor-menus.js): „[[suche“ vor dem Caret wird zu `[Titel](#id)`.
    func applyLink(_ page: PageSummary) {
        guard let q = menu, q.kind == .link, let b = blocks.deep(q.blockId) else { return }
        menu = nil
        let full = b.text as NSString
        let end = min(q.end, full.length)
        let start = full.range(of: "[[", options: .backwards, range: NSRange(location: 0, length: end)).location
        let title = PageStyle.title(page).replacingOccurrences(of: "[", with: "").replacingOccurrences(of: "]", with: "")
        let link = "[\(title)](#\(page.id))"
        let len = (link as NSString).length
        if start != NSNotFound {
            let text = full.substring(to: start) + link + full.substring(from: end)
            setTextAt(b.id, text, start + len)
        } else {
            setTextAt(b.id, b.text + link, full.length + len)
        }
    }

    func setTextAt(_ id: String, _ text: String, _ caret: Int) {
        mutate(structural: true) { list in list.mapDeep(id) { $0.withText(text) } }
        activate(id, at: caret)
    }

    // MARK: Inline-Formate und Links

    func format(_ f: InlineFormat) { format(before: f.markers.before, after: f.markers.after) }

    func format(before: String, after: String) {
        guard let b = activeBlock, b.isText, !b.isCode else { return }
        let (text, caret) = wrapMarkers(b.text, selection.location, NSMaxRange(selection), before, after)
        setTextAt(b.id, text, caret)
    }

    func askLink() {
        guard let b = activeBlock, b.isText, !b.isCode else { return }
        linkPrompt = LinkPrompt(id: b.id, start: selection.location, end: NSMaxRange(selection))
    }

    func finishLink(_ url: String?) {
        guard let p = linkPrompt else { return }
        linkPrompt = nil
        guard let full = blocks.deep(p.id)?.text else { return }
        let len = (full as NSString).length
        let href = url?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if href.isEmpty {
            activate(p.id, at: min(p.end, len))
            return
        }
        if p.start == p.end {
            // Ohne Auswahl wird die Adresse selbst zum Linktext.
            let at = min(p.start, len)
            let link = "[\(href)](\(href))"
            let ns = full as NSString
            setTextAt(p.id, ns.substring(to: at) + link + ns.substring(from: at), at + (link as NSString).length)
        } else {
            let (text, caret) = wrapMarkers(full, p.start, p.end, "[", "](\(href))")
            setTextAt(p.id, text, caret)
        }
    }

    // MARK: Tasten

    /// Ob eine Taste hier etwas tut; sonst bleibt sie beim Textfeld (Cursor bewegen, Tab …).
    func wants(_ key: BlockKey, id: String, text: String) -> Bool {
        guard let b = blocks.deep(id) else { return false }
        let ns = text as NSString
        let at = min(selection.location, ns.length)
        switch key {
        case .tab: return b.indent > 0 || b.isCode || b.type == .bullet || b.type == .number || b.type == .todo || menuOpen(id)
        case .shiftTab: return b.indent > 0 || b.isCode
        // Wie editor-keys.js: ↑ verlässt den Block nur am Textanfang, ↓ nur am Textende.
        case .up: return (selection.length == 0 && at == 0) || menuOpen(id)
        case .down: return (selection.length == 0 && at == ns.length) || menuOpen(id)
        case .deleteForward:
            // Wie editor-keys.js: nur Textblöcke verschmelzen, Code bleibt für sich.
            guard selection.length == 0, at == ns.length, !b.isCode,
                  let next = place(id).flatMap({ $0.list[safe: $0.index + 1] }) else { return false }
            return next.isText && !next.isCode
        case .softBreak: return !b.keepsNewlines
        case .format, .link: return b.isText && !b.isCode
        // Erstes ⌘A markiert den Text (System), das zweite wählt alle Blöcke.
        case .selectAll: return selection.location == 0 && selection.length >= ns.length
        default: return true
        }
    }

    func handle(_ key: BlockKey, id: String) {
        switch key {
        case .tab:
            if menuOpen(id) { pickMenuItem() }
            else if let b = blocks.deep(id), b.isCode { insertAtCaret(id, "  ") }
            else { indent(1) }
        case .shiftTab:
            if let b = blocks.deep(id), b.isCode { outdentCodeLine(id) } else { indent(-1) }
        case .up: if menuOpen(id) { moveMenuSelection(-1) } else { focusNeighbor(id, -1) }
        case .down: if menuOpen(id) { moveMenuSelection(1) } else { focusNeighbor(id, 1) }
        case .escape: if menu?.blockId == id { dismissMenu() } else { endEditing() }
        case .softBreak: insertAtCaret(id, "\n")
        case .deleteForward: run(.mergeNext(id: id), on: id)
        case .format(let f): format(f)
        case .link: askLink()
        case .undo: undo()
        case .redo: redo()
        case .duplicate: duplicate(id)
        case .moveUp: moveBlock(id, -1)
        case .moveDown: moveBlock(id, 1)
        case .selectAll: pickAll()
        }
    }

    /// Text an der Auswahl einsetzen, ohne zu teilen (Shift+Enter, Tab im Code).
    private func insertAtCaret(_ id: String, _ s: String) {
        guard let b = blocks.deep(id) else { return }
        let ns = b.text as NSString
        let start = min(selection.location, ns.length)
        let end = min(NSMaxRange(selection), ns.length)
        let text = ns.replacingCharacters(in: NSRange(location: start, length: end - start), with: s)
        setTextAt(id, text, start + (s as NSString).length)
    }

    /// Shift+Tab im Code: bis zu zwei Leerzeichen am Anfang der Caret-Zeile entfernen (wie die PWA).
    private func outdentCodeLine(_ id: String) {
        guard let b = blocks.deep(id) else { return }
        let ns = b.text as NSString
        let caret = min(selection.location, ns.length)
        let lineStart = ns.lineRange(for: NSRange(location: caret, length: 0)).location
        var n = 0
        while n < 2, lineStart + n < ns.length, ns.character(at: lineStart + n) == 0x20 { n += 1 }
        guard n > 0 else { return }
        let text = ns.replacingCharacters(in: NSRange(location: lineStart, length: n), with: "")
        setTextAt(id, text, max(lineStart, caret - n))
    }

    /// ↑ am Anfang bzw. ↓ am Ende: in das nächste Eingabefeld wechseln – über Bilder, Tabellen und Linien
    /// hinweg, in offene Container hinein und am Rand eines Containers hinaus (vorher blieb der Caret stecken).
    private func focusNeighbor(_ id: String, _ dir: Int) {
        var at = id
        while let (sib, i) = place(at) {
            let rest = dir < 0 ? Array(sib[..<i].reversed()) : Array(sib[(i + 1)...])
            if let n = Self.nextEditable(rest, dir) {
                activate(n.id, at: dir < 0 ? (n.text as NSString).length : 0)
                return
            }
            guard let parent = blocks.container(of: at) else { return }
            at = parent.id
        }
    }

    /// Erstes Eingabefeld in `list` (schon in Laufrichtung sortiert); zugeklappte Toggles zählen nicht.
    private static func nextEditable(_ list: [MdBlock], _ dir: Int) -> MdBlock? {
        for b in list {
            if b.isEditable { return b }
            if case .toggle(_, false, _) = b.kind { continue }
            for children in dir < 0 ? b.childLists.reversed() : b.childLists {
                if let hit = nextEditable(dir < 0 ? children.reversed() : children, dir) { return hit }
            }
        }
        return nil
    }

    // MARK: Blockmenü

    /// Block um eine Stelle verschieben (Strg+Shift+↑/↓, Kontextmenü).
    func moveBlock(_ id: String, _ delta: Int) {
        run(.move(id: id, delta: Int32(delta)), on: id)
        if activeId == id { activate(id, at: caret) }
    }

    /// Block vor seinen Nachbarn `before` setzen, ohne ihn ans Ende (Ziehen mit dem Griff).
    func move(_ id: String, before: String?) {
        run(.place(id: id, before: before), on: id, moveFocus: false)
        if activeId == id { activate(id, at: caret) }
    }

    /// Kopie direkt darunter; auch verschachtelte Blöcke bekommen neue IDs.
    func duplicate(_ id: String) {
        run(.duplicate(id: id), on: id)
    }

    /// Farbe setzen: Text- und Hintergrundfarbe schließen sich aus; nil entfernt beide.
    func setColor(_ id: String, _ name: String?, background: Bool) {
        mutate(structural: true) { list in
            list.mapDeep(id) { b in
                var c = b
                c.textColor = name != nil && !background ? name : nil
                c.bgColor = name != nil && background ? name : nil
                return c
            }
        }
    }

    /// `turnInto` (editor.js) über den Kern: Text, Haken und Farben bleiben; Tabellen/Toggles geben ihren
    /// Klartext ab, Code, Tabellen und Bilder werden als Ganzes Kind eines neuen Toggles/Callouts.
    func turnInto(_ id: String, _ to: TurnInto) {
        guard let b = blocks.deep(id) else { return }
        let result = mdTurnInto(block: b, targetType: to.key)
        guard result != b else { return }
        mutate(structural: true) { list in list.mapDeep(id) { _ in result } }
        if result.isEditable { activate(id, at: (result.text as NSString).length) } else if activeId == id { endEditing() }
    }

    /// „Lernkarte erstellen“: Klartext des Blocks als Vorderseite, mit Verweis auf die Seite.
    func cardFromBlock(_ id: String) -> Bool {
        guard let b = blocks.deep(id) else { return false }
        return (attempt("createCard", { try core.createCard(front: markdownPlainText(markdown: b.plainText), back: "", deck: nil, pageId: pageId) })) != nil
    }

    // MARK: Tabellen und Medien

    /// Tabellenzellen geändert; neue Zeilen/Spalten zählen als eigener Verlaufsschritt.
    func setTable(_ id: String, _ rows: [[String]]) {
        guard let b = blocks.deep(id), case .table(let old) = b.kind else { return }
        let structural = old.count != rows.count || old.first?.count != rows.first?.count
        mutate(structural: structural) { list in list.mapDeep(id) { $0.withKind(.table(rows: rows)) } }
    }

    /// Datei im Kern ablegen und als Bild- bzw. Dateiblock hinter `mediaAfter` einfügen. Das Ablegen (Bytes
    /// schreiben, Kern-Sperre) läuft im Hintergrund, nur das Einfügen des Blocks auf dem Hauptthread.
    func addMedia(_ data: Data, mime: String, name: String) async -> Bool {
        let core = core
        let stored = await Task.detached(priority: .userInitiated) {
            attempt("addFile", { try core.addFile(bytes: data, mime: mime, name: name) })
        }.value
        guard let fileId = stored else { return false }
        let kind: MdBlockKind = mime.hasPrefix("image/")
            ? .image(alt: name.replacingOccurrences(of: #"\.[A-Za-z0-9]+$"#, with: "", options: .regularExpression), src: fileId)
            : .file(src: fileId, name: name)
        let nb = MdBlock.make(kind)
        let after = mediaAfter
        let first = mediaFirst
        mediaFirst = false
        mutate(structural: true) { all in
            if first { return [nb] + all }
            guard let after, all.deep(after) != nil else { return all + [nb] }
            return all.withSiblings(of: after) { list in
                guard let i = list.firstIndex(where: { $0.id == after }) else { return list + [nb] }
                let b = list[i]
                if b.isText, !b.isCode, b.text.trimmingCharacters(in: .whitespaces).isEmpty {
                    return Array(list[..<i]) + [nb] + Array(list[(i + 1)...])
                }
                return Array(list[...i]) + [nb] + Array(list[(i + 1)...])
            }
        }
        mediaAfter = nb.id
        return true
    }

    func finishMedia() {
        mediaRequest = nil
        endEditing()
    }

    /// Bilder aus der Zwischenablage hinter `id` einfügen, als PNG bzw. JPEG wie beim Foto-Import.
    func insertImages(_ images: [(data: Data, mime: String)], after id: String?) async {
        await insertFiles(images.enumerated().map { i, im in
            let ext = im.mime == "image/png" ? "png" : "jpg"
            return DroppedFile(data: im.data, mime: im.mime, name: images.count > 1 ? "Bild \(i + 1).\(ext)" : "Bild.\(ext)")
        }, after: id)
    }

    /// Dateien hinter `id` einfügen (ohne: am Ende, mit `first`: am Anfang der Seite). Ein leerer Absatz an der
    /// Stelle wird durch die erste Datei ersetzt.
    func insertFiles(_ files: [DroppedFile], after id: String?, first: Bool = false) async {
        mediaAfter = id ?? blocks.last?.id
        mediaFirst = first
        var n = 0
        for f in files {
            if await addMedia(f.data, mime: f.mime, name: f.name) { n += 1 }
        }
        mediaAfter = nil
        mediaFirst = false
        if let a = activeId, blocks.deep(a) == nil { endEditing() }
        let images = !files.isEmpty && files.allSatisfy { $0.mime.hasPrefix("image/") }
        if n == 0 { showToast(images ? "Bild konnte nicht eingefügt werden." : "Datei konnte nicht gelesen werden.", style: .error) }
        else if images { showToast(n == 1 ? "Bild eingefügt" : "\(n) Bilder eingefügt", style: .success) }
        else { showToast(n == 1 ? "Datei eingefügt" : "\(n) Dateien eingefügt", style: .success) }
    }

    /// Slash „Heft“: neues Heft als Unterseite anlegen und dahinter einbetten.
    private func insertHeft(after id: String) {
        guard let (_, i) = place(id), let heftId = attempt("createHeft", { try core.createHeft(title: "Heft", parentId: pageId, workspaceId: nil) }) else { return }
        mutateSiblings(of: id) { list in Array(list[...i]) + [MdBlock.make(.heft(heftId: heftId))] + Array(list[(i + 1)...]) }
    }
}

extension MdBlock {
    func withKind(_ k: MdBlockKind) -> MdBlock {
        var b = self
        b.kind = k
        return b
    }

    /// Text ohne Struktur (`plainTextOf`, im Kern): auch Tabellenzellen, Spalten und Bild-Alt-Text, damit
    /// „Umwandeln in“ eine Tabelle nicht leert.
    var plainText: String { mdPlainText(block: self) }
}

extension Array where Element == MdBlock {
    func after(_ id: String) -> MdBlock? {
        guard let i = firstIndex(where: { $0.id == id }), i + 1 < count else { return nil }
        return self[i + 1]
    }
}

extension Array {
    subscript(safe i: Int) -> Element? { indices.contains(i) ? self[i] : nil }
}

// MARK: Mehrere Blöcke

/// Mehrfachauswahl wie `selectedBlocks` der PWA (editor.js): oberste Blöcke, gewählt über ⌘A (zweimal),
/// „Auswählen“ im Blockmenü und danach Antippen weiterer Blöcke.
extension NoteModel {
    var isPicking: Bool { !picked.isEmpty }

    /// Gewählte Blöcke in Seitenreihenfolge.
    private var pickedBlocks: [MdBlock] { blocks.filter { picked.contains($0.id) } }

    func togglePick(_ id: String) {
        guard blocks.contains(where: { $0.id == id }) else { return }
        endEditing()
        if picked.contains(id) { picked.remove(id) } else { picked.insert(id) }
    }

    /// Alle Blöcke wählen (zweites ⌘A, wenn der Text des Blocks schon ganz markiert ist).
    // funktion: editor.blockauswahl-tasten
    func pickAll() {
        endEditing()
        picked = Set(blocks.map(\.id))
    }

    func clearPicks() { picked = [] }

    func copyPicked() {
        let md = blocksToMarkdown(blocks: pickedBlocks).trimmingCharacters(in: .newlines)
        guard !md.isEmpty else { return }
        UIPasteboard.general.string = md
        showToast(picked.count == 1 ? "1 Block kopiert" : "\(picked.count) Blöcke kopiert")
    }

    func cutPicked() {
        copyPicked()
        deletePicked()
    }

    func deletePicked() {
        let ids = picked
        guard !ids.isEmpty else { return }
        mutate(structural: true) { list in list.filter { !ids.contains($0.id) } }
        picked = []
    }

    /// Kopie der gewählten Blöcke hinter dem letzten gewählten; danach ist die Kopie gewählt.
    func duplicatePicked() {
        guard let last = blocks.lastIndex(where: { picked.contains($0.id) }) else { return }
        let copy = markdownToBlocks(markdown: blocksToMarkdown(blocks: pickedBlocks))
        mutate(structural: true) { list in Array(list[...last]) + copy + Array(list[(last + 1)...]) }
        picked = Set(copy.map(\.id))
    }
}
