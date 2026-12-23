import SwiftUI

/// Gewählte Karte (`.kk-det`): Frage, Antwort, Lernstand und Aktionen.
struct CardDetail: View {
    let card: CardInfo
    let srs: LearnStats.Card?
    let onEdit: () -> Void
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let cards = shell.cards
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: Space.s4) {
                    MarkdownView(card.front, core: store.core, card: true).fontWeight(.semibold).environment(\.blockScale, 21 / 17)
                    Divider().overlay(Impala.edgeSoft)
                    MarkdownView(card.back, core: store.core, card: true)
                }
                .padding(Space.s6)
                .frame(maxWidth: .infinity, alignment: .leading)
                .id(card.id)
            }
            .scrollIndicators(.hidden)
            HStack(spacing: 0) {
                Text(facts).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2)
                Spacer(minLength: Space.s2)
                button("pen", "Bearbeiten", action: onEdit)
                button(card.suspended ? "play" : "pause", card.suspended ? "Wieder lernen" : "Aussetzen") {
                    cards.run { try store.core.setCardSuspended(id: card.id, suspended: !card.suspended) }
                }
                button("trash", "In den Papierkorb") { cards.run { try store.core.trashCard(id: card.id) } }
            }
            .padding(.leading, Space.s6)
            .padding(.trailing, Space.s2)
            .padding(.bottom, Space.s2)
        }
    }

    private var facts: String {
        if card.reps == 0 { return "Noch nie gelernt" }
        var parts = ["\(card.reps)-mal gelernt"]
        if let srs, srs.lapses > 0 { parts.append("\(srs.lapses)-mal vergessen") }
        if let srs, card.stage == .review {
            let days = max(1, Int(srs.stability.rounded()))
            parts.append("Abstand \(days) " + (days == 1 ? "Tag" : "Tage"))
        }
        return parts.joined(separator: ", ")
    }

    private func button(_ icon: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Icon(icon, size: 17).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
        }
        .pressable()
        .accessibilityLabel(label)
    }
}
