import SwiftUI

/// Ende (`restHtml` in anki-study.js): Runde geschafft, kurze Pause oder für heute fertig samt „Noch 10“.
struct ReviewDone: View {
    let queue: StudyQueue
    let model: ReviewModel
    let onExit: () -> Void

    var body: some View {
        let round = model.practice != nil
        let waiting = !round && queue.finishedForNow && !queue.done
        VStack(spacing: Space.s3) {
            Icon(waiting ? "clock" : "check", size: 40).foregroundStyle(Impala.accent)
            Text(round ? "Runde geschafft" : waiting ? "Kurze Pause" : "Für heute fertig")
                .font(.system(size: 26, weight: .bold)).foregroundStyle(Impala.text)
            Text(text(round: round, waiting: waiting))
                .font(.system(size: TextSize.base)).foregroundStyle(Impala.text2).multilineTextAlignment(.center)
            // Schmal untereinander statt abgeschnitten.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: Space.s2) { actions(round: round, waiting: waiting) }
                VStack(spacing: Space.s2) { actions(round: round, waiting: waiting) }
            }
            .padding(.top, Space.s2)
        }
        .frame(maxWidth: 620)
        .padding(Space.s6)
    }

    @ViewBuilder private func actions(round: Bool, waiting: Bool) -> some View {
        if waiting {
            TintButton(title: "Weiter, wenn fällig", strong: true) { withAnimation(.smooth) { model.refresh(unpin: true) } }
            TintButton(title: "Zu den Stapeln", action: onExit)
        } else {
            let more = round ? 0 : Int(queue.heldBack)
            if more > 0 { TintButton(title: Deck.moreText(more)) { withAnimation(.smooth) { model.more() } } }
            TintButton(title: "Zu den Stapeln", strong: true, action: onExit)
            if round || model.learned > 0 {
                TintButton(title: "Heute Gelerntes wiederholen") { withAnimation(.smooth) { model.startRound(.learnedToday) } }
            }
            if !round && more == 0 {
                TintButton(title: "Alle Karten üben") { withAnimation(.smooth) { model.startRound(.all) } }
            }
        }
    }

    private func text(round: Bool, waiting: Bool) -> String {
        if round { return "Du hast alle Karten dieser Runde gesehen." }
        if waiting {
            let at = queue.nextLearnAt.flatMap(Deck.time).map { ", die nächste um \($0) Uhr." } ?? "."
            return (queue.learn == 1 ? "1 Karte kommt" : "\(queue.learn) Karten kommen") + " heute noch einmal" + at
        }
        return (model.learned > 0 ? Deck.cardsText(model.learned) + " gelernt. " : "")
            + (Deck.nextDay(model.nextInDays).map { "Die nächsten kommen \($0)." } ?? "Gerade ist nichts weiter geplant.")
    }
}
