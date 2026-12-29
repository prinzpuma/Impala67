import Foundation
import SwiftUI

private extension AiChangeKind {
    var color: Color {
        switch self {
        case .created: Impala.success
        case .updated: Impala.accent
        case .deleted: Impala.danger
        }
    }
}

private let diffMono = Font.system(size: 12.5, design: .monospaced)

// funktion: lernen.aenderungskarte
/// Blatt mit Zusammenfassung und Zeilen-Diff einer KI-Änderungskarte (`openChangePreview` / `diffLines`).
struct ChatDiffSheet: View {
    let title: String
    let changes: AiChanges
    let undone: Bool
    let canUndo: Bool
    let onUndo: () -> Void
    @Environment(\.dismiss) private var dismiss
    /// Zeilenvergleich je Seite (Stelle in `pages`); fehlt eine berechnete Seite, war die Änderung zu groß.
    @State private var diffs: [Int: [AiDiffLine]]?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: Space.s4) {
                    SummaryHeader(title: title, changes: changes, undone: undone)

                    ForEach(Array(changes.pages.enumerated()), id: \.offset) { idx, page in
                        PageDiffCard(page: page, diff: diffs?[idx], loading: page.contentChanged && diffs == nil)
                    }
                    ForEach(changes.sections, id: \.title) { ItemSection(section: $0) }
                }
                .padding(Space.s4)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .background(Impala.panel)
            .navigationTitle("Änderungen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen") { dismiss() }
                }
                if !undone {
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Rückgängig") {
                            onUndo()
                            dismiss()
                        }
                        .disabled(!canUndo)
                    }
                }
            }
        }
        .task {
            let pages = changes.pages
            let computed = await Task.detached(priority: .userInitiated) {
                var map: [Int: [AiDiffLine]] = [:]
                for (idx, page) in pages.enumerated() where page.contentChanged {
                    map[idx] = aiDiffLines(before: page.before, after: page.after)
                }
                return map
            }.value
            if !Task.isCancelled { diffs = computed }
        }
    }
}

private struct SummaryHeader: View {
    let title: String
    let changes: AiChanges
    let undone: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            Text(title)
                .font(.system(size: TextSize.md, weight: .semibold))
                .foregroundStyle(Impala.text)
            HStack(spacing: Space.s2) {
                ForEach(changes.counts, id: \.text) { CountPill(text: $0.text, color: $0.kind.color) }
                Spacer(minLength: 0)
                if undone {
                    CountPill(text: "Rückgängig gemacht", color: Impala.text2)
                }
            }
            if changes.pages.contains(where: \.contentChanged) {
                HStack(spacing: Space.s3) {
                    LegendChip(text: "+ hinzugefügt", color: Impala.success)
                    LegendChip(text: "− entfernt", color: Impala.danger)
                }
            }
        }
    }
}

private struct CountPill: View {
    let text: String
    let color: Color

    var body: some View {
        Text(text)
            .font(.system(size: TextSize.xs, weight: .medium))
            .foregroundStyle(color)
            .lineLimit(1)
            .padding(.horizontal, Space.s2)
            .padding(.vertical, 3)
            .background(color.opacity(0.12), in: Capsule())
    }
}

private struct LegendChip: View {
    let text: String
    let color: Color

    var body: some View {
        Text(text)
            .font(.system(size: TextSize.xs, weight: .medium))
            .foregroundStyle(color)
    }
}

private struct PageDiffCard: View {
    let page: AiPageChange
    let diff: [AiDiffLine]?
    let loading: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            VStack(alignment: .leading, spacing: Space.s1) {
                HStack(spacing: Space.s2) {
                    Icon("file", size: 14).foregroundStyle(Impala.text2)
                    Text(page.title)
                        .font(.system(size: TextSize.sm, weight: .semibold))
                        .foregroundStyle(Impala.text)
                        .lineLimit(2)
                    Spacer(minLength: Space.s2)
                    CountPill(text: page.badge, color: page.kind.color)
                }
                if !page.detail.isEmpty {
                    Text(page.detail)
                        .font(.system(size: TextSize.xs))
                        .foregroundStyle(Impala.text2)
                }
            }
            .padding(Space.s3)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Impala.surface)

            if page.contentChanged {
                Divider().overlay(Impala.edgeSoft)
                if loading {
                    HStack(spacing: Space.s2) {
                        ProgressView().controlSize(.small)
                        Text("Unterschiede werden berechnet…")
                            .font(.system(size: TextSize.xs))
                            .foregroundStyle(Impala.text2)
                    }
                    .padding(Space.s3)
                } else if let diff {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(Array(diff.enumerated()), id: \.offset) { DiffLineRow(line: $0.element) }
                    }
                    .padding(.vertical, Space.s1)
                } else {
                    LargeDiffFallback(before: page.before, after: page.after)
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.md, style: .continuous).stroke(Impala.edgeSoft))
    }
}

