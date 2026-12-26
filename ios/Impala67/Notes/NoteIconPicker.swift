import SwiftUI

/// Emoji-Icon der Notiz über dem Titel wie in render.js:696-699 (`.page-icon`).
struct NoteEmoji: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(\.colorScheme) private var scheme
    let pageId: String
    /// Ragt ins Cover: Icon auf eigenem Hintergrund wie `.page-cover + .page-heading .page-icon`.
    var onCover = false
    let onPick: () -> Void
    @State private var resolved: ResolvedPageIcon?

    var body: some View {
        Group {
            if let resolved {
                Button(action: onPick) {
                    Icon(resolved.name, size: 36)
                        .foregroundStyle(PageStyle.color(resolved.color, scheme: scheme))
                        .padding(onCover ? 10 : 4)
                        .background {
                            if onCover {
                                RoundedRectangle(cornerRadius: Radius.lg, style: .continuous)
                                    .fill(Impala.panel)
                                    .shadow(color: .black.opacity(0.15), radius: 8, y: 3)
                            }
                        }
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel("Icon ändern: \(resolved.name)")
            } else {
                Button(action: onPick) {
                    HStack(spacing: Space.s1) {
                        Icon("smile", size: 14)
                        Text("Icon hinzufügen")
                            .font(.system(size: TextSize.xs, weight: .medium))
                    }
                    .foregroundStyle(onCover ? Impala.text2 : Impala.text2.opacity(0.45))
                    .padding(.vertical, onCover ? 6 : 2)
                    .padding(.horizontal, onCover ? 10 : 0)
                    .background { if onCover { Capsule().fill(Impala.panel) } }
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel("Icon hinzufügen")
            }
        }
        .task(id: "\(pageId):\(store.pageMetaRevision)") {
            let core = store.core
            let next = await Task.detached(priority: .userInitiated) { () -> ResolvedPageIcon? in
                guard let s = core.page(id: pageId)?.summary, PageStyle.hasCustomIcon(s) else { return nil }
                return PageStyle.resolve(s)
            }.value
            if !Task.isCancelled {
                resolved = next
            }
        }
    }
}

/// Icon-Auswahl für eine Seite (`openIconPicker` in render.js, `IconDialog` in PageDialogs.kt):
/// Farbe + SVG-Symbol aus dem Rust-Kern.
struct IconPickerSheet: View {
    let pageId: String
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var scheme
    @State private var selectedColor = ""
    @State private var currentName = ""

    private let colors = iconColors()
    private let icons = pickerIcons()
    private let columns = [GridItem(.adaptive(minimum: 46), spacing: Space.s2)]

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: Space.s4) {
                    HStack(spacing: Space.s2) {
                        ForEach(colors, id: \.self) { col in
                            let active = col == selectedColor
                            Button {
                                selectedColor = col
                            } label: {
                                Circle()
                                    .fill(PageStyle.color(col, scheme: scheme))
                                    .frame(width: 18, height: 18)
                                    .padding(4)
                                    .overlay(
                                        Circle().stroke(active ? Impala.text : Color.clear, lineWidth: 2)
                                    )
                            }
                            .buttonStyle(.plain)
                        }
                    }

                    let tint = PageStyle.color(selectedColor, scheme: scheme)
                    LazyVGrid(columns: columns, spacing: Space.s2) {
                        ForEach(icons, id: \.self) { name in
                            let active = name == currentName
                            Button {
                                selectIcon(formatPageIcon(name: name, color: selectedColor))
                            } label: {
                                Icon(name, size: 22)
                                    .foregroundStyle(tint)
                                    .frame(width: 46, height: 46)
                                    .background(
                                        active ? Impala.accent.opacity(0.16) : Impala.surface,
                                        in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                                    )
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .hoverEffect(.highlight)
                        }
                    }
                }
                .padding(Space.s4)
            }
            .background(Impala.panel)
            .navigationTitle("Icon wählen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen") { dismiss() }
                }
                ToolbarItem(placement: .destructiveAction) {
                    Button("Entfernen") {
                        selectIcon(nil)
                    }
                }
            }
            .task {
                if let s = store.core.page(id: pageId)?.summary {
                    let res = PageStyle.resolve(s)
                    selectedColor = res.color
                    if !s.icon.trimmingCharacters(in: .whitespaces).isEmpty { currentName = res.name }
                }
            }
        }
        .presentationDetents([.height(420), .medium])
    }

    private func selectIcon(_ icon: String?) {
        try? store.core.setPageIcon(id: pageId, icon: icon)
        dismiss()
    }
}
