import SwiftUI

extension GraphKind {
    var label: String {
        switch self {
        case .fragile: "Auffrischen"
        case .building: "Im Aufbau"
        case .mastered: "Gelernt"
        case .discover: "Noch nicht gelernt"
        case .gap: "Lernlücke"
        case .note: "Notiz"
        case .heft: "Heft"
        }
    }

    /// Reihenfolge in Listen: was als Nächstes dran ist, steht oben.
    var rank: Int {
        switch self {
        case .fragile: 0
        case .discover: 1
        case .building: 2
        case .gap: 3
        case .mastered: 4
        case .note, .heft: 5
        }
    }
}

func graphPercent(_ value: Float) -> String { "\(Int((value * 100).rounded()))%" }

/// Zeichen für den Lernstand, wie auf der Karte (`.graph-mark` der PWA).
struct GraphMark: View {
    let kind: GraphKind

    var body: some View {
        let tone = Impala.tone(kind)
        ZStack {
            switch kind {
            case .mastered, .note: Circle().fill(tone)
            case .heft: RoundedRectangle(cornerRadius: 3).fill(tone).frame(width: 11)
            case .gap: Circle().strokeBorder(tone, style: StrokeStyle(lineWidth: 2, dash: [4, 3]))
            case .discover: Circle().strokeBorder(tone.opacity(0.55), lineWidth: 2.5)
            case .fragile:
                Circle().strokeBorder(tone, lineWidth: 2.5)
                Circle().fill(tone).frame(width: 5, height: 5)
            case .building:
                Circle().strokeBorder(tone.opacity(0.3), lineWidth: 2.5)
                Circle().inset(by: 1.25).trim(from: 0, to: 0.5).stroke(tone, lineWidth: 2.5).rotationEffect(.degrees(-90))
            }
        }
        .frame(width: 14, height: 14)
        .accessibilityHidden(true)
    }
}

private struct GraphRow<Mark: View>: View {
    let title: String
    let note: String?
    let action: () -> Void
    @ViewBuilder let mark: Mark

    var body: some View {
        Button(action: action) {
            HStack(spacing: Space.s2) {
                mark
                Text(title).font(.system(size: TextSize.sm)).lineLimit(1)
                Spacer(minLength: 0)
                if let note { Text(note).font(.system(size: TextSize.xs)).monospacedDigit().foregroundStyle(Impala.text2) }
            }
            .padding(.horizontal, Space.s2)
            .frame(minHeight: AppDensity.current.isCompact ? 40 : 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .hoverEffect(.highlight)
    }
}

struct GraphNodeRow: View {
    let node: GraphNode
    let onPick: (GraphModel.Picked) -> Void

    var body: some View {
        GraphRow(title: node.title, note: node.due > 0 ? "\(node.due) fällig" : nil, action: { onPick(.node(node.id)) }) { GraphMark(kind: node.kind) }
    }
}

/// Fach, Thema oder Ordner; mit `island` steht davor eine kleine Insel in der Fachfarbe.
struct GraphRegionRow: View {
    let region: GraphRegion
    let mode: GraphModel.Mode
    let island: Bool
    let onPick: (GraphModel.Picked) -> Void

    var body: some View {
        GraphRow(title: region.name, note: mode == .topics ? graphPercent(region.value) : "\(region.count)", action: { onPick(.region(region.id)) }) {
            if island { Ellipse().fill(Impala.fach[Int(region.color)]).frame(width: 14, height: 10) }
        }
    }
}
