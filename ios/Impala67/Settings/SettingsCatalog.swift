import SwiftUI

/// Bereiche, Namen, Erklärtexte und Suche der Einstellungen. Sie stehen für alle drei Versionen im Kern
/// (`core/impala-search/src/settings_catalog.rs`); hier nur der Zugriff.
enum SettingsCatalog {
    static let sections: [SettingsSectionDef] = settingsSections(platform: .ios)
    private static let items: [String: SettingsItemDef] = Dictionary(
        uniqueKeysWithValues: settingsItems(platform: .ios).map { ($0.id, $0) }
    )

    static func item(_ id: String) -> SettingsItemDef {
        guard let item = items[id] else { preconditionFailure("Unbekannte Einstellung: \(id)") }
        return item
    }

    static func search(_ query: String) -> [SettingsItemDef] {
        searchSettings(query: query, limit: 8, platform: .ios)
    }
}

/// Bereiche der Einstellungen; Reihenfolge, Namen und Symbole kommen aus dem Katalog.
enum SettingsSection: String, Identifiable, Hashable {
    // funktion: einstellungen.reihenfolge
    case general, appearance, ai, learning, sync, app

    static let all: [SettingsSection] = SettingsCatalog.sections.compactMap { SettingsSection(rawValue: $0.id) }

    var id: String { rawValue }
    private var def: SettingsSectionDef? { SettingsCatalog.sections.first { $0.id == rawValue } }
    var label: String { def?.label ?? rawValue }
    var icon: String { def?.icon ?? "sliders" }

    /// Symbolfläche in der Navigation (`--tile-*` in web/css/tokens.css).
    var tile: Color {
        switch self {
        case .general: Color(red: 0x6D / 255, green: 0x76 / 255, blue: 0x86 / 255)
        case .appearance: Color(red: 0x8A / 255, green: 0x5F / 255, blue: 0xD0 / 255)
        case .ai: Color(red: 0xC4 / 255, green: 0x58 / 255, blue: 0x9A / 255)
        case .learning: Color(red: 0xC2 / 255, green: 0x70 / 255, blue: 0x2A / 255)
        case .sync: Color(red: 0x2F / 255, green: 0x8F / 255, blue: 0x5B / 255)
        case .app: Color(red: 0x3F / 255, green: 0x7F / 255, blue: 0xD9 / 255)
        }
    }
}

extension SettingsItemDef {
    /// Bereich des Suchtreffers.
    var target: SettingsSection { SettingsSection(rawValue: section) ?? .general }
}

// MARK: - Bausteine mit Texten aus dem Katalog
// `description` nur für Texte, die den aktuellen Zustand nennen.

extension SettingsPageHead {
    init(_ section: SettingsSection) {
        self.init(title: section.label, description: "")
    }
}

extension SettingsRow where Leading == EmptyView {
    init(item id: String, description: String? = nil, @ViewBuilder trailing: () -> Trailing) {
        let item = SettingsCatalog.item(id)
        self.init(title: item.label, description: description ?? item.description, leading: { EmptyView() }, trailing: trailing)
    }
}

extension SettingsSwitchRow {
    init(item id: String, isOn: Binding<Bool>) {
        let item = SettingsCatalog.item(id)
        self.init(title: item.label, description: item.description, isOn: isOn)
    }
}

extension SettingsInputRow {
    init(item id: String, description: String? = nil, @ViewBuilder field: () -> Field) {
        let item = SettingsCatalog.item(id)
        self.init(title: item.label, description: description ?? item.description, field: field)
    }
}

/// Titel und Erklärung einer Einstellung neben oder über einem eigenen Bedienelement.
struct SettingsItemHead: View {
    let item: SettingsItemDef

    init(_ id: String) { item = SettingsCatalog.item(id) }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(item.label)
                .font(.system(size: TextSize.base, weight: .semibold))
                .foregroundStyle(Impala.text)
            if !item.description.isEmpty {
                Text(item.description)
                    .font(.system(size: TextSize.sm))
                    .foregroundStyle(Impala.text2)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
