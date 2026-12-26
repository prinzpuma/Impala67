import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

// funktion: lernen.leerer-chat
/// Chatverlauf mit Eingabe (`ChatView.kt`, `web/chat-*.js`): im KI-Panel rechts und als Tab `chat:<id>`.
/// `chat`: Chat des Panels bzw. des Tabs; `activePageId`: geöffnete Seite als Kontext (im Tab keiner).
struct ChatView: View {
    let chat: ChatModel
    let activePageId: String?
    var wide = false
    @FocusState private var focused: Bool

    var body: some View {
        let input = Binding(get: { chat.inputDraft }, set: { chat.inputDraft = $0 })
        ScrollViewReader { proxy in
            ScrollView {
                // VStack statt LazyVStack: Mit dem Anker unten sprang die Liste beim Streamen und Nachladen,
                // weil die geschätzten Höhen der noch nicht gebauten Zeilen ständig korrigiert wurden.
                VStack(alignment: .leading, spacing: Space.s3) {
                    ForEach(ChatRow.rows(chat.messages)) { row in
                        Group {
                            if let label = row.flow {
                                FlowBlock(label: label, steps: row.messages)
                            } else {
                                ChatMessageRow(message: row.messages[0]) { text in chat.inputDraft = text; focused = true }
                            }
                        }
                        .transition(.asymmetric(insertion: .opacity.combined(with: .offset(y: 8)), removal: .opacity))
                    }
                    if chat.running { LiveBlock().transition(.opacity) }
                    if let e = chat.error { ChatErrorBox(error: e).transition(.opacity) }
                    Color.clear.frame(height: 1).id("end")
                }
                .padding(.horizontal, wide ? Space.s6 : Space.s3)
                .padding(.vertical, Space.s3)
                .frame(maxWidth: wide ? 760 : .infinity)
                .frame(maxWidth: .infinity)
                .animation(.smooth(duration: 0.3), value: chat.messages.count)
                .animation(.smooth(duration: 0.3), value: chat.running)
            }
            // Ein Chat öffnet beim neuesten Eintrag und bleibt beim Streamen unten.
            .defaultScrollAnchor(.bottom, for: .initialOffset)
            .defaultScrollAnchor(.bottom, for: .sizeChanges)
            .scrollDismissesKeyboard(.interactively)
            // Neuer Chat (`.chat-start` der PWA): nur die Überschrift, die Eingabe steht unten wie sonst.
            .overlay {
                if chat.messages.isEmpty && !chat.running && chat.error == nil {
                    Text("Was möchtest du heute verstehen?")
                        .font(.system(size: TextSize.lg, weight: .semibold))
                        .foregroundStyle(Impala.text)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, Space.s4)
                        .allowsHitTesting(false)
                }
            }
            .onChange(of: chat.messages.count) { withAnimation(.smooth) { proxy.scrollTo("end", anchor: .bottom) } }
            .onChange(of: chat.chatId) { proxy.scrollTo("end", anchor: .bottom) }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            if wide {
                ChatFullHead()
                    .padding(.horizontal, Space.s6)
                    .padding(.top, Space.s3)
                    .padding(.bottom, Space.s1)
                    .frame(maxWidth: 760)
                    .frame(maxWidth: .infinity)
                    .background(Impala.panel)
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            Composer(input: input, focused: $focused, activePageId: activePageId)
                .padding(.horizontal, wide ? Space.s6 : Space.s2)
                .padding(.bottom, Space.s2)
                .frame(maxWidth: wide ? 760 : .infinity)
                .frame(maxWidth: .infinity)
        }
        .overlay(alignment: .top) {
            if let n = chat.notice {
                Text(n)
                    .font(.system(size: TextSize.sm, weight: .medium))
                    .padding(.horizontal, Space.s3)
                    .padding(.vertical, Space.s2)
                    .impalaGlass()
                    .padding(.top, Space.s2)
                    .transition(.move(edge: .top).combined(with: .opacity))
            }
        }
        .animation(.bouncy(duration: 0.35), value: chat.notice)
        .environment(chat)
    }
}