private struct DiffLineRow: View {
    let line: AiDiffLine

    var body: some View {
        switch line.mark {
        case .added:
            lineBody(mark: "+", text: line.text, markColor: Impala.success, background: Impala.success.opacity(0.14))
        case .removed:
            lineBody(mark: "−", text: line.text, markColor: Impala.danger, background: Impala.danger.opacity(0.14))
        case .same:
            lineBody(mark: " ", text: line.text, markColor: Impala.text2, background: .clear)
        case .gap:
            Text(line.text)
                .font(.system(size: TextSize.xs))
                .foregroundStyle(Impala.text2)
                .frame(maxWidth: .infinity)
                .padding(.vertical, 6)
                .background(Impala.surfaceSubtle)
        }
    }

    private func lineBody(mark: String, text: String, markColor: Color, background: Color) -> some View {
        HStack(alignment: .top, spacing: 0) {
            Text(mark)
                .font(diffMono.bold())
                .foregroundStyle(markColor)
                .frame(width: 18)
            Text(text.isEmpty ? " " : text)
                .font(diffMono)
                .foregroundStyle(Impala.text)
                .frame(maxWidth: .infinity, alignment: .leading)
                .textSelection(.enabled)
        }
        .padding(.horizontal, Space.s2)
        .padding(.vertical, 1.5)
        .background(background)
    }
}

private struct LargeDiffFallback: View {
    let before: String
    let after: String

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            Text("Sehr große Änderung: Beide Fassungen stehen untereinander.")
                .font(.system(size: TextSize.xs))
                .foregroundStyle(Impala.text2)
            fallbackPane(label: "Vorher", text: before, tint: Impala.danger)
            fallbackPane(label: "Nachher", text: after, tint: Impala.success)
        }
        .padding(Space.s3)
    }

    private func fallbackPane(label: String, text: String, tint: Color) -> some View {
        VStack(alignment: .leading, spacing: Space.s1) {
            Text(label)
                .font(.system(size: TextSize.xs, weight: .semibold))
                .foregroundStyle(tint)
            Text(text.isEmpty ? "—" : text)
                .font(diffMono)
                .foregroundStyle(Impala.text)
                .frame(maxWidth: .infinity, alignment: .leading)
                .textSelection(.enabled)
                .padding(Space.s2)
                .background(tint.opacity(0.08), in: RoundedRectangle(cornerRadius: Radius.xs, style: .continuous))
        }
    }
}

private struct ItemSection: View {
    let section: AiChangeSection

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            HStack(spacing: Space.s1) {
                Icon(section.icon, size: 13).foregroundStyle(Impala.text2)
                Text("\(section.title) (\(section.items.count))")
                    .font(.system(size: TextSize.xs, weight: .semibold))
                    .foregroundStyle(Impala.text2)
            }
            VStack(spacing: 0) {
                ForEach(Array(section.items.enumerated()), id: \.offset) { idx, item in
                    if idx > 0 { Divider().overlay(Impala.edgeSoft) }
                    HStack(alignment: .top, spacing: Space.s2) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(item.label)
                                .font(.system(size: TextSize.sm))
                                .foregroundStyle(Impala.text)
                                .lineLimit(2)
                            if !item.detail.isEmpty {
                                Text(item.detail)
                                    .font(.system(size: TextSize.xs))
                                    .foregroundStyle(Impala.text2)
                            }
                        }
                        Spacer(minLength: Space.s2)
                        CountPill(text: item.badge, color: item.kind.color)
                    }
                    .padding(.horizontal, Space.s3)
                    .padding(.vertical, Space.s2)
                }
            }
            .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: Radius.md, style: .continuous).stroke(Impala.edgeSoft))
        }
    }
}
