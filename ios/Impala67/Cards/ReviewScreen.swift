import SwiftUI

/// Lernmodus (web/anki-study.js): eine große ruhige Karte → „Antwort zeigen“ → Antwort und die vier
/// Bewertungen mit den Intervallen des Kerns. Tastatur wie shortcuts.js: ␣ Antwort/Gut, 1–4 bewerten,
/// ⌘Z letzte Bewertung zurück.
struct ReviewScreen: View {
    let deck: String?
    @Environment(ImpalaStore.self) private var store
    @State private var model: ReviewModel?

    var body: some View {
        Group {
            if let model { ReviewBody(model: model) } else { Color.clear }
        }
        .onAppear { if model == nil { model = ReviewModel(core: store.core, deck: deck) } }
        // Lernzeit wie lernzeit.js (Kategorie `cards`, Quelle: Stapel).
        .learningTime(LearnContext(category: "cards", sourceId: deck))
        // Fremde oder eigene Änderungen (Bearbeiten, Sync): neu lesen, angezeigte Karte bleibt liegen.
        // Das Lesen läuft im Hintergrund, höchstens alle 300 ms.
        .onChange(of: store.cardsRevision) { model?.cardsChanged() }
    }
}

private struct ReviewBody: View {
    @Bindable var model: ReviewModel
    @Environment(ShellModel.self) private var shell
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion
    private var reduceMotion: Bool { systemReduceMotion || AppMotion.isReduced }

