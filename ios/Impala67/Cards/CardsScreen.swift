import SwiftUI

/// Karteikarten-Ansicht (ohne Tab): Startseite, Lernen oder die Karten eines Stapels (`renderAnki` der PWA).
struct CardsScreen: View {
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let view = shell.cards.view
        ZStack {
            switch view {
            case .decks:
                DeckOverviewScreen().transition(.opacity.combined(with: .scale(scale: 0.99)))
            case .review(let deck, let practice):
                ReviewScreen(deck: deck, practice: practice)
                    .id("review:\(deck ?? "*"):\(String(describing: practice))")
                    .transition(.opacity.combined(with: .move(edge: .trailing)))
            case .browse(let deck, let card):
                DeckCardsScreen(deck: deck, initialCard: card)
                    .id("browse:\(deck ?? "*"):\(card ?? "")")
                    .transition(.opacity.combined(with: .move(edge: .trailing)))
            case .stats(let deck):
                StatsScreen(deck: deck)
                    .id("stats:\(deck ?? "*")")
                    .transition(.opacity.combined(with: .move(edge: .trailing)))
            case .archive:
                CardArchiveScreen().transition(.opacity.combined(with: .move(edge: .trailing)))
            }
        }
        .animation(.smooth(duration: 0.32), value: view)
        .background(Impala.panel)
    }
}

/// Kennzahl-Kachel (`.hv-stat`/`.anki-stats`): klein die Bezeichnung, groß der Wert, darunter ein Satz.
/// `.due` mit Akzent-Tönung und -Rand, `.done` leicht grün.
struct StatCard: View {
    enum Tone { case plain, due, done }

    let label: String
    let value: String
    let note: String
    let tone: Tone
    let action: (() -> Void)?

    var body: some View {
        let content = VStack(alignment: .leading, spacing: Space.s1) {
            Text(label).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
            HStack(spacing: 6) {
                if tone == .done { Icon("check", size: 22) }
                Text(value)
                    .font(.system(size: 30, weight: .semibold, design: .rounded))
                    .kerning(-0.6)
                    .monospacedDigit()
                    .contentTransition(.numericText())
            }
            .foregroundStyle(tone == .due ? Impala.accent : tone == .done ? Impala.success : Impala.text)
            Text(note).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2)
        }
        .padding(.horizontal, 22)
        .padding(.vertical, 20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(background, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(tone == .due ? Impala.accentBorder : Impala.edgeSoft, lineWidth: 1))
        if let action {
            Button(action: action) { content }.pressable()
        } else {
            content
        }
    }

    private var background: Color {
        switch tone {
        case .plain: Impala.panel
        case .due: Impala.activeTint
        case .done: Impala.success.opacity(0.12)
        }
    }
}
