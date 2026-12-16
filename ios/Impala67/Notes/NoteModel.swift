import Foundation
import Observation

/// Zustand einer offenen Notiz wie `EditorViewModel.kt`: Blöcke aus `markdownToBlocks`, aktiver Block,
/// Verlauf, entprelltes Speichern über `updatePage`. Parsen und Schreiben des Markdowns macht der Kern;
/// hier liegen nur die Block-Operationen der Bedienung (Enter teilt, Rücktaste verschmilzt, Umwandeln).
@MainActor @Observable
final class NoteModel {
    let pageId: String
    @ObservationIgnored let core: ImpalaCore

    private(set) var title = ""
    private(set) var blocks: [MdBlock] = []
    /// Block mit Eingabefeld; nil = nur Anzeige.
    private(set) var activeId: String?
    /// Gewünschte Caret-Position (UTF-16) beim Aktivieren; nil = ans Ende.
    private(set) var cursor: Int?
    /// Zählt bei jedem Aktivieren hoch, damit das Eingabefeld den Fokus (neu) setzt.
    private(set) var focusToken = 0
    /// Ein Verlaufsschritt; `title` nur, wenn der Schritt auch den Titel änderte (Version wiederherstellen).
    private struct Step {
        var blocks: [MdBlock]
        var title: String?
    }
    private var undoStack: [Step] = []
    private var redoStack: [Step] = []
    /// Mehrfach ausgewählte (oberste) Blöcke (NoteCommands.swift „Mehrere Blöcke“).
    var picked: Set<String> = []

    /// Auswahl im aktiven Feld (UTF-16), für Umwandeln ohne Sprung und Inline-Formate.
    @ObservationIgnored var selection = NSRange(location: 0, length: 0)
    var caret: Int { selection.location }
    /// Offenes Slash- oder Link-Menü am aktiven Block.
    var menu: MenuQuery?
    /// Per Esc geschlossener Auslöser („Block:Art:Start“): Weitertippen öffnet ihn nicht wieder (wie die PWA).
    @ObservationIgnored var menuDismissed: String?
    /// Link-Adresse wird abgefragt (Strg+K bzw. Link-Knopf).
    var linkPrompt: LinkPrompt?
    /// Dateiauswahl für Bild/PDF/Datei ist offen; neue Blöcke folgen hinter `mediaAfter`.
    var mediaRequest: MediaKind?
    @ObservationIgnored var mediaAfter: String?
    /// Art der Meldung; färbt den Rand wie `.toast.success` / `.toast.error` der PWA.
    enum ToastStyle: Equatable { case info, success, error }

    struct ToastMessage: Equatable {
        let text: String
        let style: ToastStyle
    }

    /// Kurze Meldung unten (wie `toast` der PWA).
    private(set) var toast: ToastMessage?
    @ObservationIgnored private var toastTask: Task<Void, Never>?

