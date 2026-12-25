import SwiftUI

/// Karteikarten (`.hv-deck`): Wendekarte „Weißt du's noch?“ und darunter, was heute fällig ist.
struct HomeDeck: View {
    let data: HomeData
    let m: HomeMetrics
    let onStudy: () -> Void
    let onCreate: () -> Void

    var body: some View {
        if let recall = data.recall {
            VStack(spacing: 14) {
                RecallCard(recall: recall, windowHeight: m.height, compact: m.compact).id(recall.cardId)
                DueRow(data: data, alone: false, onStudy: onStudy, onCreate: onCreate)
            }
            .frame(width: m.right, height: m.narrow ? 240 : m.top)
        } else {
            DueRow(data: data, alone: true, onStudy: onStudy, onCreate: onCreate)
                .frame(width: m.right)
                .frame(minHeight: m.narrow ? nil : m.top)
        }
    }
}

/// `.hv-flip`: Frage vorn, Antwort hinten; nur zum Aufdecken, der Lernplan bleibt unberührt.
private struct RecallCard: View {
    let recall: HomeRecall
    let windowHeight: CGFloat
    let compact: Bool
    @State private var back = false
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion

    var body: some View {
        Button {
            if systemReduceMotion || AppMotion.isReduced { back.toggle() } else { withAnimation(.easeOut(duration: 0.45)) { back.toggle() } }
        } label: {
            ZStack {
                // Kante der zweiten Karte darunter
                CardFace { Color.clear }.padding(.top, 5)
                FlipCard(angle: back ? 180 : 0) {
                    CardFace {
                        VStack(alignment: .leading, spacing: Space.s2) {
                            small("Weißt du's noch?")
                            Spacer(minLength: 0)
                            text(recall.question, size: min(max(windowHeight * 0.029, 17), 26), lines: 5)
                            Spacer(minLength: 0)
                            small("Zum Umdrehen tippen")
                        }
                        .modifier(FacePadding(compact: compact))
                    }
                } back: {
                    CardFace {
                        VStack(alignment: .leading, spacing: Space.s2) {
                            small("Antwort")
                            text(recall.answer, size: min(max(windowHeight * 0.023, 16), 20), lines: 7)
                            Spacer(minLength: 0)
                        }
                        .modifier(FacePadding(compact: compact))
                    }
                }
                .padding(.bottom, 5)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .sensoryFeedback(.selection, trigger: back)
    }

    private func small(_ s: String) -> some View {
        Text(s).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
    }

    private func text(_ s: String, size: CGFloat, lines: Int) -> some View {
        Text(s).font(Impala.readFont(size: size, weight: .medium)).foregroundStyle(Impala.text)
            .lineSpacing(size * 0.12).lineLimit(lines).multilineTextAlignment(.leading)
    }
}

private struct FacePadding: ViewModifier {
    let compact: Bool

    func body(content: Content) -> some View {
        content
            .padding(.horizontal, compact ? Space.s4 : 24)
            .padding(.vertical, compact ? Space.s3 : 20)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

private struct CardFace<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: Radius.xl, style: .continuous)
        content
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Impala.panel, in: shape)
            .overlay(shape.stroke(Impala.edgeSoft, lineWidth: 1))
    }
}

/// Dreht um die waagerechte Achse und tauscht auf halbem Weg die Seite (`rotateX` in home.css).
private struct FlipCard<Front: View, Back: View>: View, Animatable {
    var angle: Double
    @ViewBuilder let front: Front
    @ViewBuilder let back: Back

    var animatableData: Double {
        get { angle }
        set { angle = newValue }
    }

    var body: some View {
        ZStack {
            if angle < 90 { front } else { back.rotation3DEffect(.degrees(180), axis: (x: 1, y: 0, z: 0)) }
        }
        .rotation3DEffect(.degrees(angle), axis: (x: 1, y: 0, z: 0), perspective: 0.4)
    }
}

/// `.hv-due`: fällige Karten mit „Lernen“, alles gelernt oder noch keine Karten. `alone`: ohne Wendekarte darüber.
private struct DueRow: View {
    let data: HomeData
    let alone: Bool
    let onStudy: () -> Void
    let onCreate: () -> Void

    var body: some View {
        Group {
            if alone {
                VStack(spacing: Space.s1) {
                    label
                    button.padding(.top, Space.s2)
                }
                .padding(.horizontal, 24)
                .padding(.vertical, 20)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                HStack(spacing: Space.s2) {
                    label
                    Spacer(minLength: Space.s1)
                    button
                }
                .padding(.leading, 24)
                .padding(.trailing, 14)
                .padding(.vertical, 12)
                .frame(minHeight: 68)
            }
        }
        .background(tint, in: RoundedRectangle(cornerRadius: Radius.xl, style: .continuous))
    }

    private var tint: Color {
        data.open > 0 ? Impala.activeTint : data.hasCards ? Impala.success.opacity(0.12) : Impala.text.opacity(0.06)
    }

    @ViewBuilder private var label: some View {
        if data.open > 0 {
            big(Deck.cardsText(data.open)).contentTransition(.numericText())
            note("etwa \(data.openMin) Min")
        } else if data.hasCards {
            HStack(spacing: 6) {
                Icon("check", size: 18)
                Text("Alles gelernt").font(.system(size: 21, weight: .semibold)).lineLimit(1)
            }
            .foregroundStyle(Impala.success)
            note("Morgen geht's weiter")
        } else {
            big("Keine Karten")
        }
    }

    @ViewBuilder private var button: some View {
        if data.open > 0 {
            Button(action: onStudy) {
                Text("Lernen").font(.system(size: TextSize.base, weight: .semibold)).lineLimit(1).fixedSize().foregroundStyle(Impala.onAccent)
                    .padding(.horizontal, 22).frame(minHeight: 44)
                    .background(Impala.accent, in: RoundedRectangle(cornerRadius: Radius.md, style: .continuous))
            }
            .pressable()
        } else if !data.hasCards {
            Button(action: onCreate) { TonalLabel("Karten anlegen") }.pressable()
        }
    }

    private func big(_ s: String) -> some View {
        Text(s).font(.system(size: 21, weight: .semibold)).monospacedDigit().foregroundStyle(Impala.text).lineLimit(1).fixedSize()
    }

    private func note(_ s: String) -> some View {
        Text(s).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).lineLimit(2)
    }
}

/// Beschriftung eines getönten Knopfs (`.tonal`).
struct TonalLabel: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.system(size: TextSize.sm, weight: .semibold))
            .foregroundStyle(Impala.text)
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, 14)
            .frame(minHeight: 40)
            .background(Impala.activeTint, in: Capsule())
            .contentShape(Capsule())
    }
}