// funktion: lernen.vollbild-kopf
/// Kopf des Vollbild-Chats (`web/render-chat.js` `.chat-full-head`): Titel „✦ …“ und KI-Status-Chip.
private struct ChatFullHead: View {
    @Environment(ChatModel.self) private var chat
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @State private var chatTitle = ""

    private struct TitleKey: Hashable {
        let chatId: String
        let rev: Int
    }

    var body: some View {
        let displayTitle = chatTitle.isEmpty ? "Neuer Chat" : chatTitle
        let statusChat = shell.chat
        let state = statusChat.online
        HStack(spacing: Space.s2) {
            Text("✦ \(displayTitle)")
                .font(.system(size: TextSize.md, weight: .semibold))
                .foregroundStyle(Impala.text)
                .lineLimit(1)
                .truncationMode(.tail)
            Spacer(minLength: 0)
            Button {
                if state == false { shell.sheet = .settings } else { statusChat.refreshModels(force: true) }
            } label: {
                HStack(spacing: Space.s1) {
                    Circle()
                        .fill(state == true ? Impala.success : state == false ? Impala.danger : Impala.text2.opacity(0.5))
                        .frame(width: 7, height: 7)
                    Text(state == true ? "KI online" : state == false ? "KI offline" : "KI …")
                        .font(.system(size: TextSize.xs))
                        .foregroundStyle(Impala.text2)
                        .contentTransition(.opacity)
                }
                .padding(.horizontal, Space.s2)
                .padding(.vertical, 2)
                .background(Impala.surface, in: Capsule())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("KI-Status")
            .accessibilityValue(state == true ? "KI online" : state == false ? "KI offline" : "KI wird geprüft")
            .animation(.smooth, value: state)
        }
        .frame(minHeight: 28)
        .onAppear { statusChat.refreshModels() }
        .task(id: TitleKey(chatId: chat.chatId, rev: store.chatsRevision)) {
            let id = chat.chatId
            let core = store.core
            let loaded = await Task.detached(priority: .utility) {
                core.chat(id: id)?.title.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            }.value
            if !Task.isCancelled { chatTitle = loaded }
        }
    }
}

/// Zeile des Verlaufs: eine Nachricht oder – mit `flow` als Beschriftung – gebündelte Gedanken und Werkzeuge
/// (`impala_ai::ablauf`). Feste Identität (Nachrichten-ID), damit beim Nachladen aus dem Kern oder beim
/// Kürzen („Bearbeiten“) keine Zeile den Zustand einer anderen erbt.
private struct ChatRow: Identifiable {
    let id: String
    let flow: String?
    let messages: [ChatMessage]

    static func rows(_ messages: [ChatMessage]) -> [ChatRow] {
        let flows = chatFlows(steps: messages.map { m in
            switch m.role {
            case "thought": .thought
            case "tool": m.error == true ? .toolFailed : .tool
            default: .other
            }
        })
        let byStart = Dictionary(uniqueKeysWithValues: flows.map { (Int($0.start), $0) })
        var seen = Set<String>()
        var rows: [ChatRow] = []
        rows.reserveCapacity(messages.count)
        var i = 0
        while i < messages.count {
            let m = messages[i], flow = byStart[i]
            let end = i + Int(flow?.len ?? 1)
            var id = m.mid.map { "\($0)|\(m.role)" } ?? "#\(i)"
            if !seen.insert(id).inserted { id += "#\(i)" }
            rows.append(ChatRow(id: id, flow: flow?.label, messages: Array(messages[i..<end])))
            i = end
        }
        return rows
    }
}

/// Eingabeleiste in Liquid Glass: Seitenkontext-Chip, Anhang, Textfeld, Anhängen (📎), Diktat,
/// Modellmenü, Senden bzw. Stopp.
private struct Composer: View {
    @Binding var input: String
    var focused: FocusState<Bool>.Binding
    let activePageId: String?
    @Environment(ImpalaStore.self) private var store
    @Environment(ChatModel.self) private var chat
    @Namespace private var glass
    @State private var dictation = Dictation()
    @State private var photo: PhotosPickerItem?
    @State private var pickPhoto = false
    @State private var pickFile = false
    @State private var attachError: String?
    /// Zusammenfassung der geöffneten Seite (Kontext-Chip, Heft-Anhang); im Hintergrund gelesen, nicht im Body je Token.
    @State private var contextPage: PageSummary?

