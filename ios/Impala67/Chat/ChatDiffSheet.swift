import Foundation
import SwiftUI

/// Strukturierte Sicht auf den Rückgängig-Satz (`undo` in `extraJson`, Format `impala-tools/src/undo.rs`)
/// sowie auf ältere Einzelseiten-Karten (`before`/`after`/`pageId`/`created`).
struct ChatChangeSet: Identifiable, Sendable {
    let id = UUID()
    let pages: [PageChange]
    let cards: [ItemChange]
    let decks: [ItemChange]
    let heftDocs: [ItemChange]
    let folders: [ItemChange]
    let deckConfChanged: Bool

    enum ChangeKind: Sendable {
        case created
        case updated
        case deleted

        var label: String {
            switch self {
            case .created: "Neu"
            case .updated: "Geändert"
            case .deleted: "Gelöscht"
            }
        }

        var color: Color {
            switch self {
            case .created: Impala.success
            case .updated: Impala.accent
            case .deleted: Impala.danger
            }
        }
    }

    struct PageChange: Identifiable, Sendable {
        let id: String
        let title: String
        let kind: ChangeKind
        let badgeLabel: String
        let notes: [String]
        let beforeContent: String
        let afterContent: String

        var hasContentChange: Bool { beforeContent != afterContent }
    }

    struct ItemChange: Identifiable, Sendable {
        let id: String
        let label: String
        let detail: String?
        let kind: ChangeKind
        let badgeLabel: String
    }

    var counts: (created: Int, updated: Int, deleted: Int) {
        var created = 0
        var updated = deckConfChanged ? 1 : 0
        var deleted = 0
        func tally(_ kind: ChangeKind) {
            switch kind {
            case .created: created += 1
            case .updated: updated += 1
            case .deleted: deleted += 1
            }
        }
        pages.forEach { tally($0.kind) }
        cards.forEach { tally($0.kind) }
        decks.forEach { tally($0.kind) }
        heftDocs.forEach { tally($0.kind) }
        folders.forEach { tally($0.kind) }
        return (created, updated, deleted)
    }

    var hasContentDiff: Bool { pages.contains { $0.hasContentChange } }

    var isEmpty: Bool {
        pages.isEmpty && cards.isEmpty && decks.isEmpty && heftDocs.isEmpty && folders.isEmpty && !deckConfChanged
    }

    static func parse(extraJson: String) -> ChatChangeSet? {
        guard extraJson.utf8.count > 2,
              let extra = (try? JSONSerialization.jsonObject(with: Data(extraJson.utf8))) as? [String: Any]
        else { return nil }

        if let undo = object(extra, "undo") {
            let pages = parsePages(list(undo, "pages"))
            let pageTitles = Dictionary(pages.map { ($0.id, $0.title) }, uniquingKeysWith: { _, latest in latest })
            let cards = parseCards(list(undo, "cards"))
            let decks = parseDecks(list(undo, "decks"))
            let heftDocs = parseHeftDocs(list(undo, "heftDocs"), pageTitles: pageTitles)
            let folders = parseFolders(list(undo, "gnFolders"))
            let deckConfChanged = object(undo, "deckConf") != nil
            let set = ChatChangeSet(
                pages: pages,
                cards: cards,
                decks: decks,
                heftDocs: heftDocs,
                folders: folders,
                deckConfChanged: deckConfChanged
            )
            return set.isEmpty ? nil : set
        }

        // Älteres Einzelseiten-Format (`before`/`after`/`pageId`/`pageTitle`/`created`).
        let before = object(extra, "before")
        let after = object(extra, "after")
        guard before != nil || after != nil else { return nil }
        let id = string(extra, "pageId") ?? "legacy-page"
        let title = nonEmpty(string(after, "title"))
            ?? nonEmpty(string(extra, "pageTitle"))
            ?? nonEmpty(string(before, "title"))
            ?? "Unbenannte Seite"
        let created = bool(extra, "created") || before == nil
        let kind: ChangeKind = created ? .created : (after == nil ? .deleted : .updated)
        let page = PageChange(
            id: id,
            title: title,
            kind: kind,
            badgeLabel: kind.label,
            notes: [],
            beforeContent: string(before, "content") ?? "",
            afterContent: string(after, "content") ?? ""
        )
        return ChatChangeSet(pages: [page], cards: [], decks: [], heftDocs: [], folders: [], deckConfChanged: false)
    }

