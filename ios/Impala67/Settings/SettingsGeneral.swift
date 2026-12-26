import SwiftUI

/// „Allgemein“ (settings-renderer.js `renderGeneral`): Start und Notizen.
struct GeneralSettingsSections: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(SettingsDrafts.self) private var drafts
    @AppStorage("impala67StartLibrary") private var startLibrary = false
    @State private var homeName = ""
    @State private var homeArticle = true
    @State private var homeTopics = ""
    @State private var relatedPages = true
    @State private var loaded = false
    /// Zuletzt gelesener bzw. gespeicherter Stand; gesendet wird nur, was davon abweicht.
    @State private var saved = (name: "", topics: "")
    /// Erkannte Fächer als Themen-Vorschläge (Kern `topicSuggestions`), im Hintergrund gelesen.
    @State private var topicSuggestions: [String] = []

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsPageHead(.general)

            SettingsCardGroup(title: "Start") {
                SettingsSwitchRow(item: "start-library", isOn: $startLibrary)
                SettingsDivider()
                SettingsInputRow(item: "home-name") {
                    TextField("Optional", text: $homeName)
                        .settingsInputStyle()
                        .onSubmit(saveHome)
                }
                SettingsDivider()
                SettingsSwitchRow(
                    item: "home-article",
                    isOn: Binding(
                        get: { homeArticle },
                        set: {
                            homeArticle = $0
                            AiSettings.patch(store.core, ["homeArticle": $0])
                        }
                    )
                )
                if homeArticle {
                    SettingsDivider()
                    VStack(alignment: .leading, spacing: Space.s2) {
                        SettingsItemHead("home-topics")
                        TextField("Automatisch", text: $homeTopics)
                            .settingsInputStyle()
                            .onSubmit(saveHome)

                        // funktion: lernen.faecher
                        if !visibleTopicSuggestions.isEmpty {
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 6) {
                                    ForEach(visibleTopicSuggestions, id: \.self) { s in
                                        Button {
                                            appendTopic(s)
                                        } label: {
                                            Text("+ \(s)")
                                                .font(.system(size: TextSize.xs, weight: .medium))
                                                .foregroundStyle(Impala.accent)
                                                .padding(.horizontal, 8)
                                                .padding(.vertical, 4)
                                                .background(Impala.activeTint, in: Capsule())
                                        }
                                        .buttonStyle(.plain)
                                    }
                                }
                                .padding(.vertical, 2)
                            }
                        }
                    }
                    .padding(.horizontal, Space.s4)
                    .padding(.vertical, Space.s3)
                }
            }

            SettingsCardGroup(title: "Notizen") {
                SettingsSwitchRow(
                    item: "related-pages",
                    isOn: Binding(
                        get: { relatedPages },
                        set: {
                            relatedPages = $0
                            AiSettings.patch(store.core, ["relatedPages": $0])
                        }
                    )
                )
            }
        }
        // Einstellungen und Fächer im Hintergrund lesen, nicht beim Öffnen
        // auf dem Hauptthread.
        .task {
            let core = store.core
            let s = await Task.detached(priority: .userInitiated) {
                HomeSettings.read(core)
            }.value
            guard !Task.isCancelled else { return }
            homeName = s.name
            homeArticle = s.article
            homeTopics = s.topics
            relatedPages = s.relatedPages
            saved = (s.name, s.topics)
            loaded = true
            syncDraft()
        }
        .task(id: "\(store.pageMetaRevision)|\(saved.topics)") {
            let (core, topics) = (store.core, saved.topics)
            let next = await Task.detached(priority: .utility) { core.topicSuggestions(topics: topics) }.value
            if !Task.isCancelled { topicSuggestions = next }
        }
        .onChange(of: homeName) { syncDraft() }
        .onChange(of: homeTopics) { syncDraft() }
        .onDisappear {
            drafts.clear("general.home")
        }
    }

    private var visibleTopicSuggestions: [String] {
        let present = Set(
            homeTopics
                .split(whereSeparator: { $0 == "," || $0 == ";" || $0 == "\n" })
                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() }
                .filter { !$0.isEmpty }
        )
        return topicSuggestions.filter { !present.contains($0.lowercased()) }
    }

    private func appendTopic(_ subject: String) {
        var existing = homeTopics
            .split(separator: ",", omittingEmptySubsequences: true)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        if !existing.contains(where: { $0.caseInsensitiveCompare(subject) == .orderedSame }) {
            existing.append(subject)
        }
        homeTopics = existing.joined(separator: ", ")
        saveHome()
    }

    private func syncDraft() {
        guard loaded else {
            drafts.clear("general.home")
            return
        }
        let name = homeName.trimmingCharacters(in: .whitespaces)
        let topics = homeTopics.trimmingCharacters(in: .whitespaces)
        drafts.setDirty(
            "general.home",
            dirty: name != saved.name || topics != saved.topics,
            save: { saveHome() },
            discard: { discardHome() }
        )
    }

    private func saveHome() {
        guard loaded else { return }
        let name = homeName.trimmingCharacters(in: .whitespaces)
        let topics = homeTopics.trimmingCharacters(in: .whitespaces)
        // Sonst schriebe jedes Verlassen der Seite den alten Stand über Änderungen von anderen Geräten.
        var patch: [String: Any] = [:]
        if name != saved.name { patch["homeUserName"] = name }
        if topics != saved.topics { patch["homeArticleTopics"] = topics }
        if !patch.isEmpty {
            AiSettings.patch(store.core, patch)
            saved = (name, topics)
        }
        homeName = name
        homeTopics = topics
        drafts.clear("general.home")
    }

    private func discardHome() {
        homeName = saved.name
        homeTopics = saved.topics
        drafts.clear("general.home")
    }
}
