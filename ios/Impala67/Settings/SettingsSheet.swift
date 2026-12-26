import Foundation
import Observation
import SwiftUI

/// Merkt sich ungespeicherte Texteingaben über die offenen Einstellungs-Bereiche für die
/// Speichern-Leiste und die Nachfrage „Änderungen verwerfen?“.
@MainActor @Observable
final class SettingsDrafts {
    private struct Entry {
        let id: String
        let save: @MainActor () -> Void
        let discard: @MainActor () -> Void
    }

    private var entries: [String: Entry] = [:]

    var hasUnsaved: Bool { !entries.isEmpty }

    func setDirty(
        _ id: String,
        dirty: Bool,
        save: @escaping @MainActor () -> Void,
        discard: @escaping @MainActor () -> Void
    ) {
        if dirty {
            entries[id] = Entry(id: id, save: save, discard: discard)
        } else {
            entries.removeValue(forKey: id)
        }
    }

    func clear(_ id: String) {
        entries.removeValue(forKey: id)
    }

    func saveAll() {
        let list = Array(entries.values)
        for entry in list {
            entry.save()
        }
        entries.removeAll()
    }

    func discardAll() {
        let list = Array(entries.values)
        entries.removeAll()
        for entry in list {
            entry.discard()
        }
    }
}

/// Einstellungen wie in der PWA: links die Bereiche samt Live-Suche, rechts ihr Inhalt im warmen Impala-Card-Design.
/// Der zuletzt offene Bereich bleibt gemerkt (`impala67SettingsLastSection`).
struct SettingsSheet: View {
    @AppStorage("impala67SettingsLastSection") private var last = SettingsSection.general.rawValue
    @State private var selection: SettingsSection?
    @State private var searchQuery = ""
    @State private var drafts = SettingsDrafts()
    @State private var pendingAction: (() -> Void)?
    @State private var showDiscardAlert = false
    @FocusState private var searchFocused: Bool
    @Environment(\.dismiss) private var dismiss

    private var activeSection: SettingsSection {
        selection ?? SettingsSection(rawValue: last) ?? .general
    }

    var body: some View {
        GeometryReader { geo in
            let isCompact = geo.size.width < 680
            if isCompact {
                compactLayout
            } else {
                standardLayout
            }
        }
        .background(Impala.panel)
        .background {
            Button("") {
                searchFocused = true
            }
            .keyboardShortcut("k", modifiers: .command)
            .opacity(0)
        }
        .environment(drafts)
        .interactiveDismissDisabled(drafts.hasUnsaved)
        .animation(.snappy(duration: 0.2), value: drafts.hasUnsaved)
        .alert("Änderungen verwerfen?", isPresented: $showDiscardAlert) {
            Button("Verwerfen", role: .destructive) {
                let action = pendingAction
                pendingAction = nil
                drafts.discardAll()
                action?()
            }
            Button("Speichern") {
                let action = pendingAction
                pendingAction = nil
                drafts.saveAll()
                action?()
            }
            Button("Abbrechen", role: .cancel) {
                pendingAction = nil
            }
        } message: {
            Text("Du hast Änderungen noch nicht gespeichert.")
        }
        .onAppear {
            selection = SettingsSection(rawValue: last) ?? .general
        }
        .onChange(of: selection) {
            if let selection { last = selection.rawValue }
        }
    }

    private func guardUnsaved(_ action: @escaping () -> Void) {
        if drafts.hasUnsaved {
            pendingAction = action
            showDiscardAlert = true
        } else {
            action()
        }
    }

    private func requestDismiss() {
        guardUnsaved { dismiss() }
    }

    private func requestSection(_ section: SettingsSection, lastKey: String? = nil) {
        guard section != activeSection else { return }
        guardUnsaved {
            selection = section
            last = lastKey ?? section.rawValue
        }
    }

    private func requestSearchTarget(_ target: SettingsSection, lastKey: String) {
        if target == activeSection {
            searchQuery = ""
            searchFocused = false
            return
        }
        guardUnsaved {
            selection = target
            last = lastKey
            searchQuery = ""
            searchFocused = false
        }
    }