    private struct ContextKey: Hashable {
        let pageId: String?
        let meta: Int
    }

    var body: some View {
        let canSend = sendable
        // Beim Seitenwechsel nie die Zusammenfassung der alten Seite zeigen.
        let page = contextPage.flatMap { $0.id == activePageId ? $0 : nil }
        let heft = page.flatMap { $0.kind == .heft ? $0 : nil }
        VStack(alignment: .leading, spacing: Space.s2) {
            if let page {
                ContextChip(page: page)
            }
            if let att = chat.attachment {
                AttachmentChip(attachment: att) { withAnimation(.snappy) { chat.attachment = nil } }
                    .transition(.scale(scale: 0.9, anchor: .leading).combined(with: .opacity))
            }
            if dictation.listening {
                Text(dictation.partial.isEmpty ? "Ich höre zu …" : dictation.partial)
                    .font(.system(size: TextSize.sm))
                    .foregroundStyle(Impala.text2)
                    .lineLimit(2)
            }
            TextField("Frag deinen KI-Coach…", text: typed, axis: .vertical)
                .font(.system(size: TextSize.base))
                .lineLimit(1...8)
                .focused(focused)
                .onKeyPress(.return, phases: .down) { press in
                    // Enter sendet, Shift+Enter bricht um (wie die PWA).
                    if press.modifiers.contains(.shift) { return .ignored }
                    submit()
                    return .handled
                }
            HStack(spacing: Space.s2) {
                Menu {
                    Button { pickPhoto = true } label: { Label { Text("Foto") } icon: { Icon("image") } }
                    Button { pickFile = true } label: { Label { Text("Datei oder PDF") } icon: { Icon("file") } }
                    if let heft {
                        Button {
                            attach(ChatAttachment.heftPage(core: store.core, pageId: heft.id), fail: "Heftseite konnte nicht gelesen werden.")
                        } label: { Label { Text("Heftseite anhängen") } icon: { Icon("pen-tool") } }
                    }
                } label: {
                    Icon("paperclip", size: 15).foregroundStyle(Impala.text2).frame(width: 30, height: 30).contentShape(Rectangle())
                }
                .accessibilityLabel("Anhängen")
                Button { dictation.toggle() } label: {
                    Icon("mic", size: 15)
                        .foregroundStyle(dictation.listening ? Impala.accent : Impala.text2)
                        .symbolEffect(.pulse, isActive: dictation.listening)
                        .frame(width: 30, height: 30)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(dictation.listening ? "Diktat beenden" : "Diktieren")
                ModelMenu()
                Spacer(minLength: 0)
                GlassEffectContainer {
                    if chat.running {
                        RoundButton(icon: "stop", label: "Antwort abbrechen", prominent: false) { chat.stop() }
                            .glassEffectID("send", in: glass)
                    } else {
                        RoundButton(icon: "arrow-up", label: "Senden", prominent: canSend) { submit() }
                            .disabled(!canSend)
                            .glassEffectID("send", in: glass)
                    }
                }
                .animation(.bouncy(duration: 0.3), value: chat.running)
            }
        }
        .padding(.horizontal, Space.s3)
        .padding(.vertical, Space.s2)
        .impalaGlass(in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .sensoryFeedback(.impact(weight: .light), trigger: chat.running) { _, now in now }
        .animation(.snappy, value: chat.attachment?.id)
        .animation(.snappy, value: dictation.listening)
        .task(id: ContextKey(pageId: activePageId, meta: store.pageMetaRevision)) {
            guard let id = activePageId else { contextPage = nil; return }
            let core = store.core
            let summary = await Task.detached(priority: .userInitiated) { core.page(id: id)?.summary }.value
            if !Task.isCancelled { contextPage = summary }
        }
        .onAppear {
            dictation.onFinal = { said in
                let base = input.trimmingCharacters(in: .whitespaces)
                input = base.isEmpty ? said : base + " " + said
            }
            takeDictationRequest()
        }
        // Ansicht weg: Mikrofon aus, der erkannte Text bleibt im Entwurf dieses Chats.
        .onDisappear { dictation.stop() }
        // ⌥Leertaste (`ShellShortcuts`): Diktat starten/beenden wie `VOICE.toggle("side")` der PWA.
        .onChange(of: chat.dictationRequest) { takeDictationRequest() }
        .photosPicker(isPresented: $pickPhoto, selection: $photo, matching: .images)
        .onChange(of: photo) { _, item in
            guard let item else { return }
            photo = nil
            Task {
                let data = try? await item.loadTransferable(type: Data.self)
                // Im Hintergrund: Ein großes Kamerafoto zu entpacken und zu verkleinern hielte die Oberfläche an.
                let att = await Task.detached(priority: .userInitiated) {
                    data.flatMap(UIImage.init(data:)).flatMap { ChatAttachment.image($0, name: "Foto") }
                }.value
                attach(att, fail: "Foto konnte nicht gelesen werden.")
            }
        }
        .fileImporter(isPresented: $pickFile, allowedContentTypes: [.pdf, .image, .plainText, .text, .commaSeparatedText, .json, .sourceCode, .data]) { result in
            guard case .success(let url) = result else { return }
            // Im Hintergrund: Der Text eines ganzen Skripts hielte die Oberfläche sekundenlang an.
            Task {
                let att = await Task.detached(priority: .userInitiated) { ChatAttachment.file(url) }.value
                attach(att, fail: "Datei konnte nicht gelesen werden (PDF ohne Text oder kein Textformat).")
            }
        }
        .alert("Anhang", isPresented: Binding(get: { attachError != nil || dictation.error != nil },
                                              set: { if !$0 { attachError = nil; dictation.error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: { Text(attachError ?? dictation.error ?? "") }
    }

    /// Eingabe über die Tastatur. Eine sehr lange Einfügung (> 600 Zeichen oder > 15 Zeilen) wird wie
    /// `handlePaste` in web/chat-fullscreen.js zum Anhang „geklebter-text.txt“ statt das Feld zu fluten.
    /// Programmatisch gesetzter Text (Bearbeiten, Vorschläge, Diktat) läuft nicht hier durch.
    private var typed: Binding<String> {
        Binding(get: { input }, set: { next in
            let old = input
            if next.count >= old.count + 16 {
                let head = next.commonPrefix(with: old)
                let newRest = next.dropFirst(head.count), oldRest = old.dropFirst(head.count)
                let tail = String(newRest.reversed()).commonPrefix(with: String(oldRest.reversed())).count
                let inserted = String(newRest.dropLast(tail))
                if inserted.count > 600 || inserted.split(separator: "\n", omittingEmptySubsequences: false).count > 15 {
                    chat.attachment = ChatAttachment.pastedText(inserted)
                    return
                }
            }
            input = next
        })
    }

    private func takeDictationRequest() {
        guard chat.dictationRequest else { return }
        chat.dictationRequest = false
        dictation.toggle()
    }

    private func attach(_ att: ChatAttachment?, fail: String) {
        if let att { chat.attachment = att } else { attachError = fail }
    }

    /// Text oder nur ein Anhang (den Auftrag dazu ergänzt der Kern).
    private var sendable: Bool {
        chat.attachment != nil || !input.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private func submit() {
        if dictation.listening { dictation.stop() }
        guard !chat.running, sendable else { return }
        chat.send(input, activePageId: activePageId)
        input = ""
    }
}

/// Anhang über dem Textfeld: Vorschau bzw. Dateisymbol, Name, ✕ entfernt ihn.
private struct AttachmentChip: View {
    let attachment: ChatAttachment
    let onRemove: () -> Void

    var body: some View {
        HStack(spacing: Space.s2) {
            if let img = attachment.preview {
                Image(uiImage: img).resizable().scaledToFill().frame(width: 34, height: 34)
                    .clipShape(RoundedRectangle(cornerRadius: Radius.xs, style: .continuous))
            } else {
                Icon("file", size: 14).foregroundStyle(Impala.text2).frame(width: 34, height: 34)
                    .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.xs, style: .continuous))
            }
            Text(attachment.name).font(.system(size: TextSize.xs, weight: .medium)).foregroundStyle(Impala.text).lineLimit(1)
            Button(action: onRemove) { Icon("x", size: 10).foregroundStyle(Impala.text2).frame(width: 24, height: 24).contentShape(Rectangle()) }
                .buttonStyle(.plain)
                .accessibilityLabel("Anhang entfernen")
        }
        .padding(.trailing, Space.s1)
        .padding(Space.s1)
        .background(Impala.surface.opacity(0.6), in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
    }
}

/// Runder Knopf der Eingabe (Senden: Akzent, Stopp: getöntes Glas).
private struct RoundButton: View {
    let icon: String
    let label: String
    let prominent: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Icon(icon, size: 15)
                .foregroundStyle(prominent ? Impala.onAccent : Impala.text)
                .frame(width: 34, height: 34)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .glassEffect(prominent ? .regular.tint(Impala.accent).interactive() : .regular.interactive(), in: Circle())
        .accessibilityLabel(label)
        .keyboardShortcut(icon == "stop" ? KeyEquivalent(".") : .return, modifiers: .command)
    }
}

/// Seitenkontext-Chip: Inhalt der offenen Seite geht mit; ✕ schaltet ihn für diese Seite ab.
private struct ContextChip: View {
    let page: PageSummary
    @Environment(ChatModel.self) private var chat

    var body: some View {
        let off = chat.contextOff.contains(page.id)
        let sent = chat.contextSent.flatMap { $0.pageId == page.id ? $0 : nil }
        Button {
            withAnimation(.snappy) {
                if off { chat.contextOff.remove(page.id) } else { chat.contextOff.insert(page.id) }
            }
        } label: {
            HStack(spacing: Space.s1) {
                Icon(page.kind == .heft ? "pen-tool" : "file", size: 12)
                VStack(alignment: .leading, spacing: 0) {
                    Text(page.title.isEmpty ? "Ohne Titel" : page.title)
                        .font(.system(size: TextSize.xs, weight: .medium))
                        .foregroundStyle(Impala.text)
                        .lineLimit(1)
                    Text(off ? "Seitenkontext aus · antippen zum Mitsenden"
                         : sent.map { $0.sent < $0.total ? "Anfang mitgesendet (\($0.sent) von \($0.total) Zeichen)" : "Seitenkontext · wird mitgesendet" }
                         ?? "Seitenkontext · wird mitgesendet")
                        .font(.system(size: 11))
                        .lineLimit(1)
                }
                if !off { Icon("x", size: 10) }
            }
            .foregroundStyle(Impala.text2)
            .opacity(off ? 0.6 : 1)
            .padding(.horizontal, Space.s2)
            .padding(.vertical, Space.s1)
            .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(off ? "Seitenkontext wieder mitsenden" : "Seitenkontext entfernen")
    }
}

/// Modellmenü (render.js `modelMenuInnerHtml`): Favoriten, Modelle je Quelle, Denkaufwand, Einstellungen.
// funktion: lernen.modellwahl
struct ModelMenu: View {
    @Environment(ShellModel.self) private var shell
    @Environment(ImpalaStore.self) private var store
    @AppStorage(AiSettings.favModelsKey) private var favModelsRaw = ""

    var body: some View {
        let chat = shell.chat
        let _ = store.settingsRevision
        let s = chat.settings
        let favSet = AiSettings.parseFavorites(favModelsRaw)
        let favLive = chat.models.filter { favSet.contains(AiSettings.modelKey($0)) }
        let thinkingMode = s.thinkingMode
        Menu {
            if !favLive.isEmpty {
                Section("Favoriten ★") {
                    ForEach(favLive, id: \.self) { m in
                        modelMenuItem(m, active: isActive(m, s), favorite: true, chat: chat)
                    }
                }
            }
            Section("Verfügbare Modelle") {
                if chat.modelsLoading { Text("Modelle werden aktualisiert…") }
                ForEach(s.sources) { src in
                    let list = chat.models.filter { $0.providerId == src.id && !favSet.contains(AiSettings.modelKey($0)) }
                    if !list.isEmpty {
                        Menu(src.label) {
                            ForEach(list, id: \.self) { m in
                                modelMenuItem(m, active: isActive(m, s), favorite: false, chat: chat)
                            }
                        }
                    }
                }
                if chat.models.isEmpty && !chat.modelsLoading { Text("Gerade ist kein Modell erreichbar oder geladen.") }
            }
            Section("Denkaufwand") {
                thinkingMenuItem("Automatisch", mode: "auto", activeMode: thinkingMode) {
                    chat.setThinkingMode(enabled: true, level: "auto")
                }
                thinkingMenuItem("Reduziert", mode: "reduced", activeMode: thinkingMode) {
                    chat.setThinkingMode(enabled: false, level: "reduced")
                }
                thinkingMenuItem("Aus", mode: "off", activeMode: thinkingMode) {
                    chat.setThinkingMode(enabled: false, level: "off")
                }
            }
            Section {
                if !s.model.isEmpty {
                    let current = AiModel(id: s.model, providerId: s.activeId)
                    let isCurrentFav = favSet.contains(AiSettings.modelKey(current))
                    Button {
                        chat.toggleFavorite(current)
                    } label: {
                        Label(
                            isCurrentFav ? "Aus Favoriten entfernen" : "Als Favorit merken",
                            systemImage: isCurrentFav ? "star.slash" : "star"
                        )
                    }
                }
                Button("Modell-Liste neu laden") { chat.refreshModels(force: true) }
                Button("KI-Einstellungen …") { shell.sheet = .settings }
            }
        } label: {
            HStack(spacing: Space.s1) {
                Icon("model", size: 13)
                Text(s.label).font(.system(size: TextSize.xs)).lineLimit(1)
                Icon("chevron-down", size: 10)
            }
            .foregroundStyle(Impala.text2)
            .padding(.horizontal, Space.s2)
            .frame(minHeight: 28)
            .contentShape(Rectangle())
        }
        .menuOrder(.fixed)
        .onAppear { chat.refreshModels() }
    }

    @ViewBuilder
    private func modelMenuItem(_ m: AiModel, active: Bool, favorite: Bool, chat: ChatModel) -> some View {
        Button {
            chat.select(m)
        } label: {
            if active && favorite {
                Label("\(modelName(m.id)) ★", systemImage: "checkmark")
            } else if active {
                Label(modelName(m.id), systemImage: "checkmark")
            } else if favorite {
                Label(modelName(m.id), systemImage: "star.fill")
            } else {
                Text(modelName(m.id))
            }
        }
    }

    @ViewBuilder
    private func thinkingMenuItem(_ title: String, mode: String, activeMode: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            if activeMode == mode {
                Label(title, systemImage: "checkmark")
            } else {
                Text(title)
            }
        }
    }

    private func isActive(_ m: AiModel, _ s: AiSettings) -> Bool {
        m.providerId == s.activeId && m.id == s.model
    }

    private func modelName(_ id: String) -> String { id == "impala-ai" ? "Impala AI" : id }
}