    private static func parsePages(_ raw: [[String: Any]]) -> [PageChange] {
        raw.enumerated().map { idx, entry in
            let id = string(entry, "id") ?? "page-\(idx)"
            let before = object(entry, "before")
            let after = object(entry, "after")
            let bTitle = string(before, "title") ?? ""
            let aTitle = string(after, "title") ?? ""
            let title = nonEmpty(aTitle) ?? nonEmpty(bTitle) ?? "Unbenannte Seite"
            var notes: [String] = []
            var kind: ChangeKind
            var badge: String

            if before == nil && after != nil {
                kind = .created
                badge = "Neu"
            } else if before != nil && after == nil {
                kind = .deleted
                badge = "Gelöscht"
            } else {
                let wasTrashed = bool(before, "trashed")
                let isTrashed = bool(after, "trashed")
                let wasArchived = bool(before, "archived")
                let isArchived = bool(after, "archived")
                if !wasTrashed && isTrashed {
                    kind = .deleted
                    badge = "Papierkorb"
                    notes.append("In den Papierkorb verschoben")
                } else {
                    kind = .updated
                    badge = "Geändert"
                    if wasTrashed && !isTrashed { notes.append("Aus dem Papierkorb wiederhergestellt") }
                }
                if !wasArchived && isArchived { notes.append("Archiviert") }
                else if wasArchived && !isArchived { notes.append("Aus dem Archiv geholt") }
                if bTitle != aTitle {
                    notes.append(bTitle.isEmpty ? "Titel gesetzt" : "Titel: „\(bTitle)“ → „\(aTitle)“")
                }
                if (string(before, "parentId") ?? "") != (string(after, "parentId") ?? "") {
                    notes.append("Verschoben")
                }
                if (string(before, "gnFolderId") ?? "") != (string(after, "gnFolderId") ?? "") {
                    notes.append("Heft-Ordner geändert")
                }
            }

            return PageChange(
                id: id,
                title: title,
                kind: kind,
                badgeLabel: badge,
                notes: notes,
                beforeContent: string(before, "content") ?? "",
                afterContent: string(after, "content") ?? ""
            )
        }
    }

    private static func parseCards(_ raw: [[String: Any]]) -> [ItemChange] {
        raw.enumerated().map { idx, entry in
            let id = string(entry, "id") ?? "card-\(idx)"
            let before = object(entry, "before")
            let after = object(entry, "after")
            let front = nonEmpty(string(after, "front")) ?? nonEmpty(string(before, "front")) ?? ""
            let label = front.split(separator: "\n", omittingEmptySubsequences: true).first.map {
                String($0).trimmingCharacters(in: .whitespacesAndNewlines)
            } ?? "Karteikarte"
            let deck = nonEmpty(string(after, "deck")) ?? nonEmpty(string(before, "deck"))
            var parts: [String] = []
            if let deck { parts.append(deck) }

            let kind: ChangeKind
            let badge: String
            if before == nil && after != nil {
                kind = .created
                badge = "Neu"
            } else if before != nil && after == nil {
                kind = .deleted
                badge = "Gelöscht"
            } else {
                let wasTrashed = bool(before, "trashed")
                let isTrashed = bool(after, "trashed")
                if !wasTrashed && isTrashed {
                    kind = .deleted
                    badge = "Papierkorb"
                    parts.append("In den Papierkorb verschoben")
                } else {
                    kind = .updated
                    badge = "Geändert"
                    if wasTrashed && !isTrashed { parts.append("Wiederhergestellt") }
                    var changed: [String] = []
                    if (string(before, "front") ?? "") != (string(after, "front") ?? "") { changed.append("Vorderseite") }
                    if (string(before, "back") ?? "") != (string(after, "back") ?? "") { changed.append("Rückseite") }
                    if (string(before, "deck") ?? "") != (string(after, "deck") ?? "") { changed.append("Stapel") }
                    let wasSusp = bool(before, "suspended")
                    let isSusp = bool(after, "suspended")
                    if !wasSusp && isSusp { changed.append("Ausgesetzt") }
                    else if wasSusp && !isSusp { changed.append("Aktiviert") }
                    if !changed.isEmpty { parts.append(changed.joined(separator: ", ")) }
                }
            }
            return ItemChange(id: id, label: label, detail: parts.isEmpty ? nil : parts.joined(separator: " · "), kind: kind, badgeLabel: badge)
        }
    }

