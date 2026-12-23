import SwiftUI

/// Karteikarten-Übersicht (`ankiOverviewHtml` in web/anki-overview.js): der heutige Tag als Karte, darunter
/// je Hauptstapel eine Karte mit seinen Unterstapeln als Zeilen. Alle Zahlen liefert `cardsOverview` im Kern.
struct DeckOverviewScreen: View {
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let cards = shell.cards
        let entries = cards.entries
        ScrollView {
            VStack(alignment: .leading, spacing: Space.s5) {
                header.riseIn(0)
                if let today = cards.overview?.today {
                    TodayCard(today: today, hasDecks: !entries.isEmpty).riseIn(1)
                    if !entries.isEmpty {
                        VStack(alignment: .leading, spacing: Space.s3) {
                            HStack(alignment: .firstTextBaseline) {
                                Text("Stapel").font(.system(size: TextSize.md, weight: .semibold)).foregroundStyle(Impala.text)
                                Spacer(minLength: Space.s4)
                                if today.phase != .empty { StackLegend(parts: StackPart.stockLegend, counts: false) }
                            }
                            ForEach(DeckGroup.byRoot(entries)) { group in
                                VStack(spacing: 0) {
                                    ForEach(group.rows) { e in
                                        if e.depth > 0 {
                                            Divider().overlay(Impala.edgeSoft)
                                                .padding(.leading, DeckRow.textInset + CGFloat(e.depth - 1) * DeckRow.indent)
                                        }
                                        DeckRow(entry: e)
                                    }
                                }
                                .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
                                .overlay(RoundedRectangle(cornerRadius: Radius.lg, style: .continuous).stroke(Impala.edgeSoft, lineWidth: 1))
                            }
                        }
                        .riseIn(2)
                        .animation(.snappy(duration: 0.28), value: entries.map(\.id))
                    }
                }
            }
            .padding(Space.s6)
            .frame(maxWidth: 960, alignment: .leading)
            .frame(maxWidth: .infinity)
        }
    }

    /// Wie die Kopfzeile der PWA: Statistik, Optionen (Tageslimits & Leech), ＋ Neu.
    private var header: some View {
        let cards = shell.cards
        return HStack {
            HStack(spacing: Space.s2) {
                Icon("cards", size: 24).foregroundStyle(Impala.text2)
                Text("Karteikarten").font(.system(size: TextSize.lg, weight: .semibold)).foregroundStyle(Impala.text)
            }
            Spacer()
            HeaderButton(icon: "chart", label: "Statistik") { withAnimation(.smooth) { cards.view = .stats } }
            HeaderButton(icon: "gear", label: "Optionen") { cards.options = DeckOptionsTarget(deck: nil) }
            Menu {
                MenuItem("Neue Karte", icon: "cards") { cards.editor = CardEditorTarget(cardId: nil, deck: nil) }
                MenuItem("Neuer Stapel", icon: "plus") { cards.dialog = .new }
                Divider()
                MenuItem("Import", icon: "download") { cards.io = .importing }
                MenuItem("Export", icon: "upload") { cards.io = .exporting }
                Divider()
                MenuItem("Archivierte Karten & Stapel", icon: "archive") { withAnimation(.smooth) { cards.view = .archive } }
            } label: {
                Text("＋ Neu")
                    .font(.system(size: TextSize.sm, weight: .semibold))
                    .foregroundStyle(Impala.accent)
                    .padding(.horizontal, 14)
                    .frame(minHeight: 36)
                    .background(Impala.accent.opacity(0.09), in: Capsule())
                    .overlay(Capsule().stroke(Impala.accentBorder, lineWidth: 1))
            }
        }
    }
}

/// Hauptstapel mit seinen sichtbaren Unterstapeln.
private struct DeckGroup: Identifiable {
    var rows: [DeckEntry]
    var id: String { rows[0].name }

