import SwiftUI

/// Eine Nachricht je nach Art (`role`) wie `ChatParts.kt`; Gedanken und Werkzeuge zeigt `FlowBlock`.
struct ChatMessageRow: View {
    let message: ChatMessage
    let onEdit: (String) -> Void
    @Environment(ChatModel.self) private var chat

    var body: some View {
        switch message.role {
        case "user":
            UserBubble(message: message, enabled: !chat.running) {
                if let mid = message.mid, let text = chat.editFrom(mid) { onEdit(text) }
            }
        case "assistant":
            if message.mid == nil || message.mid != chat.refining { AssistantMessage(message: message) }
        case "edit": EditCard(message: message, enabled: !chat.running) {
            if let mid = message.mid { chat.undo(mid) }
        }
        case "question": QuestionCard(message: message) { option in if let mid = message.mid { chat.answer(mid, option: option) } }
        default: EmptyView()
        }
    }
}

/// Nutzernachricht (rechts, Blase `--bubble`) mit Stift „Bearbeiten“.
private struct UserBubble: View {
    let message: ChatMessage
    let enabled: Bool
    let onEdit: () -> Void
    /// Dekodiertes Bild und Dateiname, einmal je Nachricht im Hintergrund (nicht im Body je Token der Antwort).
    @State private var decoded = Decoded(image: nil, name: nil)

    private struct Decoded {
        let image: UIImage?
        let name: String?
    }

    /// Ändert sich nur, wenn die Nachricht selbst eine andere wird (Länge statt Inhalt: die Data-URL ist groß).
    private struct DecodeKey: Hashable {
        let mid: String?
        let imageLength: Int?
        let extraLength: Int
    }

