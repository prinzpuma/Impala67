import Foundation

/// Ein Treffer der Einstellungssuche (Katalog und Suche im Rust-Kern, Texte wie in der PWA).
struct SettingsSearchItem: Identifiable, Hashable {
    let id: String
    let section: SettingsSection
    let label: String
    let description: String
}

enum SettingsSearchIndex {
    /// Die Einstellungen der iPad-App aus dem Kern-Katalog (`settingsCatalog`).
    private static let byId: [String: SettingsSearchItem] = Dictionary(
        settingsCatalog(platform: "ios").compactMap { item in
            SettingsSection(rawValue: item.section).map {
                (item.id, SettingsSearchItem(id: item.id, section: $0, label: item.label, description: item.description))
            }
        },
        uniquingKeysWith: { first, _ in first }
    )

    /// Durchsucht die Einstellungen über den Rust-Kern (`searchSettingsCatalog`).
    static func search(_ query: String, limit: Int = 8) -> [SettingsSearchItem] {
        searchSettingsCatalog(query: query, limit: UInt32(max(0, limit)), platform: "ios")
            .compactMap { byId[$0.id] }
    }
}
