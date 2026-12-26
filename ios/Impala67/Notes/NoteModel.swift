import Foundation
import Observation

/// Zustand einer offenen Notiz wie `EditorViewModel.kt`: Blöcke aus `markdownToBlocks`, aktiver Block,
/// entprelltes Speichern über `updatePage`. Parsen und Schreiben des Markdowns, Tastenregeln (Enter,
/// Rücktaste, Einrücken …) und Verlauf macht der Kern (`MdEditSession`).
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
    /// Kern-Sitzung zu `blocks`, angelegt bei der ersten Änderung; nil = noch kein Verlauf.
    @ObservationIgnored private var editSession: MdEditSession?
    private(set) var canUndo = false
    private(set) var canRedo = false
    /// Mehrfach ausgewählte (oberste) Blöcke (NoteCommands.swift „Mehrere Blöcke“).
    var picked: Set<String> = []

    /// Auswahl im aktiven Feld (UTF-16), für Umwandeln ohne Sprung und Inline-Formate.
    @ObservationIgnored var selection = NSRange(location: 0, length: 0)
    /// Zuletzt gewählte Blockfarbe (⇧⌘H / „Farbe wiederholen“, Standard wie `lastColor` in web/editor.js).
    @ObservationIgnored var lastBlockColor: (name: String?, background: Bool) = ("yellow", true)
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
    /// Die nächste Datei kommt an den Anfang der Seite (Ablegen über dem ersten Block).
    @ObservationIgnored var mediaFirst = false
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
    /// Ausgangsstand fürs Speichern (`savePage`); nur auf `writer` lesen und schreiben.
    private final class Source: @unchecked Sendable {
        var markdown: String
        init(_ markdown: String) { self.markdown = markdown }
    }
    @ObservationIgnored private var source = Source("")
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
    // funktion: editor.oeffnen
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
        source = Source(loaded.content)
        blocks = loaded.blocks
    }

    /// Markdown ohne Seite anzeigen (Vorder-/Rückseite einer Lernkarte über `MarkdownView`).
    init(core: ImpalaCore, blocks: [MdBlock]) {
        self.core = core
        pageId = ""
        readOnly = true
        self.blocks = blocks
    }

    // MARK: Laden und Speichern

    /// Fremde Änderung (Sync, KI): nur übernehmen, wenn hier nichts ungespeichert ist und gerade niemand
    /// tippt. Liegt nichts Ungespeichertes vor (nur Schreiben läuft noch bzw. Tipp-Pause zu kurz), nach der
    /// Pause erneut prüfen – es kommt kein zweites Ereignis, die Änderung bliebe sonst unsichtbar. Ungespeichertes
    /// führt das nächste Speichern mit ihr zusammen (`savePage`), dessen Ereignis hier wieder ankommt.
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
            source = Source(page.content)
            savedRevision += 1
            numbersCache = nil
            // Fremder Stand: kein Rückgängig-Schritt – „Rückgängig“ machte sonst die Änderung des anderen Geräts weg.
            // Unveränderte Blöcke behalten ihre IDs: das Eingabefeld des bearbeiteten Blocks bleibt.
            blocks = mdKeepIds(old: blocks, new: markdownToBlocks(markdown: page.content))
            editSession = nil
            updateHistoryFlags()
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
        // Hält das Modell bis zum Speichern: Kommt ein Bild erst nach dem Verlassen der Seite an oder schlug das
        // Speichern dabei fehl, ginge die Änderung sonst mit dem Modell verloren.
        saveTask = Task {
            try? await Task.sleep(for: .milliseconds(450))
            guard !Task.isCancelled else { return }
            flush(wait: false)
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
        let (core, pageId, source) = (core, pageId, source)
        // nil: nicht geschrieben; true: mit einer fremden Änderung zusammengeführt.
        let save = { () -> Bool? in
            let merged = attempt("savePage", {
                try core.savePage(id: pageId, title: newTitle, content: md, base: source.markdown)
            })
            if merged != nil, let md { source.markdown = md }
            return merged
        }
        // Nicht geschrieben: wieder als ungespeichert markieren (sonst hielte `applyRemote` den alten
        // Kern-Stand für fremd und überschriebe die Eingabe) und begrenzt erneut versuchen.
        let failed = { [self] in
            if let md, savedMarkdown == md { savedMarkdown = oldMarkdown; dirtyContent = true }
            if let newTitle, savedTitle == newTitle { savedTitle = oldTitle; dirtyTitle = true }
            saveFailures += 1
            if saveFailures == 1 { showToast("Seite konnte nicht gespeichert werden", style: .error) }
            if saveFailures <= 5 { scheduleSave() }
        }
        if wait {
            guard let merged = Self.writer.sync(execute: save) else { return failed() }
            saveFailures = 0
            if merged { applyRemote() }
            return
        }
        pendingWrites += 1
        Self.writer.async {
            let merged = save()
            DispatchQueue.main.async { [self] in
                pendingWrites -= 1
                guard let merged else { return failed() }
                saveFailures = 0
                if merged { applyRemote() }
            }
        }
    }

    // MARK: Verlauf

    /// Jede Änderung der Blöcke läuft hierüber; Tippen in kurzer Folge ist ein Verlaufsschritt.
    /// `textOnly`: nur Text geändert (Tippen) – Blockarten und damit Listennummern bleiben.
    func mutate(structural: Bool, textOnly: Bool = false, _ change: ([MdBlock]) -> [MdBlock]) {
        let next = change(blocks)
        guard let patch = MdPatch(old: blocks, new: next) else { return }
        report(patch, next, typing: !structural)
        changed(next, textOnly: textOnly)
    }

    private var session: MdEditSession {
        if let s = editSession { return s }
        let s = MdEditSession(blocks: blocks)
        editSession = s
        return s
    }

    private var nowMs: Double { ProcessInfo.processInfo.systemUptime * 1000 }

    /// Eigene Änderung an die Sitzung melden, solange `blocks` noch der alte Stand ist.
    private func report(_ patch: MdPatch, _ next: [MdBlock], typing: Bool, meta: String = "") {
        let ok = session.splice(len: UInt32(blocks.count), patch: patch, typing: typing, nowMs: nowMs, meta: meta)
        // Passt der Stand nicht (dürfte nie vorkommen), gilt der der App.
        if !ok { session.replace(blocks: next, keepHistory: true) }
    }

    private func changed(_ next: [MdBlock], textOnly: Bool = false) {
        if !textOnly { numbersCache = nil }
        blocks = next
        lastEdit = Date()
        // Tippen zählt als Eingabe: Ohne das galt langes Schreiben nach 3 Minuten als Leerlauf.
        LearningTracker.shared.poke()
        dirtyContent = true
        updateHistoryFlags()
        scheduleSave()
    }

    private func updateHistoryFlags() {
        // Nur bei echtem Wechsel setzen: Jedes Setzen zeichnet sonst je Tastendruck den Seitenkopf neu, der dabei
        // Arbeitsbereiche und Elternseiten aus dem Kern liest.
        let (undo, redo) = (editSession?.peek(redo: false) != nil, editSession?.peek(redo: true) != nil)
        if canUndo != undo { canUndo = undo }
        if canRedo != redo { canRedo = redo }
    }

    /// Tastendruck oder Menübefehl am Block `id` nach den Regeln des Kerns (core/impala-markdown/src/ops.rs,
    /// gleich in allen Versionen). `moveFocus`: Caret danach passend setzen.
    @discardableResult
    func run(_ command: MdCommand, on id: String, moveFocus: Bool = true) -> MdEdit {
        let below = place(id).flatMap { $0.list[safe: $0.index + 1] }
        let edit = session.run(command: command, nowMs: nowMs)
        if let patch = edit.patch {
            var next = blocks
            next.apply(patch)
            changed(next)
        }
        if moveFocus { moveCaret(edit.focus) }
        // Der bearbeitete Block ist weg und es gab kein Ziel mit Eingabefeld (Bild, Trennlinie …).
        if let a = activeId, blocks.deep(a) == nil {
            if moveFocus, let below, below.isEditable, blocks.deep(below.id) != nil { activate(below.id, at: 0) } else { endEditing() }
        }
        return edit
    }

    private func moveCaret(_ focus: MdFocus?) {
        switch focus {
        case .text(let id, let offset): activate(id, at: Int(offset))
        case .end(let id): activate(id, at: nil)
        case .inside(let id):
            if let b = blocks.deep(id), let target = [b].lastEditable { activate(target.id, at: nil) }
        case .summary, .select, nil: break
        }
    }

    /// Älteren Stand aus dem Seitenverlauf übernehmen: neuer Stand im Kern, Rückgängig holt den alten zurück.
    func restoreVersion(title newTitle: String, content: String) {
        let next = markdownToBlocks(markdown: content)
        let patch = MdPatch(old: blocks, new: next) ?? MdPatch(from: 0, removed: 0, blocks: [])
        report(patch, next, typing: false, meta: newTitle != title ? Self.titleMark + title : "")
        activeId = nil
        menu = nil
        changed(next)
        if newTitle != title {
            title = newTitle
            dirtyTitle = true
        }
        lastEdit = .distantPast
        flush()
    }

    /// Kennzeichen im `meta` eines Schritts, der auch den Titel änderte; dahinter steht der Titel.
    private static let titleMark = "titel:"

    func undo() { step(redo: false) }

    func redo() { step(redo: true) }

    private func step(redo: Bool) {
        guard let s = editSession, let meta = s.peek(redo: redo) else { return }
        let withTitle = meta.hasPrefix(Self.titleMark)
        guard let step = s.step(redo: redo, meta: withTitle ? Self.titleMark + title : "") else { return }
        var next = blocks
        next.apply(step.patch)
        changed(next)
        lastEdit = .distantPast
        if withTitle {
            title = String(meta.dropFirst(Self.titleMark.count))
            dirtyTitle = true
        }
        if let a = activeId {
            if blocks.deep(a) != nil { activate(a, at: nil) } else { activeId = nil }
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
    // funktion: editor.live-kuerzel
    func edit(_ id: String, text: String, caret: Int) {
        guard let b = blocks.deep(id) else { return }
        selection = NSRange(location: caret, length: 0)
        let ns = text as NSString
        let at = min(caret, ns.length)
        let added = newlineCount(text) - newlineCount(b.text)
        if !b.keepsNewlines, added > 0 {
            if added == 1, at > 0, ns.character(at: at - 1) == 10 {
                let before = ns.substring(to: at - 1), after = ns.substring(from: at)
                if menuOpen(id) {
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
        run(.split(id: id, lines: lines, tail: UInt32(max(0, caretFromEnd))), on: id)
    }

    /// Rücktaste am Blockanfang.
    func backspaceAtStart(_ id: String) {
        guard let (sib, i) = place(id) else { return }
        let edit = run(.backspace(id: id), on: id)
        // Die PWA springt hier in den Toggle-Titel; ohne Eingabefeld dafür fällt nur der leere Absatz weg.
        if case .summary = edit.focus, sib.count > 1, sib[i].text.trimmingCharacters(in: .whitespaces).isEmpty { delete(id) }
    }

    func indent(_ delta: Int) {
        guard let id = activeId else { return }
        run(.indent(id: id, delta: Int32(delta)), on: id)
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

    /// Sprache eines Codeblocks ändern (editor.js: leer = `text`).
    func setCodeLanguage(_ id: String, _ language: String) {
        let name = language.trimmingCharacters(in: .whitespacesAndNewlines)
        mutate(structural: true) { list in
            list.mapDeep(id) { b in
                guard case .code(_, let text) = b.kind else { return b }
                return b.withKind(.code(language: name.isEmpty ? "text" : name, text: text))
            }
        }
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

    /// Letzte Farbe auf den ganzen Block anwenden (Menü „Farbe wiederholen“).
    func repeatLastColor(_ id: String) {
        setColor(id, lastBlockColor.name, background: lastBlockColor.background)
    }

    /// ⇧⌘H: letzte Farbe auf den markierten Text (`colorWrap` in web/editor.js), ohne Auswahl auf den Block.
    func repeatColorShortcut(_ id: String) {
        guard selection.length > 0, activeId == id, let name = lastBlockColor.name else { return repeatLastColor(id) }
        format(before: lastBlockColor.background ? "{bg-\(name)}" : "{\(name)}", after: "{/}")
    }

    func deleteActive() {
        if let id = activeId { delete(id) }
    }

    func delete(_ id: String) {
        run(.delete(id: id), on: id, moveFocus: activeId == id)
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