    var body: some View {
        HStack(alignment: .top, spacing: Space.s1) {
            Spacer(minLength: 40)
            if message.mid != nil {
                Button(action: onEdit) { Icon("pen", size: 12).foregroundStyle(Impala.text2.opacity(0.6)).frame(width: 26, height: 26) }
                    .pressable()
                    .disabled(!enabled)
                    .accessibilityLabel("Nachricht bearbeiten")
            }
            VStack(alignment: .leading, spacing: Space.s1) {
                if let img = decoded.image {
                    Image(uiImage: img).resizable().scaledToFit().frame(maxWidth: 220, maxHeight: 180)
                        .clipShape(RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
                } else if let name = decoded.name {
                    Text(name).font(.system(size: TextSize.xs, weight: .medium)).foregroundStyle(Impala.text2)
                }
                if let text = message.content, !text.isEmpty {
                    Text(text).font(.system(size: TextSize.base)).foregroundStyle(Impala.text).textSelection(.enabled)
                }
            }
            .padding(.horizontal, Space.s3)
            .padding(.vertical, Space.s2)
            .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
        }
        .task(id: DecodeKey(mid: message.mid, imageLength: message.image?.utf8.count, extraLength: message.extraJson.utf8.count)) {
            let image = message.image, extra = message.extraJson
            let result = await Task.detached(priority: .userInitiated) { Self.decode(image: image, extraJson: extra) }.value
            if !Task.isCancelled { decoded = result }
        }
    }

    nonisolated private static func decode(image: String?, extraJson: String) -> Decoded {
        Decoded(image: attachedImage(image), name: attachmentName(image: image, extraJson: extraJson))
    }

    /// Angehängtes Bild (Data-URL) als Vorschau.
    nonisolated private static func attachedImage(_ url: String?) -> UIImage? {
        guard let url, let comma = url.firstIndex(of: ","), url.hasPrefix("data:"),
              let data = Data(base64Encoded: String(url[url.index(after: comma)...])) else { return nil }
        return UIImage(data: data)
    }

    /// Angehängte Datei (`extra.pdfFile`/`textFile`), nur als Name.
    nonisolated private static func attachmentName(image: String?, extraJson: String) -> String? {
        let extra = (try? JSONSerialization.jsonObject(with: Data(extraJson.utf8))) as? [String: Any] ?? [:]
        if let f = extra["pdfFile"] as? [String: Any] { return "PDF · " + (f["name"] as? String ?? "") }
        if let f = extra["textFile"] as? [String: Any] { return "Datei · " + (f["name"] as? String ?? "") }
        return image != nil ? "Bild" : nil
    }
}

/// Antwort als Markdown über die Blöcke des Notiz-Editors, darunter als Symbole „Kopieren“ und „Anpassen“.
private struct AssistantMessage: View {
    let message: ChatMessage
    @Environment(ImpalaStore.self) private var store
    @Environment(ChatModel.self) private var chat

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s1) {
            MarkdownView(message.content ?? "", core: store.core)
            HStack(spacing: 0) {
                SmallAction(icon: "copy", label: "Kopieren") {
                    UIPasteboard.general.string = message.content ?? ""
                    chat.show("Antwort kopiert.")
                }
                Menu {
                    ForEach(refineModes, id: \.id) { r in
                        Button(r.label) { if let mid = message.mid { chat.refine(mid, r) } }
                    }
                } label: {
                    SmallActionLabel(icon: "sparkles", label: "Anpassen")
                }
                .disabled(chat.running || message.mid == nil)
            }
            .padding(.leading, -14)
            .sensoryFeedback(.success, trigger: chat.notice) { _, n in n == "Antwort kopiert." }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

private struct SmallAction: View {
    let icon: String
    let label: String
    let action: () -> Void
    var body: some View {
        Button(action: action) { SmallActionLabel(icon: icon, label: label) }.pressable()
    }
}

/// Nur Symbol, gedämpft (`.msg-tool-btn` der PWA); Tippfläche 44 pt.
private struct SmallActionLabel: View {
    let icon: String
    let label: String
    var body: some View {
        Icon(icon, size: 15)
            .foregroundStyle(Impala.text2.opacity(0.6))
            .frame(width: 44, height: 44)
            .contentShape(Rectangle())
            .accessibilityLabel(label)
    }
}

/// Stufen von „Anpassen“ aus dem Kern (`impala_ai::ablauf`).
private let refineModes = refineOptions()

// funktion: lernen.chat-ablauf
/// Pille des Ablaufs („Nachgedacht · 3 Schritte“, `.flow-toggle` der PWA).
private struct FlowPill: View {
    let label: String
    @Binding var expanded: Bool

    var body: some View {
        Button {
            withAnimation(.smooth(duration: 0.25)) { expanded.toggle() }
        } label: {
            HStack(spacing: Space.s2) {
                Icon("bulb", size: 14)
                Text(label).font(.system(size: TextSize.sm, weight: .medium))
                Icon("chevron-right", size: 11).rotationEffect(.degrees(expanded ? 90 : 0))
            }
            .foregroundStyle(Impala.text2)
            .padding(.horizontal, Space.s3)
            .frame(minHeight: 32)
            .background(Impala.surface, in: Capsule())
            // Tippfläche 44 pt, die Pille bleibt schlank
            .contentShape(Rectangle().inset(by: -6))
        }
        .buttonStyle(.plain)
        .accessibilityValue(expanded ? "aufgeklappt" : "eingeklappt")
    }
}

/// Text der Einträge steht unter der Beschriftung der Pille (Rand + Symbol + Abstand).
private let flowIndent = Space.s3 + 14 + Space.s2

/// Gedanken und Werkzeuge zwischen Frage und Antwort als eine Zeile; Antippen zeigt die Einträge.
struct FlowBlock: View {
    let label: String
    let steps: [ChatMessage]
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            FlowPill(label: label, expanded: $expanded)
            if expanded {
                ForEach(Array(steps.enumerated()), id: \.offset) { _, m in
                    if m.role == "tool" {
                        HStack(alignment: .firstTextBaseline, spacing: Space.s2) {
                            Icon("gear", size: 14)
                            Text(toolText(m))
                        }
                        .foregroundStyle(m.error == true ? Impala.danger : Impala.text2)
                        .padding(.leading, Space.s3)
                    } else {
                        Text((m.reasoning ?? "").trimmingCharacters(in: .whitespacesAndNewlines))
                            .foregroundStyle(Impala.text2)
                            .padding(.leading, flowIndent)
                    }
                }
                .font(.system(size: TextSize.sm))
                .transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func toolText(_ m: ChatMessage) -> String {
        let detail = (m.detail ?? "").trimmingCharacters(in: .whitespaces)
        return toolLabel(name: m.name ?? "") + (detail.isEmpty ? "" : " · " + detail)
    }
}

/// Gedankengang während der Antwort: die letzten zwei Zeilen, ausklappbar (`thinkingLiveHtml`).
private struct ThinkLive: View {
    let text: String
    @State private var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            FlowPill(label: "Denkt nach…", expanded: $expanded)
            Text(shown)
                .font(.system(size: TextSize.sm))
                .foregroundStyle(Impala.text2)
                .padding(.leading, flowIndent)
        }
    }

    private var shown: String {
        if expanded { return text }
        return text.trimmingCharacters(in: .whitespacesAndNewlines).components(separatedBy: "\n").suffix(2).joined(separator: "\n")
    }
}

// funktion: lernen.aenderungskarte
/// Änderungs-Karte mit „Änderungen anzeigen“ (Seiten-Diff) und „Rückgängig“ (`editCardHtml`).
private struct EditCard: View {
    let message: ChatMessage
    let enabled: Bool
    let onUndo: () -> Void
    @State private var changeSet: ChatChangeSet?
    @State private var presentedChanges: ChatChangeSet?

    private struct ParseKey: Hashable {
        let mid: String?
        let extraLength: Int
    }

