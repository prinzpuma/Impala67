import SwiftUI

// funktion: lernen.chat-gruppen
/// Chat-Liste der Seitenleiste (Pille „Chat“, `ChatList.kt` bzw. `renderChatList` der PWA): neuer Chat,
/// gespeicherte Chats (zuletzt geänderte zuerst). Antippen öffnet den Chat als Tab wie die PWA
/// (`data-chat` → `openPage("chat:…")`), Halten: neuer Tab, Umbenennen, Löschen.
struct ChatList: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Namespace private var rows
    @State private var renaming: ChatInfo?
    @State private var title = ""
    @State private var deleting: ChatInfo?
    @State private var list: [ChatInfo] = []
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        let openChat = shell.active.flatMap { $0.hasPrefix("chat:") ? String($0.dropFirst(5)) : nil }
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 1) {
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
            if !Task.isCancelled { list = loaded }
        }
        .alert("Chat umbenennen", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            TextField("Titel", text: $title)
            Button("Speichern") { if let r = renaming { shell.chat.rename(r.id, title) } }
            Button("Abbrechen", role: .cancel) {}
        }
        .confirmationDialog("Chat löschen", isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }), titleVisibility: .visible) {
            Button("Löschen", role: .destructive) {
                if let d = deleting { shell.deleteChats([d.id]) }
            }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text(deleting.map { "„\($0.title.isEmpty ? "Chat" : $0.title)“ wird endgültig gelöscht." } ?? "")
        }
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
        Button {
            withAnimation(.smooth) { shell.open("chat:" + info.id) }
        } label: {
            Text(info.title.isEmpty ? "Chat" : info.title)
                .font(.system(size: TextSize.sm, weight: active ? .medium : .regular))
                .foregroundStyle(Impala.text)
                .lineLimit(1)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Space.s2)
            .padding(.vertical, density == AppDensity.compact.rawValue ? 4 : 8)
            .frame(minHeight: density == AppDensity.compact.rawValue ? 32 : 40)
            .background {
                if active {
                    RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                        .fill(Impala.activeTint)
                        .matchedGeometryEffect(id: "row", in: rows)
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
            Button(role: .destructive) { deleting = info } label: {
                Label { Text("Löschen") } icon: { Icon("trash") }
            }
        }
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
