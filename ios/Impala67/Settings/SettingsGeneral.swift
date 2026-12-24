import SwiftUI

/// „Allgemein“ (settings-renderer.js `renderGeneral`): Start und Notizen.
struct GeneralSettingsSections: View {
    @Environment(ImpalaStore.self) private var store
    @AppStorage("impala67StartLibrary") private var startLibrary = false
    @State private var homeName = ""
    @State private var homeArticle = true
    @State private var homeTopics = ""
    @State private var relatedPages = true
    @State private var loaded = false
    /// Zuletzt gelesener bzw. gespeicherter Stand; gesendet wird nur, was davon abweicht.
    @State private var saved = (name: "", topics: "")
    /// Fächernamen für die Themen-Vorschläge; einmal im Hintergrund gelesen, nicht bei jedem Neuzeichnen.
    @State private var workspaceNames: [String] = []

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

                        if !topicSuggestions.isEmpty {
                            ScrollView(.horizontal, showsIndicators: false) {
                                HStack(spacing: 6) {
                                    ForEach(topicSuggestions.prefix(6), id: \.self) { s in
                                        Button {
                                            let trimmed = homeTopics.trimmingCharacters(in: .whitespaces)
                                            homeTopics = trimmed.isEmpty ? s : "\(trimmed), \(s)"
                                            saveHome()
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
            let (s, ws) = await Task.detached(priority: .userInitiated) {
                (HomeSettings.read(core), core.workspaces().map(\.name))
            }.value
            guard !Task.isCancelled else { return }
            homeName = s.name
            homeArticle = s.article
            homeTopics = s.topics
            relatedPages = s.relatedPages
            workspaceNames = ws
            saved = (s.name, s.topics)
            loaded = true
        }
        .onDisappear {
            saveHome()
        }
    }

    private func saveHome() {
        guard loaded else { return }
        let name = homeName.trimmingCharacters(in: .whitespaces)
        let topics = homeTopics.trimmingCharacters(in: .whitespaces)
        // Sonst schriebe jedes Verlassen der Seite den alten Stand über Änderungen von anderen Geräten.
        var patch: [String: Any] = [:]
        if name != saved.name { patch["homeUserName"] = name }
        if topics != saved.topics { patch["homeArticleTopics"] = topics }
        guard !patch.isEmpty else { return }
        AiSettings.patch(store.core, patch)
        saved = (name, topics)
    }

    private var topicSuggestions: [String] {
        let own = Set(homeTopics.components(separatedBy: CharacterSet(charactersIn: ",;\n")).map { $0.trimmingCharacters(in: .whitespaces).lowercased() })
        return workspaceNames.filter { !own.contains($0.lowercased()) && !$0.isEmpty }
    }
}