    private static func parseDecks(_ raw: [[String: Any]]) -> [ItemChange] {
        raw.enumerated().map { idx, entry in
            let id = string(entry, "id") ?? "deck-\(idx)"
            let before = object(entry, "before")
            let after = object(entry, "after")
            let label = nonEmpty(string(after, "name")) ?? nonEmpty(string(before, "name")) ?? id
            var notes: [String] = []
            let kind: ChangeKind
            let badge: String
            if before == nil && after != nil {
                kind = .created
                badge = "Neu"
            } else if before != nil && after == nil {
                kind = .deleted
                badge = "Gelöscht"
            } else {
                let wasTrashed = bool(before, "trashed")
                let isTrashed = bool(after, "trashed")
                if !wasTrashed && isTrashed {
                    kind = .deleted
                    badge = "Papierkorb"
                    notes.append("In den Papierkorb verschoben")
                } else {
                    kind = .updated
                    badge = "Geändert"
                    if wasTrashed && !isTrashed { notes.append("Wiederhergestellt") }
                    if number(before, "order") != number(after, "order") { notes.append("Reihenfolge geändert") }
                }
            }
            return ItemChange(id: id, label: label, detail: notes.isEmpty ? nil : notes.joined(separator: " · "), kind: kind, badgeLabel: badge)
        }
    }

    private static func parseHeftDocs(_ raw: [[String: Any]], pageTitles: [String: String]) -> [ItemChange] {
        raw.enumerated().map { idx, entry in
            let id = string(entry, "id") ?? "heft-\(idx)"
            let before = object(entry, "before")
            let after = object(entry, "after")
            let bCount = (before?["pages"] as? [Any])?.count ?? 0
            let aCount = (after?["pages"] as? [Any])?.count ?? 0
            let kind: ChangeKind = before == nil ? .created : (after == nil ? .deleted : .updated)
            let detail = bCount != aCount ? "Seiten: \(bCount) → \(aCount)" : "Handschrift-Seiten geändert"
            return ItemChange(id: id, label: pageTitles[id] ?? "Heft", detail: detail, kind: kind, badgeLabel: kind.label)
        }
    }

    private static func parseFolders(_ raw: [[String: Any]]) -> [ItemChange] {
        raw.enumerated().map { idx, entry in
            let id = string(entry, "id") ?? "folder-\(idx)"
            let before = object(entry, "before")
            let after = object(entry, "after")
            let bTitle = string(before, "title") ?? ""
            let aTitle = string(after, "title") ?? ""
            let label = nonEmpty(aTitle) ?? nonEmpty(bTitle) ?? "Ordner"
            let kind: ChangeKind = before == nil ? .created : (after == nil ? .deleted : .updated)
            var notes: [String] = []
            if before != nil && after != nil {
                if bTitle != aTitle && !bTitle.isEmpty { notes.append("Vorher: „\(bTitle)“") }
                if (string(before, "parentId") ?? "") != (string(after, "parentId") ?? "") { notes.append("Verschoben") }
                if number(before, "order") != number(after, "order") { notes.append("Reihenfolge geändert") }
            }
            return ItemChange(id: id, label: label, detail: notes.isEmpty ? nil : notes.joined(separator: " · "), kind: kind, badgeLabel: kind.label)
        }
    }

    private static func list(_ dict: [String: Any], _ key: String) -> [[String: Any]] {
        dict[key] as? [[String: Any]] ?? []
    }

    private static func object(_ dict: [String: Any], _ key: String) -> [String: Any]? {
        dict[key] as? [String: Any]
    }

