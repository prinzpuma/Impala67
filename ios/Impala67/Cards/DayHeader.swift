import SwiftUI

// funktion: lernen.karten-uebersicht
/// Der heutige Tag (`dayHtml` in anki-overview.js), flach auf der Seite: ein Satz und „Lernen“.
struct DayHeader: View {
    let today: CardsToday
    let hasDecks: Bool
    @Environment(ShellModel.self) private var shell
    @AppStorage(AppDensity.key) private var density = AppDensity.standard.rawValue

    var body: some View {
        // Schmal (Split View) rutschen die Knöpfe unter den Satz.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Space.s5) { heading; Spacer(minLength: Space.s4); actions }
            VStack(alignment: .leading, spacing: Space.s4) { heading; actions }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: Space.s1) {
            Text(title).font(.system(size: density == AppDensity.compact.rawValue ? 27 : 34, weight: .bold))
                .foregroundStyle(Impala.text)
            Text(note).font(.system(size: TextSize.md)).foregroundStyle(Impala.text2)
        }
        .monospacedDigit()
    }

    private var title: String {
        switch today.phase {
        case .empty: hasDecks ? "Noch keine Karten" : "Leg deinen ersten Stapel an"
        case .open: Deck.cardsText(Int(today.open)) + " heute"
        case .waiting: "Kurze Pause"
        case .done: "Für heute fertig"
        }
    }

    private var note: String {
        switch today.phase {
        case .empty:
            return hasDecks ? "Schreib die erste Karte oder importiere welche." : "Oder importiere einen aus Anki, TXT oder CSV."
        case .open:
            return Deck.minutesText(today.minutes) + (today.learned > 0 ? ", \(today.learned) schon gelernt" : "")
        case .waiting:
            let cards = today.open == 1 ? "1 Karte kommt" : "\(today.open) Karten kommen"
            return cards + " heute noch einmal" + (today.nextLearnAt.flatMap(Deck.time).map { ", ab \($0) Uhr" } ?? "")
        case .done:
            return Deck.nextDay(today.nextInDays).map { "Weiter geht es \($0)" } ?? "Gerade ist nichts geplant"
        }
    }

    @ViewBuilder private var actions: some View {
        let cards = shell.cards
        switch today.phase {
        case .open:
            StudyButton(deck: nil)
        case .empty:
            HStack(spacing: Space.s2) {
                TintButton(title: "Importieren") { cards.io = .importing }
                TintButton(title: hasDecks ? "Neue Karte" : "Neuer Stapel", strong: true) {
                    if hasDecks { cards.editor = CardEditorTarget(cardId: nil, deck: nil) } else { cards.dialog = .new }
                }
            }
            .frame(minHeight: 44)
        case .waiting, .done:
            EmptyView()
        }
    }
}

/// „Lernen“ mit den weiteren Lernarten hinter dem Pfeil (`.kk-go`).
struct StudyButton: View {
    let deck: String?
    @Environment(ShellModel.self) private var shell

    var body: some View {
        HStack(spacing: 0) {
            Button { shell.openCards(.review(deck: deck)) } label: {
                Text("Lernen")
                    .font(.system(size: TextSize.md, weight: .semibold))
                    .padding(.leading, 22)
                    .padding(.trailing, 10)
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
            }
            .pressable()
            Menu {
                MenuItem("Mit eigenen Worten", icon: "explain", hint: "Erst erklären, dann prüft die KI") {
                    shell.openCards(.review(deck: deck), feynman: true)
                }
            } label: {
                Icon("chevron-down", size: 15).frame(width: 44, height: 44).contentShape(Rectangle())
            }
            .accessibilityLabel("Weitere Lernarten")
        }
        .foregroundStyle(Impala.onAccent)
        .background(Impala.accent, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
        .fixedSize()
    }
}

/// Getönter Knopf (`TintButton` der Android-App, `.primary`/Standard-Knopf der PWA).
struct TintButton: View {
    let title: String
    var strong = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title)
                .font(.system(size: TextSize.sm, weight: .semibold))
                .foregroundStyle(strong ? Impala.onAccent : Impala.accent)
                .padding(.horizontal, 16)
                .frame(minHeight: 44)
                .background(strong ? Impala.accent : Impala.accent.opacity(0.1), in: Capsule())
        }
        .pressable()
    }
}
