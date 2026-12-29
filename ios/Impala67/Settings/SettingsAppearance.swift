import SwiftUI
import UIKit

/// Erscheinungsbild wie die PWA: System, Hell oder Dunkel (nur dieses Gerät).
enum AppTheme: String, CaseIterable {
    case system, light, dark

    static let key = "impala67Theme"

    var label: String {
        switch self {
        case .system: "System"
        case .light: "Hell"
        case .dark: "Dunkel"
        }
    }

    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
        }
    }
}

/// Darstellung wie die PWA (settings-renderer.js `renderAppearance`):
/// Farben (Theme, Dunkel-Stil, Akzent) und Layout (Dichte, Schrift, Tabs, Vollbild, Effekte).
struct AppearanceSettingsSections: View {
    @Environment(\.colorScheme) private var colorScheme
    @AppStorage(AppTheme.key) private var theme = AppTheme.system.rawValue
    @AppStorage(AppDarkStyle.key) private var darkStyle = AppDarkStyle.graphit.rawValue
    @AppStorage(AppAccent.key) private var accent = AppAccent.blue.rawValue
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    @AppStorage(AppFontSize.key) private var fontSize = AppFontSize.medium.rawValue
    @AppStorage(AppMotion.key) private var motion = AppMotion.full.rawValue
    @AppStorage(AppTabsPosition.key) private var tabsPosition = AppTabsPosition.top.rawValue
    @AppStorage(AppTabStyle.key) private var tabStyle = AppTabStyle.standard.rawValue
    @AppStorage(AppStatusBar.hiddenKey) private var statusBarHidden = false

    /// Eine Auswahl für zwei Gerätewerte; in der Seitenleiste bleibt der Stil gemerkt.
    private var tabs: Binding<String> {
        Binding(
            get: { tabsPosition == AppTabsPosition.sidebar.rawValue ? "sidebar" : tabStyle },
            set: {
                tabsPosition = ($0 == "sidebar" ? AppTabsPosition.sidebar : .top).rawValue
                if $0 != "sidebar" { tabStyle = $0 }
            }
        )
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsPageHead(.appearance)

            SettingsCardGroup(title: "Farben") {
                SettingsRow(item: "theme") {
                    SettingsSegmented(options: AppTheme.allCases.map { ($0.rawValue, $0.label) }, selection: $theme)
                }
                if colorScheme == .dark {
                    SettingsDivider()
                    DarkStylePickerRow(selected: $darkStyle)
                }
                SettingsDivider()
                AccentPickerRow(selected: $accent)
            }

            SettingsCardGroup(title: "Layout") {
                DensityPickerRow(selected: $density)
                SettingsDivider()
                SettingsRow(item: "font-size") {
                    SettingsSegmented(options: AppFontSize.allCases.map { ($0.rawValue, $0.label) }, selection: $fontSize)
                }
                SettingsDivider()
                SettingsRow(item: "tabs-position") {
                    SettingsSegmented(options: [("kopf", "Kopfzeile"), ("reiter", "Reiter"), ("sidebar", "Seitenleiste")], selection: tabs)
                }
                SettingsDivider()
                SettingsSwitchRow(item: "fullscreen", isOn: $statusBarHidden)
                SettingsDivider()
                SettingsSwitchRow(
                    item: "motion",
                    isOn: Binding(
                        get: { motion == AppMotion.reduced.rawValue },
                        set: { motion = $0 ? AppMotion.reduced.rawValue : AppMotion.full.rawValue }
                    )
                )
            }
        }
    }
}

/// Farbwahl der Akzente mit runden Farbtupfern wie in der PWA.
private struct AccentPickerRow: View {
    @Binding var selected: String

    var body: some View {
        HStack(alignment: .center, spacing: Space.s3) {
            SettingsItemHead("accent")
            Spacer(minLength: Space.s2)
            HStack(spacing: 12) {
                ForEach(AppAccent.allCases) { a in
                    Button {
                        selected = a.rawValue
                    } label: {
                        Circle()
                            .fill(swatchColor(for: a))
                            .frame(width: 30, height: 30)
                            .overlay {
                                if selected == a.rawValue {
                                    Circle()
                                        .strokeBorder(Impala.text, lineWidth: 2)
                                        .padding(-4)
                                }
                            }
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(a.label)
                }
            }
            .padding(.trailing, 2)
        }
        .frame(minHeight: 58)
        .padding(.horizontal, Space.s4)
        .padding(.vertical, 12)
    }

    private func swatchColor(for accent: AppAccent) -> Color {
        switch accent {
        case .blue: Color(uiColor: UIColor(hex: 0x5CA2F6))
        case .violet: Color(uiColor: UIColor(hex: 0xA888F8))
        case .green: Color(uiColor: UIColor(hex: 0x4ACA80))
        case .orange: Color(uiColor: UIColor(hex: 0xF48A48))
        }
    }
}

/// Dunkel-Stil mit 4 neutralen Mini-Vorschaukarten (`.settings-dark-styles` der PWA).
private struct DarkStylePickerRow: View {
    @Binding var selected: String

