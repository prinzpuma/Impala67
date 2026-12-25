import SwiftUI

/// Ergebnis der KI-Prüfung zur Karte `cardId`.
struct FeynmanVerdict: Equatable {
    let cardId: String
    let result: FeynmanResult

    /// Erklärung gegen die Rückseite prüfen lassen (Anfrage und Auswertung im Kern). Wirft bei KI-Fehlern.
    @MainActor
    static func check(chat: ChatModel, card: CardInfo, explanation: String) async throws -> FeynmanVerdict {
        let result = try await chat.background {
            try $0.checkFeynman(front: card.front, back: card.back, explanation: explanation)
        }
        return FeynmanVerdict(cardId: card.id, result: result)
    }
}

/// Erklär-Feld im Feynman-Lernmodus (render-anki.js `.feyn-inline`): tippen oder diktieren, ⌘↩ prüft.
/// „Prüfen & aufdecken“ deckt nach der Prüfung auf; „Ohne Erklärung aufdecken“ direkt (unten in den Aktionen).
struct FeynmanInput: View {
    @Binding var text: String
    let checking: Bool
    let onCheck: () -> Void
    @State private var dictation = Dictation()

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s2) {
            HStack(spacing: Space.s1) {
                Icon("explain", size: 15)
                Text("Erkläre die Antwort in eigenen Worten — so einfach, dass es ein Kind versteht.")
            }
            .font(.system(size: TextSize.sm))
            .foregroundStyle(Impala.text2)
            TextField("Meine Erklärung … (⌘↩ = prüfen)", text: $text, axis: .vertical)
                .lineLimit(4...10)
                .font(.system(size: TextSize.base))
                .padding(Space.s3)
                .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
                .disabled(checking)
                .onKeyPress(.return, phases: .down) { press in
                    guard press.modifiers.contains(.command) else { return .ignored }
                    onCheck()
                    return .handled
                }
            if dictation.listening {
                Text(dictation.partial.isEmpty ? "Ich höre zu …" : dictation.partial)
                    .font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).lineLimit(2)
            }
            HStack(spacing: Space.s2) {
                TintButton(title: dictation.listening ? "Stopp" : "Diktieren") { dictation.toggle() }
                TintButton(title: checking ? "Prüfe …" : "Prüfen & aufdecken", strong: true) { if !checking { onCheck() } }
            }
        }
        .onAppear {
            dictation.onFinal = { said in
                let base = text.trimmingCharacters(in: .whitespaces)
                text = base.isEmpty ? said : base + " " + said
            }
        }
        // Aufgedeckt, weitergeblättert oder verlassen: Das Gesprochene gehört nicht zur nächsten Karte.
        .onDisappear { dictation.cancel() }
        .alert("Diktat", isPresented: Binding(get: { dictation.error != nil }, set: { if !$0 { dictation.error = nil } })) {
            Button("OK", role: .cancel) {}
        } message: { Text(dictation.error ?? "") }
    }
}

/// Rubrik der KI über den Bewertungen (experimente.js `verdictHtml`).
struct FeynmanFeedback: View {
    let verdict: FeynmanResult

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(verdict.hit, id: \.self) { Text("✓ " + $0).foregroundStyle(Impala.success) }
            ForEach(verdict.missing, id: \.self) { Text("! fehlt: " + $0).foregroundStyle(Impala.warn) }
            ForEach(verdict.wrong, id: \.self) { Text("✗ " + $0).foregroundStyle(Impala.danger) }
            if !verdict.comment.isEmpty { Text(verdict.comment).foregroundStyle(Impala.text) }
            Text(verdict.suggestion)
                .fontWeight(.semibold)
                .foregroundStyle(Impala.text)
        }
        .font(.system(size: TextSize.sm))
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(Space.s3)
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
    }
}
