import SwiftUI

// funktion: lernen.chat-gruppen, shell.chat-mehrfachauswahl
/// Chat-Liste der Seitenleiste (Pille „Chat“, `ChatList.kt` bzw. `renderChatList` der PWA): neuer Chat,
/// gespeicherte Chats (zuletzt geänderte zuerst). Antippen öffnet den Chat als Tab wie die PWA
/// (`data-chat` → `openPage("chat:…")`), Halten: neuer Tab, Umbenennen, Auswählen, Löschen. In der Auswahl
/// ersetzt eine Leiste („N ausgewählt“, Alle, ✕, Löschen) den Kopf; Antippen wählt dann aus statt zu öffnen.
struct ChatList: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Namespace private var rows
    @State private var renaming: ChatInfo?
    @State private var title = ""
    @State private var deleting: Set<String>?
    @State private var busy: Set<String>?
    /// Nur zur Laufzeit, wie `S.chatSelection`.
    @State private var selection: Set<String> = []
    @State private var list: [ChatInfo] = []
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let openChat = shell.active.flatMap { $0.hasPrefix("chat:") ? String($0.dropFirst(5)) : nil }
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 1) {
                if selection.isEmpty { newChat } else { selectionBar }
                if list.isEmpty {
                    Text("Noch keine gespeicherten Chats.")
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text2)
                        .padding(Space.s2)
                }
                // Nach Zeit gruppiert wie die PWA („Heute“, „Gestern“ …) statt Zeitangabe je Zeile
                ForEach(groups, id: \.label) { group in
                    if !group.label.isEmpty {
                        Text(group.label)
                            .font(.system(size: TextSize.xs, weight: .semibold))
                            .foregroundStyle(Impala.text2)
                            .padding(.horizontal, Space.s2)
                            .padding(.top, Space.s3)
                            .padding(.bottom, Space.s1)
                    }
                    ForEach(group.chats, id: \.id) { info in
                        row(info, active: openChat == info.id)
                    }
                }
            }
            .animation(.smooth(duration: 0.25), value: list.map(\.id))
        }
        .scrollIndicators(.hidden)
        .task(id: store.chatsRevision) {
            let core = store.core
            let loaded = await Task.detached(priority: .userInitiated) { core.chats() }.value
            guard !Task.isCancelled else { return }
            list = loaded
            // Gelöschte Chats (auch von anderen Geräten) fallen aus der Auswahl.
            selection.formIntersection(loaded.map(\.id))
        }
        .sensoryFeedback(.selection, trigger: selection)
        .alert("Chat umbenennen", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Titel", text: $title)
            Button("Speichern") { if let r = renaming { shell.chat.rename(r.id, title) } }
            Button("Abbrechen", role: .cancel) {}
        }
        .confirmationDialog(
            deleting?.count == 1 ? "Chat löschen" : "Chats löschen",
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
            titleVisibility: .visible,
            presenting: deleting
        ) { ids in
            Button("Löschen", role: .destructive) { delete(ids) }
            Button("Abbrechen", role: .cancel) {}
        } message: { ids in
            Text(deleteMessage(ids))
        }
        .alert("Die KI antwortet noch", isPresented: Binding(get: { busy != nil }, set: { if !$0 { busy = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text("Die KI antwortet in \(busy?.count == 1 ? "diesem Chat" : "einem der Chats") noch — bitte kurz warten.")
        }
    }

    private var newChat: some View {
        Button {
            withAnimation(.smooth) { shell.openNewChat() }
        } label: {
            HStack(spacing: Space.s2) {
                Icon("plus", size: 14)
                Text("Neuer Chat").font(.system(size: TextSize.sm))
                Spacer(minLength: 0)
            }
            .foregroundStyle(Impala.text2)
            .padding(.horizontal, Space.s2)
            .frame(minHeight: 34)
        }
        .pressable()
    }

    /// Kopf in der Auswahl (`.chat-selbar`).
    private var selectionBar: some View {
        HStack(spacing: 0) {
            Text("\(selection.count) ausgewählt")
                .font(.system(size: TextSize.sm))
                .monospacedDigit()
                .contentTransition(.numericText(value: Double(selection.count)))
                .foregroundStyle(Impala.text)
                .lineLimit(1)
            Spacer(minLength: Space.s1)
            Button { select(Set(list.map(\.id))) } label: {
                Text("Alle").font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).frame(minWidth: 40, minHeight: 34).contentShape(Rectangle())
            }
            .accessibilityLabel("Alle Chats auswählen")
            Button { select([]) } label: {
                Icon("x", size: 14).foregroundStyle(Impala.text2).frame(width: 36, height: 34).contentShape(Rectangle())
            }
            .accessibilityLabel("Auswahl aufheben")
            Button { askDelete(selection) } label: {
                Icon("trash", size: 15).foregroundStyle(Impala.danger).frame(width: 36, height: 34).contentShape(Rectangle())
            }
            .accessibilityLabel("Ausgewählte Chats löschen")
        }
        .buttonStyle(.plain)
        .padding(.leading, Space.s2)
        .frame(minHeight: 34)
    }

    private func select(_ ids: Set<String>) {
        withAnimation(.snappy(duration: 0.2)) { selection = ids }
    }

    private func toggle(_ id: String) { select(selection.symmetricDifference([id])) }

    private func askDelete(_ ids: Set<String>) {
        if shell.chatsBusy(ids) { busy = ids } else { deleting = ids }
    }

    private func delete(_ ids: Set<String>) {
        // Zwischen Rückfrage und Antippen kann eine Antwort begonnen haben.
        if shell.chatsBusy(ids) { busy = ids; return }
        shell.deleteChats(ids)
        select(selection.subtracting(ids))
    }

    private func deleteMessage(_ ids: Set<String>) -> String {
        guard ids.count == 1, let chat = list.first(where: { ids.contains($0.id) }) else {
            return "\(ids.count) Chats wirklich löschen? Das kann nicht rückgängig gemacht werden."
        }
        return "„\(chat.title.isEmpty ? "Chat" : chat.title)“ wirklich löschen? Das kann nicht rückgängig gemacht werden."
    }

    private var groups: [(label: String, chats: [ChatInfo])] {
        let now = Int64(Date().timeIntervalSince1970 * 1000)
        var out: [(label: String, chats: [ChatInfo])] = []
        for chat in list {
            let label = dayGroup(iso: chat.updated, nowMs: now, zone: SystemZone.shared)
            if out.last?.label == label { out[out.count - 1].chats.append(chat) } else { out.append((label, [chat])) }
        }
        return out
    }

    private func row(_ info: ChatInfo, active: Bool) -> some View {
        let selecting = !selection.isEmpty
        let selected = selection.contains(info.id)
        return Button {
            if selecting { toggle(info.id) } else { withAnimation(.smooth) { shell.open("chat:" + info.id) } }
        } label: {
            HStack(spacing: Space.s2) {
                if selecting {
                    Icon(selected ? "check-square" : "square", size: 16)
                        .foregroundStyle(selected ? Impala.accent : Impala.text2)
                        .transition(.opacity.combined(with: .move(edge: .leading)))
                }
                Text(info.title.isEmpty ? "Chat" : info.title)
                    .font(.system(size: TextSize.sm, weight: active ? .medium : .regular))
                    .foregroundStyle(Impala.text)
                    .lineLimit(1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.s2)
            .padding(.vertical, density == AppDensity.compact.rawValue ? 4 : 8)
            .frame(minHeight: density == AppDensity.compact.rawValue ? 32 : 40)
            .background {
                if active {
                    RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                        .fill(Impala.activeTint)
                        .matchedGeometryEffect(id: "row", in: rows)
                } else if selected {
                    RoundedRectangle(cornerRadius: Radius.sm, style: .continuous).fill(Impala.activeTint)
                }
            }
        }
        .pressable()
        .hoverEffect(.highlight)
        .contextMenu {
            Button { shell.openNewTab("chat:" + info.id) } label: {
                Label { Text("In eigenem Tab öffnen") } icon: { Icon("external") }
            }
            Button { title = info.title; renaming = info } label: {
                Label { Text("Umbenennen") } icon: { Icon("pen") }
            }
            Button { toggle(info.id) } label: {
                Label { Text(selected ? "Abwählen" : "Auswählen") } icon: { Icon(selected ? "square" : "check-square") }
            }
            Button(role: .destructive) { askDelete([info.id]) } label: {
                Label { Text("Löschen") } icon: { Icon("trash") }
            }
        }
        .accessibilityAddTraits(selected ? .isSelected : [])
        .sensoryFeedback(.selection, trigger: active) { _, now in now }
    }

    /// „vor 5 Minuten“ aus dem ISO-Zeitstempel des Kerns.
    static func when(_ iso: String) -> String {
        ISODate.parse(iso)?.formatted(.relative(presentation: .named).locale(german)) ?? ""
    }

    /// Kurzes Datum in Listen wie `U.fmtDate` der PWA („30.10.26“).
    static func date(_ iso: String) -> String {
        ISODate.parse(iso)?.formatted(.dateTime.day(.twoDigits).month(.twoDigits).year(.twoDigits).locale(german)) ?? ""
    }

    /// Die App spricht immer Deutsch, auch auf einem englisch eingestellten iPad.
    private static let german = Locale(identifier: "de_DE")
}