    private let columns = [GridItem(.flexible(), spacing: 8), GridItem(.flexible(), spacing: 8)]

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            SettingsItemHead("dark-style")
            LazyVGrid(columns: columns, spacing: 8) {
                ForEach(AppDarkStyle.allCases) { style in
                    let active = selected == style.rawValue
                    Button {
                        selected = style.rawValue
                    } label: {
                        VStack(spacing: 4) {
                            HStack(spacing: 2) {
                                RoundedRectangle(cornerRadius: 3, style: .continuous)
                                    .fill(Color(uiColor: UIColor(hex: style.sidebarHex)))
                                    .frame(width: 18)
                                RoundedRectangle(cornerRadius: 3, style: .continuous)
                                    .fill(Color(uiColor: UIColor(hex: style.panelHex)))
                            }
                            .frame(height: 28)
                            .padding(3)
                            .background(Color(uiColor: UIColor(hex: style.bg0Hex)), in: RoundedRectangle(cornerRadius: 6, style: .continuous))

                            Text(style.label)
                                .font(.system(size: TextSize.xs))
                                .foregroundStyle(active ? Impala.text : Impala.text2)
                                .lineLimit(1)
                        }
                        .padding(6)
                        .background(active ? Impala.activeTint : Impala.surfaceSubtle, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
                        .overlay {
                            RoundedRectangle(cornerRadius: Radius.md, style: .continuous)
                                .stroke(active ? Impala.accent : Impala.edgeSoft, lineWidth: active ? 2 : 1)
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(.horizontal, Space.s4)
        .padding(.vertical, 12)
    }
}

/// Darstellungsdichte mit interaktiven Layout-Vorschaukarten wie in der PWA.
private struct DensityPickerRow: View {
    @Binding var selected: String

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            SettingsItemHead("density")

            HStack(spacing: 10) {
                ForEach(AppDensity.allCases) { d in
                    let isSelected = selected == d.rawValue
                    Button {
                        selected = d.rawValue
                    } label: {
                        VStack(alignment: .leading, spacing: 8) {
                            // Mini-Layout-Vorschau (54pt hoch)
                            GeometryReader { geo in
                                ZStack(alignment: .leading) {
                                    if d == .compact {
                                        HStack(spacing: 0) {
                                            Rectangle()
                                                .fill(Impala.edge)
                                                .frame(width: geo.size.width * 0.22)
                                            Rectangle()
                                                .fill(Impala.surface.opacity(0.4))
                                        }
                                    } else {
                                        HStack(spacing: 4) {
                                            RoundedRectangle(cornerRadius: 4)
                                                .fill(Impala.edge)
                                                .frame(width: max(10, (geo.size.width - 12) * 0.20))
                                            RoundedRectangle(cornerRadius: 4)
                                                .fill(Impala.surface)
                                        }
                                        .padding(4)
                                    }
                                }
                            }
                            .frame(height: 54)
                            .background(Impala.surface.opacity(0.5), in: RoundedRectangle(cornerRadius: Radius.sm))
                            .overlay(
                                RoundedRectangle(cornerRadius: Radius.sm)
                                    .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                            )
                            .clipShape(RoundedRectangle(cornerRadius: Radius.sm))

                            Text(d.label)
                                .font(.system(size: TextSize.sm, weight: .semibold))
                                .foregroundStyle(Impala.text)
                        }
                        .padding(10)
                        .frame(maxWidth: .infinity)
                        .background(
                            isSelected ? Impala.accent.opacity(0.08) : Impala.panel,
                            in: RoundedRectangle(cornerRadius: Radius.md)
                        )
                        .overlay(
                            RoundedRectangle(cornerRadius: Radius.md)
                                .strokeBorder(isSelected ? Impala.accent : Impala.edgeSoft, lineWidth: 1)
                        )
                        .contentShape(RoundedRectangle(cornerRadius: Radius.md))
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(.horizontal, Space.s4)
        .padding(.vertical, 12)
    }
}
