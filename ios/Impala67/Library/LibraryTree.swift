import SwiftUI

/// Text- und Zählhilfen für die Bibliothek (wortgleich zur PWA).
enum LibraryText {
    static func count(_ n: Int, _ one: String, _ many: String) -> String {
        "\(n) \(n == 1 ? one : many)"
    }

    static func pagesAndHefte(pages: Int, hefte: Int, omitZeroHefte: Bool = false) -> String {
        let p = count(pages, "Seite", "Seiten")
        if omitZeroHefte && hefte == 0 { return p }
        return p + " · " + count(hefte, "Heft", "Hefte")
    }

    /// Zieht ein führendes Emoji im Titel ins Icon (`splitTreeIconTitle` in web/library.js),
    /// sofern die Seite kein eigenes Cover-Bild oder eigenes Icon hat.
    static func splitIconTitle(_ page: PageSummary) -> (emoji: String?, title: String) {
        let raw = page.title.trimmingCharacters(in: .whitespaces)
        let title = raw.isEmpty ? "Ohne Titel" : raw
        if page.coverImg == nil && page.icon.trimmingCharacters(in: .whitespaces).isEmpty,
           let first = title.first, isLeadingEmoji(first) {
            let afterFirst = title.dropFirst()
            if let next = afterFirst.first, next.isWhitespace {
                let rest = afterFirst.drop(while: \.isWhitespace)
                if !rest.isEmpty {
                    return (String(first), String(rest))
                }
            }
        }
        return (PageStyle.emoji(page), title)
    }

    private static func isLeadingEmoji(_ ch: Character) -> Bool {
        guard let first = ch.unicodeScalars.first else { return false }
        if first.properties.isEmojiPresentation { return true }
        return ch.unicodeScalars.count > 1
            && first.properties.isEmoji
            && first.value > 0x238C
    }
}

/// Abschnittskopf im Seitenbaum (`.notion-tree-workspace-name`): links Name, rechts dezente Statistik.
/// Keine Karte/Box mehr um die Zeilen.
struct TreeSectionHeader: View {
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    let title: String
    let meta: String

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    var body: some View {
        HStack(alignment: .center, spacing: Space.s2) {
            Text(title)
                .font(.system(size: TextSize.sm, weight: .semibold))
                .tracking(0.005 * TextSize.sm)
                .foregroundStyle(Impala.text2)
                .lineLimit(1)
            Spacer(minLength: Space.s2)
            if !meta.isEmpty {
                Text(meta)
                    .font(.system(size: TextSize.xs, weight: .medium).monospacedDigit())
                    .foregroundStyle(Impala.text2.opacity(0.72))
                    .lineLimit(1)
            }
        }
        .padding(.horizontal, 12)
        .padding(.bottom, isCompact ? 6 : 10)
    }
}

/// Offene Baumzeile (`.notion-tree-row`) ohne Box-in-Box, für Notion und Archiv.
struct TreeRow<Actions: View>: View {
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue
    let page: PageSummary
    var depth: Int = 0
    var hasKids: Bool = false
    var collapsed: Bool = false
    var showCaretSlot: Bool = true
    let dateText: String
    let isLast: Bool
    var onToggle: (() -> Void)? = nil
    let actions: Actions
    @State private var hovered = false

    private var isCompact: Bool { density == AppDensity.compact.rawValue }

    init(
        page: PageSummary,
        depth: Int = 0,
        hasKids: Bool = false,
        collapsed: Bool = false,
        showCaretSlot: Bool = true,
        dateText: String,
        isLast: Bool,
        onToggle: (() -> Void)? = nil,
        @ViewBuilder actions: () -> Actions
    ) {
        self.page = page
        self.depth = depth
        self.hasKids = hasKids
        self.collapsed = collapsed
        self.showCaretSlot = showCaretSlot
        self.dateText = dateText
        self.isLast = isLast
        self.onToggle = onToggle
        self.actions = actions()
    }

    var body: some View {
        let split = LibraryText.splitIconTitle(page)
        let rowRadius: CGFloat = isCompact ? 0 : Radius.md
        HStack(spacing: isCompact ? Space.s2 : Space.s3) {
            if showCaretSlot {
                caret
            }
            PageGlyph(page: page, emoji: split.emoji, compact: isCompact)
            Text(split.title)
                .font(.system(size: TextSize.base, weight: depth == 0 ? .semibold : .medium))
                .foregroundStyle(Impala.text)
                .lineLimit(1)
            Spacer(minLength: Space.s3)
            HStack(spacing: 14) {
                if page.kind == .heft {
                    HeftKindBadge(compact: isCompact)
                }
                Text(dateText)
                    .font(.system(size: TextSize.xs).monospacedDigit())
                    .foregroundStyle(Impala.text2.opacity(0.78))
                    .lineLimit(1)
                    .frame(minWidth: 60, alignment: .trailing)
            }
            actions
        }
        .frame(minHeight: isCompact ? 38 : 46)
        .padding(.vertical, isCompact ? 4 : 6)
        .padding(.trailing, 14)
        .padding(.leading, 10 + CGFloat(depth) * 26)
        .background(hovered ? Impala.surface : .clear, in: RoundedRectangle(cornerRadius: rowRadius, style: .continuous))
        .overlay(alignment: .bottom) {
            if !isLast && !hovered {
                Rectangle()
                    .fill(Impala.surfaceSubtle)
                    .frame(height: 1)
            }
        }
        .contentShape(Rectangle())
        .onHover { hovered = $0 }
        .animation(.snappy(duration: 0.16), value: hovered)
        .animation(.snappy, value: collapsed)
    }