    // funktion: einstellungen.speichern-leiste
    @ViewBuilder
    private var saveBar: some View {
        if drafts.hasUnsaved {
            HStack(spacing: Space.s3) {
                Text("Ungespeicherte Änderungen")
                    .font(.system(size: TextSize.sm))
                    .foregroundStyle(Impala.text2)
                Spacer(minLength: Space.s2)
                HStack(spacing: Space.s2) {
                    Button("Verwerfen") {
                        drafts.discardAll()
                    }
                    .settingsButton(.secondary)
                    .fixedSize()
                    Button("Speichern") {
                        drafts.saveAll()
                    }
                    .settingsButton(.primary)
                    .fixedSize()
                }
            }
            .padding(.horizontal, Space.s4)
            .padding(.vertical, Space.s3)
            .frame(maxWidth: 680)
            .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.lg))
            .overlay(
                RoundedRectangle(cornerRadius: Radius.lg)
                    .strokeBorder(Impala.edgeSoft, lineWidth: 1)
            )
            .shadow(color: .black.opacity(0.14), radius: 12, y: 4)
            .padding(.horizontal, 16)
            .padding(.bottom, Space.s3)
            .transition(.move(edge: .bottom).combined(with: .opacity))
        }
    }

    // MARK: - Standard (2-Spalten wie .settings-modal-v2)
    private var standardLayout: some View {
        ZStack(alignment: .topTrailing) {
            HStack(spacing: 0) {
                // Linke Sidebar (width: 252)
                sidebarContent
                    .padding(.horizontal, 12)
                    .padding(.vertical, 20)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                    .frame(width: 252)
                    .background(Impala.sidebar)
                    .overlay(alignment: .trailing) {
                        Rectangle().fill(Impala.edgeSoft).frame(width: 1)
                    }

                // Rechter Inhaltsbereich (.settings-main)
                ScrollView {
                    SettingsDetail(section: activeSection) { s in
                        requestSection(s)
                    }
                    .frame(maxWidth: 680, alignment: .leading)
                    .padding(.horizontal, 36)
                    .padding(.top, 38)
                    .padding(.bottom, 48)
                    .frame(maxWidth: .infinity)
                }
                .safeAreaInset(edge: .bottom, spacing: 0) { saveBar }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .background(Impala.panel)
            }

            // Schließen-Button oben rechts (.modal-x)
            Button {
                requestDismiss()
            } label: {
                Icon("x", size: 16)
                    .foregroundStyle(Impala.text2)
                    .frame(width: 32, height: 32)
                    .background(Impala.surface.opacity(0.01), in: RoundedRectangle(cornerRadius: Radius.sm))
            }
            .buttonStyle(.plain)
            .padding(.top, 12)
            .padding(.trailing, 14)
        }
    }

    // MARK: - Sidebar-Inhalt (Standard-Layout)
    private var sidebarContent: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Sidebar-Titel (.settings-sidebar-title)
            Text("Einstellungen")
                .font(.system(size: TextSize.md, weight: .bold))
                .foregroundStyle(Impala.text)
                .padding(.horizontal, 10)
                .padding(.bottom, 14)

            // Suchfeld (.settings-search)
            HStack(spacing: 8) {
                Icon("search", size: 15)
                    .foregroundStyle(Impala.text2)
                TextField("Einstellungen durchsuchen", text: $searchQuery)
                    .textFieldStyle(.plain)
                    .font(.system(size: TextSize.sm))
                    .foregroundStyle(Impala.text)
                    .focused($searchFocused)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()

                if searchQuery.isEmpty {
                    Text("⌘ K")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(Impala.text2)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(Impala.panel, in: RoundedRectangle(cornerRadius: 5))
                        .overlay(
                            RoundedRectangle(cornerRadius: 5)
                                .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                        )
                } else {
                    Button {
                        searchQuery = ""
                    } label: {
                        Icon("x", size: 12)
                            .foregroundStyle(Impala.text2)
                            .frame(width: 28, height: 28)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 10)
            .frame(height: 34)
            .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.sm))
            .overlay(
                RoundedRectangle(cornerRadius: Radius.sm)
                    .strokeBorder(searchFocused ? Impala.accentBorder : Impala.edgeSoft, lineWidth: 1)
            )

            // Navigation / Suchergebnisse
            if searchQuery.trimmingCharacters(in: .whitespaces).isEmpty {
                VStack(spacing: 3) {
                    ForEach(SettingsSection.all) { s in
                        Button {
                            requestSection(s)
                        } label: {
                            HStack(spacing: 10) {
                                Icon(s.icon, size: 16)
                                    .foregroundStyle(.white)
                                    .frame(width: 28, height: 28)
                                    .background(s.tile, in: RoundedRectangle(cornerRadius: 9))
                                Text(s.label)
                                    .font(.system(size: 14, weight: .semibold))
                                    .foregroundStyle(activeSection == s ? Impala.text : Impala.text2)
                                Spacer(minLength: 0)
                            }
                            .padding(.horizontal, 9)
                            .padding(.vertical, 6)
                            .frame(minHeight: 40)
                            .background(activeSection == s ? Impala.activeTint : Color.clear, in: RoundedRectangle(cornerRadius: Radius.md))
                            .contentShape(RoundedRectangle(cornerRadius: Radius.md))
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.top, 12)
            } else {
                let results = SettingsCatalog.search(searchQuery)
                ScrollView {
                    if results.isEmpty {
                        Text("Keine Einstellung gefunden")
                            .font(.system(size: TextSize.sm))
                            .foregroundStyle(Impala.text2)
                            .padding(14)
                    } else {
                        VStack(spacing: 0) {
                            ForEach(Array(results.enumerated()), id: \.element.id) { index, item in
                                if index > 0 {
                                    SettingsDivider()
                                }
                                Button {
                                    requestSearchTarget(item.target, lastKey: item.section)
                                } label: {
                                    HStack(spacing: 8) {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(item.label)
                                                .font(.system(size: TextSize.sm, weight: .semibold))
                                                .foregroundStyle(Impala.text)
                                            Text([item.target.label, item.description].filter { !$0.isEmpty }.joined(separator: " · "))
                                                .font(.system(size: TextSize.xs))
                                                .foregroundStyle(Impala.text2)
                                                .lineLimit(1)
                                        }
                                        Spacer(minLength: 4)
                                        Icon("chevron-right", size: 13)
                                            .foregroundStyle(Impala.text2)
                                    }
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 8)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.md))
                        .overlay(
                            RoundedRectangle(cornerRadius: Radius.md)
                                .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                        )
                    }
                }
                .padding(.top, 8)
            }
        }
    }

    // MARK: - Kompakt (wie @media (max-width: 760px) in der PWA)
    private var compactLayout: some View {
        VStack(spacing: 0) {
            // Oben Suchleiste + Schließen-Button
            HStack(spacing: 10) {
                HStack(spacing: 8) {
                    Icon("search", size: 15)
                        .foregroundStyle(Impala.text2)
                    TextField("Einstellungen durchsuchen", text: $searchQuery)
                        .textFieldStyle(.plain)
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text)
                        .focused($searchFocused)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()

                    if !searchQuery.isEmpty {
                        Button {
                            searchQuery = ""
                        } label: {
                            Icon("x", size: 12)
                                .foregroundStyle(Impala.text2)
                                .frame(width: 28, height: 28)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 10)
                .frame(height: 34)
                .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.sm))
                .overlay(
                    RoundedRectangle(cornerRadius: Radius.sm)
                        .strokeBorder(searchFocused ? Impala.accentBorder : Impala.edgeSoft, lineWidth: 1)
                )

                Button {
                    requestDismiss()
                } label: {
                    Icon("x", size: 16)
                        .foregroundStyle(Impala.text2)
                        .frame(width: 32, height: 32)
                        .background(Impala.surface.opacity(0.01), in: RoundedRectangle(cornerRadius: Radius.sm))
                }
                .buttonStyle(.plain)
            }
            .padding(.horizontal, 14)
            .padding(.top, 14)
            .padding(.bottom, 8)
            .background(Impala.sidebar)

            // Horizontale Reiter-Leiste
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(SettingsSection.all) { s in
                        let isSelected = activeSection == s
                        Button {
                            requestSection(s)
                        } label: {
                            HStack(spacing: 6) {
                                Icon(s.icon, size: 15)
                                    .foregroundStyle(isSelected ? Impala.accent : Impala.text2)
                                Text(s.label)
                                    .font(.system(size: TextSize.sm, weight: .semibold))
                                    .foregroundStyle(isSelected ? Impala.text : Impala.text2)
                            }
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .background(isSelected ? Impala.activeTint : Impala.panel, in: Capsule())
                            .overlay(
                                Capsule().strokeBorder(isSelected ? Impala.accentBorder : Impala.edgeSoft, lineWidth: 1)
                            )
                        }
                        .buttonStyle(.plain)
                    }
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 8)
            }
            .background(Impala.sidebar)
            .overlay(alignment: .bottom) {
                Rectangle().fill(Impala.edgeSoft).frame(height: 1)
            }

            // Darunter Suchergebnisse oder ScrollView mit SettingsDetail
            if !searchQuery.trimmingCharacters(in: .whitespaces).isEmpty {
                let results = SettingsCatalog.search(searchQuery)
                ScrollView {
                    if results.isEmpty {
                        Text("Keine Einstellung gefunden")
                            .font(.system(size: TextSize.sm))
                            .foregroundStyle(Impala.text2)
                            .padding(24)
                    } else {
                        VStack(spacing: 0) {
                            ForEach(Array(results.enumerated()), id: \.element.id) { index, item in
                                if index > 0 {
                                    SettingsDivider()
                                }
                                Button {
                                    requestSearchTarget(item.target, lastKey: item.section)
                                } label: {
                                    HStack(spacing: 12) {
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(item.label)
                                                .font(.system(size: TextSize.sm, weight: .semibold))
                                                .foregroundStyle(Impala.text)
                                            Text([item.target.label, item.description].filter { !$0.isEmpty }.joined(separator: " · "))
                                                .font(.system(size: TextSize.xs))
                                                .foregroundStyle(Impala.text2)
                                                .lineLimit(1)
                                        }
                                        Spacer(minLength: 8)
                                        Icon("chevron-right", size: 13)
                                            .foregroundStyle(Impala.text2)
                                    }
                                    .padding(.horizontal, 14)
                                    .padding(.vertical, 10)
                                    .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                            }
                        }
                        .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.md))
                        .overlay(
                            RoundedRectangle(cornerRadius: Radius.md)
                                .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                        )
                        .padding(14)
                    }
                }
                .background(Impala.panel)
            } else {
                ScrollView {
                    SettingsDetail(section: activeSection) { s in
                        requestSection(s)
                    }
                    .padding(.horizontal, 16)
                    .padding(.vertical, 20)
                }
                .safeAreaInset(edge: .bottom, spacing: 0) { saveBar }
                .background(Impala.panel)
            }
        }
    }
}

/// Inhalt eines Bereichs im warmen Impala-Card-Look wie die PWA.
private struct SettingsDetail: View {
    let section: SettingsSection
    let open: (SettingsSection) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            switch section {
            case .general:
                GeneralSettingsSections()
            case .appearance:
                AppearanceSettingsSections()
            case .ai:
                AiSettingsSections(open: open)
            case .learning:
                LearningSettingsSections()
            case .sync:
                VStack(alignment: .leading, spacing: 0) {
                    SettingsPageHead(.sync)
                    BackupOverviewCard()
                    CloudflareSection()
                    DriveSections()
                    BackupSettingsSections()
                }
            case .app:
                AppSection()
            }
        }
        .id(section)
    }
}