    var body: some View {
        let summary = message.summary ?? "KI-Änderungen"
        let undone = message.undone == true
        VStack(alignment: .leading, spacing: Space.s1) {
            Text(summary).font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.text)
            if let changes = changeSet {
                Text(undone ? "Rückgängig gemacht" : "Atomar gespeichert")
                    .font(.system(size: TextSize.xs))
                    .foregroundStyle(Impala.text2)
                    .contentTransition(.opacity)
                HStack(spacing: Space.s2) {
                    Button { presentedChanges = changes } label: {
                        Text("Änderungen anzeigen")
                            .font(.system(size: TextSize.xs, weight: .medium))
                            .foregroundStyle(Impala.text)
                            .lineLimit(1)
                            .padding(.horizontal, Space.s2)
                            .padding(.vertical, Space.s1)
                            .background(Impala.surfaceHover, in: RoundedRectangle(cornerRadius: Radius.xs, style: .continuous))
                    }
                    .pressable()
                    Spacer(minLength: Space.s2)
                    undoButton(undone: undone)
                }
                .padding(.top, 2)
            } else {
                HStack {
                    Text(undone ? "Rückgängig gemacht" : "Atomar gespeichert")
                        .font(.system(size: TextSize.xs))
                        .foregroundStyle(Impala.text2)
                        .contentTransition(.opacity)
                    Spacer()
                    undoButton(undone: undone)
                }
            }
        }
        .padding(Space.s3)
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.md, style: .continuous).stroke(Impala.edge))
        .animation(.smooth, value: undone)
        .sensoryFeedback(.impact(weight: .light), trigger: undone)
        .task(id: ParseKey(mid: message.mid, extraLength: message.extraJson.utf8.count)) {
            let extra = message.extraJson
            guard extra.utf8.count > 2 else { changeSet = nil; return }
            let parsed = await Task.detached(priority: .userInitiated) { ChatChangeSet.parse(extraJson: extra) }.value
            if !Task.isCancelled { changeSet = parsed }
        }
        .sheet(item: $presentedChanges) { changes in
            ChatDiffSheet(
                title: summary,
                changes: changes,
                undone: undone,
                canUndo: !undone && enabled,
                onUndo: onUndo
            )
        }
    }

    private func undoButton(undone: Bool) -> some View {
        Button(action: onUndo) {
            Text("↺ Rückgängig")
                .font(.system(size: TextSize.xs, weight: .medium))
                .foregroundStyle(undone ? Impala.text2.opacity(0.4) : Impala.accent)
                .lineLimit(1)
                .padding(.horizontal, Space.s2)
                .padding(.vertical, Space.s1)
        }
        .pressable()
        .disabled(undone || !enabled)
    }
}

/// Rückfrage (`ask_choice`, Bestätigung löschender Änderungen): Optionen als Knöpfe.
private struct QuestionCard: View {
    let message: ChatMessage
    let onAnswer: (String) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            Text("Rückfrage").font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2)
            Text(message.question ?? "").font(.system(size: TextSize.base)).foregroundStyle(Impala.text)
            if message.answered == true {
                HStack(spacing: Space.s1) {
                    Icon("check", size: 14).foregroundStyle(Impala.success)
                    Text(message.answer ?? "").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.text)
                }
                .transition(.blurReplace)
            } else {
                ForEach(message.options ?? [], id: \.self) { option in
                    Button { onAnswer(option) } label: {
                        Text(option)
                            .font(.system(size: TextSize.sm))
                            .foregroundStyle(Impala.text)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, Space.s3)
                            .padding(.vertical, Space.s2)
                            .overlay(RoundedRectangle(cornerRadius: Radius.sm, style: .continuous).stroke(Impala.edge))
                    }
                    .pressable()
                }
            }
        }
        .padding(Space.s3)
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.md, style: .continuous).stroke(Impala.edge))
        .animation(.smooth, value: message.answered)
    }
}

/// Antwort in Arbeit: Gedankengang, gestreamter Entwurf oder Statuszeile. Liest Entwurf und Gedankengang selbst,
/// damit je Token nur dieser Block neu zeichnet und nicht der ganze Verlauf.
struct LiveBlock: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ChatModel.self) private var chat

    var body: some View {
        let thinking = chat.thinking, draft = chat.draft, tool = chat.tool
        VStack(alignment: .leading, spacing: Space.s2) {
            if !thinking.isEmpty { ThinkLive(text: thinking) }
            if !draft.isEmpty {
                MarkdownView(draft, core: store.core)
            } else if thinking.isEmpty || tool != nil {
                Text(tool.map { toolLabel(name: $0) + " …" } ?? "Denkt nach…")
                    .font(.system(size: TextSize.sm).italic())
                    .foregroundStyle(Impala.text2)
                    .phaseAnimator([0.45, 1]) { t, o in t.opacity(o) } animation: { _ in .easeInOut(duration: 0.8) }
                    .contentTransition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Fehler des Laufs mit dem Weg zu den KI-Einstellungen.
struct ChatErrorBox: View {
    let error: ChatRunError
    @Environment(ShellModel.self) private var shell

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            Text("Fehler: " + error.message).font(.system(size: TextSize.sm)).foregroundStyle(Impala.danger)
            Button("KI-Einstellungen öffnen") { shell.sheet = .settings }
                .font(.system(size: TextSize.sm, weight: .medium))
                .tint(Impala.accent)
        }
        .padding(Space.s3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Impala.danger.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
    }
}
