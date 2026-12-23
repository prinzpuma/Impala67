import SwiftUI

// funktion: lernen.karten-wiederholen
/// „Lernen“ mit den weiteren Lernarten hinter dem Pfeil (`studyButton` in anki-overview.js). Ist nichts mehr
/// offen, steht dort „Noch 10“ (`more` Karten warten über der Tagesportion) oder nur „Üben“.
struct StudyButton: View {
    let deck: String?
    let open: Bool
    let learned: Int
    let total: Int
    let more: Int
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell

    var body: some View {
        if total > 0 {
            HStack(spacing: 0) {
                if open || more > 0 {
                    Button(action: start) {
                        Text(open ? "Lernen" : Deck.moreText(more))
                            .font(.system(size: TextSize.md, weight: .semibold))
                            .padding(.leading, 22)
                            .padding(.trailing, 10)
                            .frame(minHeight: 44)
                            .contentShape(Rectangle())
                    }
                    .pressable()
                }
                Menu { kinds } label: {
                    HStack(spacing: Space.s2) {
                        if !open && more == 0 { Text("Üben").font(.system(size: TextSize.md, weight: .semibold)) }
                        Icon("chevron-down", size: 15)
                    }
                    .padding(.horizontal, open || more > 0 ? 14 : 20)
                    .frame(minWidth: 44, minHeight: 44)
                    .contentShape(Rectangle())
                }
                .accessibilityLabel("Weitere Lernarten")
            }
            .foregroundStyle(open ? Impala.onAccent : Impala.text)
            .background(open ? Impala.accent : Impala.text.opacity(0.09), in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
            .fixedSize()
        }
    }

    @ViewBuilder private var kinds: some View {
        if open {
            MenuItem("Mit eigenen Worten", icon: "explain", hint: "Erst erklären, dann prüft die KI") {
                shell.openCards(.review(deck: deck), feynman: true)
            }
        }
        if learned > 0 {
            MenuItem("Heute Gelerntes", icon: "rotate", hint: Deck.cardsText(learned) + " noch einmal") {
                shell.openCards(.review(deck: deck, practice: .learnedToday))
            }
        }
        MenuItem("Alle Karten", icon: "cards", hint: Deck.cardsText(total) + ", egal wann sie dran sind") {
            shell.openCards(.review(deck: deck, practice: .all))
        }
    }

    private func start() {
        if !open { shell.cards.run { try store.core.studyMore(deck: deck, utcOffsetMinutes: Deck.utcOffset) } }
        shell.openCards(.review(deck: deck))
    }
}