    private static func string(_ dict: [String: Any]?, _ key: String) -> String? {
        dict?[key] as? String
    }

    private static func nonEmpty(_ value: String?) -> String? {
        guard let trimmed = value?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty else { return nil }
        return trimmed
    }

    private static func bool(_ dict: [String: Any]?, _ key: String) -> Bool {
        dict?[key] as? Bool == true
    }

    private static func number(_ dict: [String: Any]?, _ key: String) -> Double? {
        (dict?[key] as? NSNumber)?.doubleValue
    }
}

private enum UnifiedDiffLine: Identifiable, Sendable {
    case added(id: Int, text: String)
    case removed(id: Int, text: String)
    case same(id: Int, text: String)
    case gap(id: Int, count: UInt64)

    var id: Int {
        switch self {
        case .added(let id, _), .removed(let id, _), .same(let id, _), .gap(let id, _): id
        }
    }
}

private enum DiffResult: Sendable {
    case lines([UnifiedDiffLine])
    case tooLarge

    static func compute(before: String, after: String) -> DiffResult {
        if before.isEmpty && !after.isEmpty {
            return .lines(after.split(separator: "\n", omittingEmptySubsequences: false).enumerated().map {
                .added(id: $0.offset, text: String($0.element))
            })
        }
        if !before.isEmpty && after.isEmpty {
            return .lines(before.split(separator: "\n", omittingEmptySubsequences: false).enumerated().map {
                .removed(id: $0.offset, text: String($0.element))
            })
        }
        guard let rows = conflictDiffRows(left: before, right: after) else { return .tooLarge }
        var out: [UnifiedDiffLine] = []
        var dels: [String] = []
        var adds: [String] = []
        var nextId = 0

        func flush() {
            for text in dels {
                out.append(.removed(id: nextId, text: text))
                nextId += 1
            }
            for text in adds {
                out.append(.added(id: nextId, text: text))
                nextId += 1
            }
            dels.removeAll(keepingCapacity: true)
            adds.removeAll(keepingCapacity: true)
        }

        for row in rows {
            switch row {
            case .line(let left, let right, let changed, _):
                if changed {
                    if let left { dels.append(left) }
                    if let right { adds.append(right) }
                } else {
                    flush()
                    out.append(.same(id: nextId, text: right ?? left ?? ""))
                    nextId += 1
                }
            case .gap(let count):
                flush()
                out.append(.gap(id: nextId, count: count))
                nextId += 1
            }
        }
        flush()
        return .lines(out)
    }
}

private let diffMono = Font.system(size: 12.5, design: .monospaced)

// funktion: lernen.aenderungskarte
/// Blatt mit Zusammenfassung und Zeilen-Diff einer KI-Änderungskarte (`openChangePreview` / `diffLines`).
struct ChatDiffSheet: View {
    let title: String
    let changes: ChatChangeSet
    let undone: Bool
    let canUndo: Bool
    let onUndo: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var diffs: [String: DiffResult]?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: Space.s4) {
                    SummaryHeader(title: title, changes: changes, undone: undone)

                    ForEach(changes.pages) { page in
                        PageDiffCard(page: page, diff: diffs?[page.id], loading: page.hasContentChange && diffs == nil)
                    }

                    if !changes.cards.isEmpty {
                        ItemSection(title: "Karteikarten", icon: "cards", items: changes.cards)
                    }
                    if !changes.decks.isEmpty {
                        ItemSection(title: "Stapel", icon: "layers", items: changes.decks)
                    }
                    if !changes.heftDocs.isEmpty {
                        ItemSection(title: "Hefte", icon: "pen-tool", items: changes.heftDocs)
                    }
                    if !changes.folders.isEmpty {
                        ItemSection(title: "Heft-Ordner", icon: "folder", items: changes.folders)
                    }
                    if changes.deckConfChanged {
                        ItemSection(
                            title: "Einstellungen",
                            icon: "layers",
                            items: [ChatChangeSet.ItemChange(
                                id: "deckConf",
                                label: "Lernoptionen",
                                detail: "Stapel-Einstellungen geändert",
                                kind: .updated,
                                badgeLabel: "Geändert"
                            )]
                        )
                    }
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
        .task(id: changes.id) {
            let pages = changes.pages.filter { $0.hasContentChange }
            if pages.isEmpty {
                diffs = [:]
                return
            }
            let computed = await Task.detached(priority: .userInitiated) {
                var map: [String: DiffResult] = [:]
                for page in pages {
                    map[page.id] = DiffResult.compute(before: page.beforeContent, after: page.afterContent)
                }
                return map
            }.value
            if !Task.isCancelled { diffs = computed }
        }
    }
}