    static func byRoot(_ entries: [DeckEntry]) -> [DeckGroup] {
        var groups: [DeckGroup] = []
        for e in entries {
            if e.depth == 0 || groups.isEmpty { groups.append(DeckGroup(rows: [e])) } else { groups[groups.count - 1].rows.append(e) }
        }
        return groups
    }
}

/// Runder Knopf der Kopfzeile (Statistik, Optionen).
private struct HeaderButton: View {
    let icon: String
    let label: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Icon(icon, size: 16)
                Text(label).font(.system(size: TextSize.sm, weight: .medium))
            }
            .foregroundStyle(Impala.text2)
            .padding(.horizontal, 12)
            .frame(minHeight: 36)
            .contentShape(Capsule())
        }
        .pressable()
        .accessibilityLabel(label)
    }
}

/// Stapel-Zeile (`deckRowHtml`): Name, Kenntnisstand als Balken, heute offene Karten mit Dauer, ⋯-Menü.
/// Antippen lernt den Stapel; ist nichts offen, zeigt es seine Karten.
private struct DeckRow: View {
    static let indent: CGFloat = 20
    static let textInset: CGFloat = 46

    let entry: DeckEntry
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let sub = entry.depth > 0
        HStack(spacing: Space.s3) {
            Group {
                if entry.hasKids {
                    Chevron(open: !entry.collapsed) { withAnimation(.snappy(duration: 0.28)) { shell.cards.toggle(entry.name) } }
                } else {
                    Color.clear
                }
            }
            .frame(width: 22, height: 22)
            VStack(alignment: .leading, spacing: 2) {
                Text(entry.label)
                    .font(.system(size: sub ? TextSize.base : TextSize.md, weight: sub ? .medium : .semibold))
                    .foregroundStyle(Impala.text)
                    .lineLimit(1)
                Text((entry.total > 0 ? Deck.cardsText(Int(entry.total)) : "Noch leer") + (entry.suspended > 0 ? " · \(entry.suspended) ausgesetzt" : ""))
                    .font(.system(size: TextSize.xs))
                    .foregroundStyle(Impala.text2)
                    .lineLimit(1)
            }
            Spacer(minLength: Space.s2)
            if entry.total > entry.suspended {
                StackBar(parts: StackPart.stock(entry), height: 6).frame(width: 140)
            }
            today.frame(minWidth: 84, alignment: .trailing)
            Group {
                if entry.open && !sub { TintButton(title: "Lernen", action: activate) } else { Color.clear.frame(height: 1) }
            }
            .frame(width: 84)
            Menu { DeckMenuItems(name: entry.name) } label: {
                Icon("dots", size: 18).foregroundStyle(Impala.text2).frame(width: 40, height: 40).contentShape(Rectangle())
            }
            .accessibilityLabel("Weitere Optionen")
        }
        .padding(.leading, Space.s3 + CGFloat(max(0, entry.depth - 1)) * Self.indent)
        .padding(.trailing, Space.s2)
        .padding(.vertical, Space.rowPadding)
        .frame(minHeight: sub ? 52 : 64)
        .contentShape(Rectangle())
        .onTapGesture(perform: activate)
        .contextMenu { DeckMenuItems(name: entry.name) }
        .transition(.opacity)
    }

    private func activate() {
        if entry.open { shell.openCards(.review(deck: entry.name, mix: false)) } else { shell.openCards(.browse(deck: entry.name)) }
    }

    @ViewBuilder private var today: some View {
        if entry.today > 0 {
            VStack(alignment: .trailing, spacing: 0) {
                Text("\(entry.today)")
                    .font(.system(size: entry.depth > 0 ? TextSize.md : TextSize.lg, weight: .semibold))
                    .foregroundStyle(Impala.text)
                    .contentTransition(.numericText())
                Text(entry.open ? "\(entry.minutes) Min." : "später").font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
            }
            .monospacedDigit()
        } else if entry.total > 0 {
            HStack(spacing: Space.s1) {
                Icon("check", size: 12).foregroundStyle(Impala.success)
                Text(Deck.nextDay(entry.nextInDays) ?? "fertig").font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
            }
        }
    }
}