    var body: some View {
        VStack(spacing: 0) {
            ReviewHeader(model: model) { exit() }
            if let card = model.card {
                StudySheet(card: card, model: model)
                    .id(card.id)
                    // Nächste Karte schiebt herein, die bewertete gleitet hinaus.
                    .transition(reduceMotion ? .opacity : .asymmetric(
                        insertion: .move(edge: .trailing).combined(with: .opacity),
                        removal: .move(edge: .leading).combined(with: .opacity)))
                    .frame(maxWidth: 760)
                    .padding(.horizontal, Space.s4)
                    .padding(.vertical, Space.s2)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                actions
            } else if let q = model.queue {
                ReviewDone(queue: q, onRecheck: { withAnimation(.smooth) { model.refresh(unpin: true) } }, onExit: exit)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .transition(.opacity.combined(with: .scale(scale: 0.96)))
            } else {
                Spacer()
            }
        }
        .background(Impala.panel)
        .animation(.smooth(duration: 0.3), value: model.card?.id)
        .sensoryFeedback(.impact(weight: .light), trigger: model.showBack) { _, now in now }
        .sensoryFeedback(trigger: model.graded) { _, _ in
            model.lastGrade == 1 ? SensoryFeedback.warning : SensoryFeedback.impact(flexibility: .solid, intensity: 0.7)
        }
        .alert("Das hat nicht geklappt", isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: { Text(model.error ?? "") }
    }

    private func flip() {
        withAnimation(reduceMotion ? .easeInOut(duration: 0.2) : .smooth(duration: 0.3)) { model.flip() }
    }

    /// „Antwort zeigen“ bzw. die vier Bewertungen.
    private var actions: some View {
        HStack(spacing: Space.s2) {
            if model.showBack {
                ForEach(Grade.all) { g in
                    GradeButton(grade: g, interval: model.preview.indices.contains(g.value - 1) ? model.preview[g.value - 1] : "") {
                        withAnimation(.smooth(duration: 0.3)) { model.grade(g.value) }
                    }
                    .disabled(model.loading)
                }
            } else {
                Button(action: flip) {
                    Text(shell.cards.feynman ? "Ohne Erklärung aufdecken" : "Antwort zeigen")
                        .font(.system(size: TextSize.md, weight: .semibold))
                        .foregroundStyle(Impala.onAccent)
                        .frame(maxWidth: .infinity, minHeight: 58)
                        .background(Impala.accent, in: RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
                }
                .pressable()
                .keyboardShortcut(shell.cards.feynman ? nil : KeyboardShortcut(.space, modifiers: []))
                .background {
                    if !shell.cards.feynman {
                        Button("", action: flip).keyboardShortcut(.return, modifiers: []).hidden()
                    }
                }
            }
        }
        .frame(maxWidth: 760)
        .padding(.horizontal, Space.s4)
        .padding(.bottom, Space.s4)
    }

    private func exit() { withAnimation(.smooth) { shell.cards.back() } }
}

/// Die große Karte: Frage mittig; nach dem Aufdecken darunter die Antwort. Nur die Karte scrollt.
private struct StudySheet: View {
    let card: CardInfo
    @Bindable var model: ReviewModel
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell

    var body: some View {
        GeometryReader { geo in
            ScrollView {
                VStack(alignment: .leading, spacing: Space.s6) {
                    MarkdownView(card.front, core: store.core)
                    if model.showBack {
                        Divider().overlay(Impala.edgeSoft)
                        MarkdownView(card.back, core: store.core)
                            .transition(.opacity.combined(with: .offset(y: 16)))
                    }
                    if shell.cards.feynman, !model.showBack {
                        FeynmanInput(text: $model.feynText, checking: model.checking) {
                            withAnimation(.smooth) { model.checkFeynman(chat: shell.chat) }
                        }
                    }
                    if model.showBack, let v = model.verdict, v.cardId == card.id {
                        FeynmanFeedback(verdict: v)
                    }
                }
                .padding(.horizontal, geo.size.width < 560 ? Space.s6 : 44)
                .padding(.vertical, 36)
                .frame(maxWidth: .infinity, minHeight: geo.size.height, alignment: model.showBack ? .top : .center)
            }
            .scrollIndicators(.hidden)
        }
        .background(Impala.text.opacity(0.05), in: RoundedRectangle(cornerRadius: 24, style: .continuous))
    }
}

/// Kopf (`.study-top`): zurück, Lernart, „noch N“, Rückgängig, Bearbeiten und Menü.
private struct ReviewHeader: View {
    let model: ReviewModel
    let onExit: () -> Void
    @Environment(ShellModel.self) private var shell

    var body: some View {
        let card = model.card
        HStack(spacing: 2) {
            Button(action: onExit) {
                HStack(spacing: 4) {
                    Icon("chevron-left", size: 16)
                    Text((model.deck.map(Deck.label) ?? "Alle Stapel") + (shell.cards.feynman ? " · Mit eigenen Worten" : ""))
                        .font(.system(size: TextSize.sm, weight: .semibold))
                        .lineLimit(1)
                }
                .foregroundStyle(Impala.text)
                .frame(minHeight: 44)
                .contentShape(Rectangle())
            }
            .pressable()
            .accessibilityLabel("Lernen beenden")
            Spacer(minLength: Space.s2)
            if card?.leech == true {
                Text("oft vergessen").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.danger)
            }
            if card != nil {
                Text("noch \(model.remaining)")
                    .font(.system(size: TextSize.sm))
                    .monospacedDigit()
                    .foregroundStyle(Impala.text2)
                    .padding(.horizontal, Space.s2)
            }
            Button { withAnimation(.smooth(duration: 0.3)) { model.undo() } } label: {
                Icon("undo", size: 17)
                    .foregroundStyle(Impala.text2.opacity(model.canUndo ? 1 : 0.35))
                    .frame(width: 44, height: 44)
            }
            .pressable()
            .disabled(!model.canUndo || model.loading)
            .keyboardShortcut("z", modifiers: .command)
            .accessibilityLabel("Letzte Bewertung rückgängig machen")
            if let card {
                Button { shell.cards.editor = CardEditorTarget(cardId: card.id, deck: card.deck) } label: {
                    Icon("pen", size: 17).foregroundStyle(Impala.text2).frame(width: 44, height: 44)
                }
                .pressable()
                .accessibilityLabel("Karte bearbeiten")
                Menu {
                    MenuItem("Karte aussetzen", icon: "pause", hint: "Kommt erst wieder, wenn du es willst") {
                        withAnimation(.smooth) { model.suspend() }
                    }
                    MenuItem("Lernoptionen", icon: "sliders", hint: "Karten pro Tag, oft Vergessenes") {
                        shell.cards.options = DeckOptionsTarget(deck: model.deck ?? card.deck)
                    }
                } label: {
                    Icon("dots", size: 17).foregroundStyle(Impala.text2).frame(width: 44, height: 44).contentShape(Rectangle())
                }
                .accessibilityLabel("Mehr")
            }
        }
        .padding(.horizontal, Space.s3)
    }
}

/// Bewertung: neutral, nur „Gut“ (Leertaste) trägt die Akzentfarbe.
private struct Grade: Identifiable {
    let value: Int
    let label: String
    var id: Int { value }