private struct SummaryHeader: View {
    let title: String
    let changes: ChatChangeSet
    let undone: Bool

    var body: some View {
        let counts = changes.counts
        VStack(alignment: .leading, spacing: Space.s2) {
            Text(title)
                .font(.system(size: TextSize.md, weight: .semibold))
                .foregroundStyle(Impala.text)
            HStack(spacing: Space.s2) {
                if counts.created > 0 { CountPill(text: "Neu: \(counts.created)", color: Impala.success) }
                if counts.updated > 0 { CountPill(text: "Geändert: \(counts.updated)", color: Impala.accent) }
                if counts.deleted > 0 { CountPill(text: "Gelöscht: \(counts.deleted)", color: Impala.danger) }
                Spacer(minLength: 0)
                if undone {
                    CountPill(text: "Rückgängig gemacht", color: Impala.text2)
                }
            }
            if changes.hasContentDiff {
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
    let page: ChatChangeSet.PageChange
    let diff: DiffResult?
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
                    CountPill(text: page.badgeLabel, color: page.kind.color)
                }
                if !page.notes.isEmpty {
                    Text(page.notes.joined(separator: " · "))
                        .font(.system(size: TextSize.xs))
                        .foregroundStyle(Impala.text2)
                }
            }
            .padding(Space.s3)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Impala.surface)

            if page.hasContentChange {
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
                    switch diff {
                    case .lines(let lines):
                        VStack(alignment: .leading, spacing: 0) {
                            ForEach(lines) { line in
                                DiffLineRow(line: line)
                            }
                        }
                        .padding(.vertical, Space.s1)
                    case .tooLarge:
                        LargeDiffFallback(before: page.beforeContent, after: page.afterContent)
                    }
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: Radius.md, style: .continuous).stroke(Impala.edgeSoft))
    }
}

private struct DiffLineRow: View {
    let line: UnifiedDiffLine

    var body: some View {
        switch line {
        case .added(_, let text):
            lineBody(mark: "+", text: text, markColor: Impala.success, background: Impala.success.opacity(0.14))
        case .removed(_, let text):
            lineBody(mark: "−", text: text, markColor: Impala.danger, background: Impala.danger.opacity(0.14))
        case .same(_, let text):
            lineBody(mark: " ", text: text, markColor: Impala.text2, background: .clear)
        case .gap(_, let count):
            Text(count == 1 ? "··· 1 unveränderte Zeile ···" : "··· \(count) unveränderte Zeilen ···")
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
    let title: String
    let icon: String
    let items: [ChatChangeSet.ItemChange]

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            HStack(spacing: Space.s1) {
                Icon(icon, size: 13).foregroundStyle(Impala.text2)
                Text("\(title) (\(items.count))")
                    .font(.system(size: TextSize.xs, weight: .semibold))
                    .foregroundStyle(Impala.text2)
            }
            VStack(spacing: 0) {
                ForEach(Array(items.enumerated()), id: \.offset) { idx, item in
                    if idx > 0 { Divider().overlay(Impala.edgeSoft) }
                    HStack(alignment: .top, spacing: Space.s2) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(item.label)
                                .font(.system(size: TextSize.sm))
                                .foregroundStyle(Impala.text)
                                .lineLimit(2)
                            if let detail = item.detail {
                                Text(detail)
                                    .font(.system(size: TextSize.xs))
                                    .foregroundStyle(Impala.text2)
                            }
                        }
                        Spacer(minLength: Space.s2)
                        CountPill(text: item.badgeLabel, color: item.kind.color)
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