    func showToast(_ text: String, style: ToastStyle = .info) {
        toast = ToastMessage(text: text, style: style)
        toastTask?.cancel()
        toastTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(2.2))
            if !Task.isCancelled { self?.toast = nil }
        }
    }
    @ObservationIgnored private var savedTitle = ""
    @ObservationIgnored private var savedMarkdown = ""
    /// Zählt jeden neuen gespeicherten bzw. übernommenen Inhalt. Der Seitenkopf zählt daran die Markierungen
    /// nach, statt bei jedem Speichern die ganze Seite aus dem Kern zu lesen.
    private(set) var savedRevision = 0
    /// Zuletzt gespeicherter bzw. übernommener Markdown-Inhalt.
    var savedContent: String { savedMarkdown }
    /// Listennummern zu `blocks` (Kern-Aufruf über alle Blöcke); reines Tippen ändert sie nicht und rechnet
    /// deshalb nicht neu. nil = neu berechnen.
    @ObservationIgnored private var numbersCache: [String: Int]?
    var listNumbers: [String: Int] {
        if let c = numbersCache { return c }
        let n = mdListNumbers(blocks: blocks).mapValues { Int($0) }
        numbersCache = n
        return n
    }
    @ObservationIgnored private var dirtyTitle = false
    @ObservationIgnored private var dirtyContent = false
    @ObservationIgnored private var lastEdit = Date.distantPast
    @ObservationIgnored private var saveTask: Task<Void, Never>?
    @ObservationIgnored private var remoteRetry: Task<Void, Never>?
    /// Fehlgeschlagene Speicherversuche in Folge (begrenzte Wiederholung wie in der Android-App).
    @ObservationIgnored private var saveFailures = 0
    /// Entprellte Speichervorgänge, die noch in `writer` laufen (fremde Stände solange nicht übernehmen).
    @ObservationIgnored private var pendingWrites = 0
    /// Schreibt der Reihe nach, damit ein Speichern beim Tippen den Hauptthread nicht an der Kern-Sperre
    /// warten lässt (Sync); ein sofortiges Speichern (`flush()`) wartet auf alles davor.
    nonisolated private static let writer = DispatchQueue(label: "impala.note.write", qos: .userInitiated)
    /// Nur Anzeige (Lernkarten): Änderungen bleiben im Speicher, nichts geht in den Kern.
    @ObservationIgnored private var readOnly = false

    var canUndo: Bool { !undoStack.isEmpty }
    var canRedo: Bool { !redoStack.isEmpty }
    var activeBlock: MdBlock? { activeId.flatMap { blocks.deep($0) } }
    /// Nur Anzeige (Lernkarten, Chat): kein Antippen zum Bearbeiten, kein Blockmenü.
    var isReadOnly: Bool { readOnly }

    /// Gelesene Seite: Titel, Markdown und die daraus geparsten Blöcke.
    struct Loaded: Sendable {
        let title: String
        let content: String
        let blocks: [MdBlock]
    }

    /// Seite lesen und parsen, ohne den Hauptthread (Kern-Sperre, Parser); hinter allen noch laufenden
    /// Speichervorgängen, damit ein eben verlassener Stand schon im Kern steht.
    nonisolated static func load(core: ImpalaCore, pageId: String) async -> Loaded? {
        await withCheckedContinuation { cont in
            writer.async {
                let done = Profiler.shared.begin("editor.mount", thresholdMs: 100)
                defer { done() }
                guard let page = core.page(id: pageId) else { return cont.resume(returning: nil) }
                cont.resume(returning: Loaded(title: page.summary.title, content: page.content,
                                              blocks: markdownToBlocks(markdown: page.content)))
            }
        }
    }

    init(core: ImpalaCore, pageId: String, loaded: Loaded?) {
        self.core = core
        self.pageId = pageId
        guard let loaded else { return }
        title = loaded.title
        savedTitle = title
        savedMarkdown = loaded.content
        blocks = loaded.blocks
    }

    /// Markdown ohne Seite anzeigen (Vorder-/Rückseite einer Lernkarte über `MarkdownView`).
    init(core: ImpalaCore, markdown: String) {
        self.core = core
        pageId = ""
        readOnly = true
        blocks = markdownToBlocks(markdown: markdown)
    }

    // MARK: Laden und Speichern

    /// Fremde Änderung (Sync, KI): nur übernehmen, wenn hier nichts ungespeichert ist und gerade niemand
    /// tippt. Liegt nichts Ungespeichertes vor (nur Schreiben läuft noch bzw. Tipp-Pause zu kurz), nach der
    /// Pause erneut prüfen – es kommt kein zweites Ereignis, die Änderung bliebe sonst unsichtbar. Mit
    /// Ungespeichertem gewinnt ohnehin das nächste Speichern, dessen Ereignis hier wieder ankommt.
    func applyRemote() {
        guard !readOnly else { return }
        guard !dirtyTitle, !dirtyContent, pendingWrites == 0, Date().timeIntervalSince(lastEdit) > 1.5 else {
            guard !dirtyTitle, !dirtyContent else { return }
            remoteRetry?.cancel()
            remoteRetry = Task { [weak self] in
                try? await Task.sleep(for: .seconds(1.6))
                guard !Task.isCancelled else { return }
                self?.applyRemote()
            }
            return
        }
        remoteRetry = nil
        guard let page = core.page(id: pageId) else { return }
        if page.summary.title != savedTitle {
            title = page.summary.title
            savedTitle = title
        }
        if page.content != savedMarkdown {
            savedMarkdown = page.content
            savedRevision += 1
            numbersCache = nil
            // Fremder Stand: kein Rückgängig-Schritt – „Rückgängig“ machte sonst die Änderung des anderen Geräts weg.
            // Unveränderte Blöcke behalten ihre IDs: das Eingabefeld des bearbeiteten Blocks bleibt.
            blocks = mdKeepIds(old: blocks, new: markdownToBlocks(markdown: page.content))
            undoStack = []
            redoStack = []
            if let a = activeId, blocks.deep(a) == nil { activeId = nil }
        }
    }

    func setTitle(_ value: String) {
        // Enter im Titel springt in den ersten Block (Titel bleibt einzeilig).
        let clean = value.replacingOccurrences(of: "\n", with: "")
        if clean != value { focusFirst() }
        guard clean != title else { return }
        title = clean
        dirtyTitle = true
        lastEdit = Date()
        scheduleSave()
    }

    private func scheduleSave() {
        guard !readOnly else { return }
        saveTask?.cancel()
        saveTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(450))
            guard !Task.isCancelled else { return }
            self?.flush(wait: false)
        }
    }

    /// Speichern; ohne `wait` im Hintergrund (Pause beim Tippen). Mit `wait` (Seite verlassen, App im
    /// Hintergrund, vor dem Lesen aus dem Kern) steht danach alles im Kern.
    func flush(wait: Bool = true) {
        saveTask?.cancel()
        saveTask = nil
        guard dirtyTitle || dirtyContent else {
            if wait { Self.writer.sync {} }
            return
        }
        let newTitle = dirtyTitle && title != savedTitle ? title : nil
        var md: String?
        if dirtyContent {
            let m = blocksToMarkdown(blocks: blocks)
            if m != savedMarkdown { md = m }
        }
        let (oldTitle, oldMarkdown) = (savedTitle, savedMarkdown)
        dirtyTitle = false
        dirtyContent = false
        if let newTitle { savedTitle = newTitle }
        if let md {
            savedMarkdown = md
            savedRevision += 1
        }
        guard newTitle != nil || md != nil else {
            if wait { Self.writer.sync {} }
            return
        }
        let (core, pageId) = (core, pageId)
        let save = { attempt("updatePage", { try core.updatePage(id: pageId, title: newTitle, content: md) }) != nil }
        // Nicht geschrieben: wieder als ungespeichert markieren (sonst hielte `applyRemote` den alten
        // Kern-Stand für fremd und überschriebe die Eingabe) und begrenzt erneut versuchen.
        let failed = { [weak self] in
            guard let self else { return }
            if let md, savedMarkdown == md { savedMarkdown = oldMarkdown; dirtyContent = true }
            if let newTitle, savedTitle == newTitle { savedTitle = oldTitle; dirtyTitle = true }
            saveFailures += 1
            if saveFailures == 1 { showToast("Seite konnte nicht gespeichert werden", style: .error) }
            if saveFailures <= 5 { scheduleSave() }
        }
        if wait {
            if Self.writer.sync(execute: save) { saveFailures = 0 } else { failed() }
            return
        }
        pendingWrites += 1
        Self.writer.async {
            let ok = save()
            DispatchQueue.main.async { [weak self] in
                self?.pendingWrites -= 1
                if ok { self?.saveFailures = 0 } else { failed() }
            }
        }
    }

    // MARK: Verlauf

    /// Jede Änderung der Blöcke läuft hierüber; Tippen in kurzer Folge ist ein Verlaufsschritt.
    /// `textOnly`: nur Text geändert (Tippen) – Blockarten und damit Listennummern bleiben.
    func mutate(structural: Bool, textOnly: Bool = false, _ change: ([MdBlock]) -> [MdBlock]) {
        let next = change(blocks)
        guard next != blocks else { return }
        let now = Date()
        // Wie `checkpoint` in editor.js: Tippen bis zu einer Pause von 700 ms ist ein Schritt, Struktur sofort.
        if structural || now.timeIntervalSince(lastEdit) > 0.7 {
            undoStack.append(Step(blocks: blocks))
            if undoStack.count > 100 { undoStack.removeFirst() }
        }
        redoStack.removeAll()
        if !textOnly { numbersCache = nil }
        blocks = next
        lastEdit = now
        dirtyContent = true
        scheduleSave()
    }

    /// Älteren Stand aus dem Seitenverlauf übernehmen: neuer Stand im Kern, Rückgängig holt den alten zurück.
    func restoreVersion(title newTitle: String, content: String) {
        let next = markdownToBlocks(markdown: content)
        undoStack.append(Step(blocks: blocks, title: newTitle != title ? title : nil))
        if undoStack.count > 100 { undoStack.removeFirst() }
        redoStack.removeAll()
        activeId = nil
        menu = nil
        numbersCache = nil
        blocks = next
        dirtyContent = true
        if newTitle != title {
            title = newTitle
            dirtyTitle = true
        }
        lastEdit = .distantPast
        flush()
    }

    func undo() {
        guard let prev = undoStack.popLast() else { return }
        redoStack.append(Step(blocks: blocks, title: prev.title == nil ? nil : title))
        restore(prev)
    }

    func redo() {
        guard let next = redoStack.popLast() else { return }
        undoStack.append(Step(blocks: blocks, title: next.title == nil ? nil : title))
        restore(next)
    }

    private func restore(_ step: Step) {
        let list = step.blocks
        numbersCache = nil
        blocks = list
        if let t = step.title, t != title {
            title = t
            dirtyTitle = true
        }
        lastEdit = .distantPast
        dirtyContent = true
        scheduleSave()
        if let a = activeId {
            if list.deep(a) != nil { activate(a, at: nil) } else { activeId = nil }
        }
    }

    // MARK: Fokus

    func activate(_ id: String, at position: Int?) {
        if activeId != id { menu = nil }
        activeId = id
        cursor = position
        focusToken += 1
    }

    func endEditing() {
        activeId = nil
        menu = nil
    }

    /// Eingabefeld hat den Fokus verloren. Ein veraltetes `token` heißt: der Block wurde gerade neu
    /// aktiviert (z. B. umgewandelt) – dann bleibt er aktiv.
    func blurred(_ id: String, token: Int) {
        if activeId == id, token == focusToken, linkPrompt == nil, mediaRequest == nil {
            activeId = nil
            menu = nil
        }
    }

    /// Titel fertig getippt: in den ersten Block springen.
    func focusFirst() {
        if let first = blocks.first {
            if first.isText { activate(first.id, at: 0) }
        } else {
            focusEnd()
        }
    }

    /// Tippen unter den Blöcken: in einen leeren Absatz am Ende schreiben.
    func focusEnd() {
        if let last = blocks.last, last.type == .text, last.text.isEmpty {
            activate(last.id, at: 0)
            return
        }
        let p = MdBlock.paragraph()
        mutate(structural: true) { list in list + [p] }
        activate(p.id, at: 0)
    }

    // MARK: Bearbeiten

    /// Text eines Blocks geändert. Ein neuer Zeilenumbruch teilt den Block (außer in Code und Formel)
    /// bzw. übernimmt den gewählten Menüeintrag; ein Kürzel am Anfang eines Absatzes („# “, „- “, „[] “,
    /// „---“, „```“, „$$“) wandelt ihn um; „/“ und „[[“ öffnen die Menüs.
    func edit(_ id: String, text: String, caret: Int) {
        guard let b = blocks.deep(id) else { return }
        selection = NSRange(location: caret, length: 0)
        let ns = text as NSString
        let at = min(caret, ns.length)
        let added = newlineCount(text) - newlineCount(b.text)
        if !b.keepsNewlines, added > 0 {
            if added == 1, at > 0, ns.character(at: at - 1) == 10 {
                let before = ns.substring(to: at - 1), after = ns.substring(from: at)
                if menu != nil, menu?.blockId == id {
                    // Enter im offenen Menü: Eintrag übernehmen statt teilen.
                    mutate(structural: false) { list in list.mapDeep(id) { $0.withText(before + after) } }
                    selection = NSRange(location: at - 1, length: 0)
                    pickMenuItem()
                    return
                }
                split(id, lines: [before, after], caretFromEnd: ns.length - at)
            } else {
                split(id, lines: text.components(separatedBy: "\n"), caretFromEnd: ns.length - at)
            }
            return
        }
        if b.type == .text {
            // Live-Markdown-Kürzel (wie in web/editor.js:1065-1085)
            // „—-“ / „–-“: Intelligente Gedankenstriche machen aus „--“ einen Strich.
            if text == "---" || text == "—-" || text == "–-" {
                guard let (_, i) = place(id) else { return }
                menu = nil
                let after = MdBlock.paragraph("")
                mutateSiblings(of: id) { list in
                    Array(list[..<i]) + [MdBlock.make(.divider), after] + Array(list[(i + 1)...])
                }
                activate(after.id, at: 0)
                return
            }
            // Nur „```sprache“ als ganzer Text mit Caret am Ende (wie die PWA): sonst würden drei
            // Backticks vor bestehendem Text diesen zur „Sprache“ machen und er wäre weg.
            if at == ns.length, text.hasPrefix("```"),
               !text.dropFirst(3).contains(where: { $0.isWhitespace || $0 == "`" }) {
                menu = nil
                let lang = String(text.dropFirst(3)).trimmingCharacters(in: .whitespaces)
                let language = lang.isEmpty ? "javascript" : lang
                mutate(structural: true) { list in
                    list.mapDeep(id) { $0.withKind(.code(language: language, text: "")) }
                }
                activate(id, at: 0)
                return
            }
            if text == "$$" {
                menu = nil
                mutate(structural: true) { list in
                    list.mapDeep(id) { $0.withKind(.math(text: "")) }
                }
                activate(id, at: 0)
                return
            }
            // Kürzel nur direkt nach dem Tippen des Leerzeichens (wie PWA/Android), nicht wenn Löschen
            // zufällig „1. “ vor dem Caret übrig lässt.
            let typedSpace = at > 0 && ns.character(at: at - 1) == 32 && ns.length > b.text.utf16.count
            if typedSpace, let t = shortcutType(ns.substring(to: at)) {
                let rest = ns.substring(from: at)
                mutate(structural: true) { list in
                    list.mapDeep(id) { b in
                        let c = b.withText(rest).converted(to: t.type)
                        return t.checked ? c.toggledTodo() : c
                    }
                }
                activate(id, at: 0)
                return
            }
        }
        mutate(structural: false, textOnly: true) { list in list.mapDeep(id) { $0.withText(text) } }
        if !b.keepsNewlines { updateMenu(id, text: text, caret: at) }
    }

    private func newlineCount(_ s: String) -> Int { s.utf16.reduce(0) { $0 + ($1 == 10 ? 1 : 0) } }

    /// Enter (oder eingefügte Zeilen): der Text des Blocks wird auf `lines` aufgeteilt. `caretFromEnd`: so
    /// viele UTF-16-Zeichen stehen hinter dem Caret (er landet im letzten Teil davor).
    func split(_ id: String, lines: [String], caretFromEnd: Int = 0) {
        guard let (sib, i) = place(id), let firstLine = lines.first else { return }
        let b = sib[i]
        let emptyEnter = lines.count == 2 && lines[0].isEmpty && lines[1].isEmpty
        if lines.count == 2, lines[0].isEmpty, !lines[1].isEmpty {
            // Enter am Anfang eines Blocks mit Text: leerer Block DARÜBER, der Block selbst bleibt
            // (editor-keys.js). Sonst wanderte der Text in einen Absatz darunter – eine Überschrift verlor
            // ihre Art, ein erledigtes To-do seinen Haken, beide ihre Farbe.
            let above: MdBlock
            if case .listItem = b.kind { above = b.continuation().withText("") } else { above = .paragraph() }
            let same = b.withText(lines[1])
            mutateSiblings(of: id) { list in Array(list[..<i]) + [above, same] + Array(list[(i + 1)...]) }
            activate(id, at: 0)
            return
        }
        if emptyEnter, b.isListOrQuote {
            // Enter in leerer Zeile beendet die Liste bzw. rückt aus.
            let outdent = b.indent > 0
            mutate(structural: true) { list in
                list.mapDeep(id) { outdent ? $0.indented(-1) : $0.converted(to: .text) }
            }
            activate(id, at: 0)
            return
        }
        if emptyEnter, b.type == .text, sib.count > 1, i == sib.count - 1, let box = blocks.container(of: id) {
            // Enter im leeren letzten Absatz eines Callouts/Toggles bzw. einer Spalte: dahinter weiterschreiben.
            mutate(structural: true) { list in
                list.withSiblings(of: id) { l in l.filter { $0.id != id } }
                    .withSiblings(of: box.id) { l in
                        guard let j = l.firstIndex(where: { $0.id == box.id }) else { return l }
                        return Array(l[...j]) + [b] + Array(l[(j + 1)...])
                    }
            }
            activate(id, at: 0)
            return
        }
        let head = b.withText(firstLine)
        var prev = b
        var tail: [MdBlock] = []
        for line in lines.dropFirst() {
            let next = prev.continuation().withText(line)
            tail.append(next)
            prev = next
        }
        guard let last = tail.last else { return }
        mutateSiblings(of: id) { list in Array(list[..<i]) + [head] + tail + Array(list[(i + 1)...]) }
        activate(last.id, at: max(0, last.text.utf16.count - caretFromEnd))
    }

    /// Rücktaste am Blockanfang: erst ausrücken bzw. zum Absatz machen, dann mit dem vorigen verschmelzen.
    func backspaceAtStart(_ id: String) {
        guard let (sib, i) = place(id) else { return }
        let b = sib[i]
        guard b.isText else { return }
        // Codeblock mit Inhalt bleibt (handleCodeKeys in web/editor-keys.js): erst ein leerer wird zu Text.
        if b.isCode, !b.text.isEmpty { return }
        if b.indent > 0 {
            mutate(structural: true) { list in list.mapDeep(id) { $0.indented(-1) } }
        } else if b.type != .text {
            mutate(structural: true) { list in list.mapDeep(id) { $0.converted(to: .text) } }
            activate(id, at: 0)
        } else if i > 0 {
            let prev = sib[i - 1]
            if prev.isText, !prev.isCode {
                let join = prev.text.utf16.count
                let merged = prev.withText(prev.text + b.text)
                mutateSiblings(of: id) { list in Array(list[..<(i - 1)]) + [merged] + Array(list[(i + 1)...]) }
                activate(prev.id, at: join)
            } else if b.text.isEmpty {
                delete(id)
            } else if prev.isCode {
                // Text nie in einen Codeblock ziehen (wie editor-keys.js): nur ans Code-Ende springen.
                activate(prev.id, at: prev.text.utf16.count)
            }
        } else if b.text.isEmpty, sib.count > 1 {
            // Leerer erster Kind-Absatz: entfernen, weiter im nächsten.
            delete(id)
        }
    }

    func indent(_ delta: Int) {
        guard let id = activeId else { return }
        mutate(structural: true) { list in list.mapDeep(id) { $0.indented(delta) } }
    }

    func convert(_ type: BlockType) {
        guard let id = activeId else { return }
        mutate(structural: true) { list in list.mapDeep(id) { $0.isText ? $0.converted(to: type) : $0 } }
        activate(id, at: caret)
    }

    func toggleTodo(_ id: String) {
        mutate(structural: true) { list in list.mapDeep(id) { b in b.toggledTodo() } }
    }

    /// Toggle auf-/zuklappen; der Zustand wird mitgespeichert (editor.js: `b.open = !b.open`).
    func toggleOpen(_ id: String) {
        mutate(structural: false) { list in list.mapDeep(id) { b in b.toggledOpen() } }
    }

    /// Toggle-Titel ändern.
    func setToggleSummary(_ id: String, summary: String) {
        mutate(structural: false) { list in
            list.mapDeep(id) { b in
                if case .toggle(_, let isOpen, let children) = b.kind {
                    var copy = b
                    copy.kind = .toggle(summary: summary, open: isOpen, children: children)
                    return copy
                }
                return b
            }
        }
    }

    /// Kastenfarbe eine weiter schalten, Reihenfolge wie `data-bcalloutcolor` in web/editor.js.
    func cycleCalloutColor(_ id: String) {
        let order = ["blue", "green", "yellow", "red", "gray", "purple"]
        mutate(structural: false) { list in
            list.mapDeep(id) { b in
                guard case .callout(let color, let children) = b.kind else { return b }
                let next = order[((order.firstIndex(of: color.isEmpty ? "blue" : color) ?? -1) + 1) % order.count]
                return b.withKind(.callout(color: next, children: children))
            }
        }
    }

    func deleteActive() {
        if let id = activeId { delete(id) }
    }

    func delete(_ id: String) {
        guard let (sib, i) = place(id) else { return }
        mutateSiblings(of: id) { list in list.filter { $0.id != id } }
        guard activeId == id else { return }
        if i > 0, sib[i - 1].isText {
            activate(sib[i - 1].id, at: nil)
        } else if i + 1 < sib.count, sib[i + 1].isText {
            activate(sib[i + 1].id, at: 0)
        } else {
            activeId = nil
        }
    }

    /// Markdown eines Blocks für die Rohtext-Bearbeitung (Tabellen, Callouts, Bilder …).
    func rawOf(_ block: MdBlock) -> String { blocksToMarkdown(blocks: [block]) }

    /// Rohtext fertig: wieder in Blöcke umwandeln (0, 1 oder mehrere).
    func commitRaw(_ id: String, markdown: String) {
        guard let (sib, i) = place(id), markdown != blocksToMarkdown(blocks: [sib[i]]) else { return }
        var parsed = markdownToBlocks(markdown: markdown)
        if parsed.count == 1 { parsed[0].id = id }
        mutateSiblings(of: id) { list in Array(list[..<i]) + parsed + Array(list[(i + 1)...]) }
    }

    // MARK: Verschachtelte Blöcke

    /// Liste, in der `id` steht (auch Kinder von Callout, Toggle und Spalten), und seine Stelle darin.
    func place(_ id: String) -> (list: [MdBlock], index: Int)? {
        guard let list = blocks.siblings(of: id), let i = list.firstIndex(where: { $0.id == id }) else { return nil }
        return (list, i)
    }

    /// Strukturänderung an der Liste, in der `id` steht.
    func mutateSiblings(of id: String, _ change: ([MdBlock]) -> [MdBlock]) {
        mutate(structural: true) { $0.withSiblings(of: id, change) }
    }
}