    static let all = [
        Grade(value: 1, label: "Nochmal"),
        Grade(value: 2, label: "Schwer"),
        Grade(value: 3, label: "Gut"),
        Grade(value: 4, label: "Einfach"),
    ]
}

private struct GradeButton: View {
    let grade: Grade
    let interval: String
    let action: () -> Void

    var body: some View {
        let good = grade.value == 3
        Button(action: action) {
            VStack(spacing: 1) {
                Text(grade.label).font(.system(size: TextSize.md, weight: .semibold))
                    .foregroundStyle(good ? Impala.onAccent : Impala.text)
                Text(interval).font(.system(size: TextSize.sm)).monospacedDigit()
                    .foregroundStyle(good ? Impala.onAccent.opacity(0.85) : Impala.text2)
            }
            .lineLimit(1)
            .frame(maxWidth: .infinity, minHeight: 58)
            .background(good ? Impala.accent : Impala.text.opacity(0.09),
                        in: RoundedRectangle(cornerRadius: Radius.lg, style: .continuous))
        }
        .pressable()
        .keyboardShortcut(KeyEquivalent(Character("\(grade.value)")), modifiers: [])
        .background {
            // ␣ oder ⏎ = Gut (wie in der PWA).
            if good {
                Button("", action: action).keyboardShortcut(.space, modifiers: []).hidden()
                Button("", action: action).keyboardShortcut(.return, modifiers: []).hidden()
            }
        }
        .accessibilityLabel("\(grade.label), \(interval)")
    }
}

/// Ende der Sitzung: „Gratulation!“, „Geschafft!“ (später heute noch Lernschritte) oder nichts fällig.
private struct ReviewDone: View {
    let queue: StudyQueue
    let onRecheck: () -> Void
    let onExit: () -> Void

    var body: some View {
        let waiting = queue.finishedForNow && !queue.done
        VStack(spacing: Space.s3) {
            Icon("party", size: 40)
                .foregroundStyle(queue.done ? Impala.success : Impala.accent)
            Text(title).font(.system(size: 26, weight: .bold, design: .rounded)).foregroundStyle(Impala.text)
            ForEach(lines, id: \.self) {
                Text($0).font(.system(size: TextSize.base)).foregroundStyle(Impala.text2).multilineTextAlignment(.center)
            }
            HStack(spacing: Space.s2) {
                if waiting { TintButton(title: "Weiter, wenn fällig", strong: true, action: onRecheck) }
                TintButton(title: "Zu den Stapeln", strong: !waiting, action: onExit)
            }
            .padding(.top, Space.s2)
        }
        .frame(maxWidth: 460)
        .padding(Space.s6)
    }

    private var title: String {
        queue.done ? "Für heute fertig" : queue.finishedForNow ? "Kurze Pause" : "Keine Karten fällig"
    }

    private var lines: [String] {
        if queue.done { return ["Du hast diesen Stapel für heute fertig — keine fälligen Karten und keine offenen Lernschritte mehr."] }
        if queue.finishedForNow {
            let at = queue.nextLearnAt.flatMap(Deck.time)
            return ["Du hast diesen Stapel für den Moment fertig gelernt.",
                    at.map { "Die nächste Lernkarte ist ab \($0) Uhr wieder dran." } ?? "Lernkarten sind später heute wieder dran."]
        }
        return ["Für diesen Stapel gibt es gerade keine weiteren fälligen Karten zum Lernen."]
    }
}