    @ViewBuilder
    private var caret: some View {
        if hasKids, let onToggle {
            Button(action: onToggle) {
                Icon("chevron-right", size: 13)
                    .rotationEffect(.degrees(collapsed ? 0 : 90))
                    .foregroundStyle(Impala.text2.opacity(0.65))
                    .frame(width: 20, height: 20)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(collapsed ? "Aufklappen" : "Zuklappen")
        } else {
            Color.clear.frame(width: 20, height: 20)
        }
    }
}

extension TreeRow where Actions == EmptyView {
    init(
        page: PageSummary,
        depth: Int = 0,
        hasKids: Bool = false,
        collapsed: Bool = false,
        showCaretSlot: Bool = true,
        dateText: String,
        isLast: Bool,
        onToggle: (() -> Void)? = nil
    ) {
        self.init(
            page: page,
            depth: depth,
            hasKids: hasKids,
            collapsed: collapsed,
            showCaretSlot: showCaretSlot,
            dateText: dateText,
            isLast: isLast,
            onToggle: onToggle,
            actions: { EmptyView() }
        )
    }
}

/// Dezente Marke nur für Hefte (`.notion-tree-row.is-heft .lib-kind`).
private struct HeftKindBadge: View {
    let compact: Bool

    var body: some View {
        Text("Heft")
            .font(.system(size: TextSize.xxs, weight: .semibold))
            .foregroundStyle(Impala.accent)
            .padding(.horizontal, 9)
            .padding(.vertical, 2)
            .background(
                Impala.accentSoft,
                in: RoundedRectangle(cornerRadius: compact ? 0 : 99, style: .continuous)
            )
    }
}

/// Symbol-Kachel (`.notion-tree-icon`, 30×30): eigenes Cover-Bild, Emoji oder Symbol nach Art.
/// Hefte erhalten Akzent-Fläche und Akzent-Symbol (`accentSoft`/`accent`).
struct PageGlyph: View {
    let page: PageSummary
    let emoji: String?
    let compact: Bool

    var body: some View {
        let radius: CGFloat = compact ? 0 : Radius.sm
        let shape = RoundedRectangle(cornerRadius: radius, style: .continuous)
        let isHeft = page.kind == .heft
        Group {
            if let img = page.coverImg {
                CoverImage(id: img)
                    .frame(width: 30, height: 30)
                    .clipShape(shape)
                    .overlay(shape.strokeBorder(.black.opacity(0.10), lineWidth: 1))
            } else if let emoji {
                Text(emoji)
                    .font(.system(size: TextSize.md))
            } else {
                Icon(isHeft ? "notebook" : page.pdfId != nil ? "file" : "note", size: 15)
                    .foregroundStyle(isHeft ? Impala.accent : Impala.text2)
            }
        }
        .frame(width: 30, height: 30)
        .background(isHeft ? Impala.accentSoft : Impala.surfaceSubtle, in: shape)
    }
}

/// Menü beim Halten einer Bibliothekszeile bzw. Kachel.
struct PageMenu: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    let page: PageSummary
    let onOpen: (PageSummary) -> Void

    init(page: PageSummary, onOpen: @escaping (PageSummary) -> Void) {
        self.page = page
        self.onOpen = onOpen
    }

    var body: some View {
        MenuItem(page.pdfId != nil ? "PDF öffnen" : "Öffnen", icon: page.pdfId != nil ? "book-open" : "note") { onOpen(page) }
        if page.pdfId != nil {
            MenuItem("Als Seite öffnen", icon: "note") { shell.open(page.id) }
        }
        MenuItem(page.favorite ? "Favorit entfernen" : "Zu Favoriten", icon: "star") {
            try? store.core.setPageFavorite(id: page.id, favorite: !page.favorite)
        }
        MenuItem("Archivieren", icon: "archive") {
            shell.close(page.id)
            attempt("archivePage", { try store.core.archivePage(id: page.id) })
        }
        MenuItem("In Papierkorb", icon: "trash", role: .destructive) {
            shell.close(page.id)
            attempt("trashPage", { try store.core.trashPage(id: page.id) })
        }
    }
}
