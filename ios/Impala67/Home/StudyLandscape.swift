import SwiftUI

/// 8-Wochen-Landschaft (`.hv-land`): ein Hügel je Tag, der gewählte Zeitraum in Akzentfarbe, das Impala steht auf
/// dem letzten gewählten Tag. Antippen wählt einen Tag, Wischen läuft über die Tage und zeigt ihre Zeit.
struct StudyLandscape: View {
    let land: [StudyLandDay]
    let from: Int
    let to: Int
    /// Satz darüber, solange nichts berührt wird.
    let hint: String
    let onChoose: (Int) -> Void
    @State private var pointed: Int?
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion

    private static let hills: CGFloat = 130, axis: CGFloat = 28, edge: CGFloat = 0.035
    private static let last = StudyTime.last

    /// Waagerechte Lage eines Tages als Anteil der Breite.
    private static func x(_ day: Int) -> CGFloat { edge + CGFloat(day) * (1 - 2 * edge) / CGFloat(last) }

    private static func day(at x: CGFloat, _ width: CGFloat) -> Int {
        min(max(Int(((x / max(width, 1) - edge) / (1 - 2 * edge) * CGFloat(last)).rounded()), 0), last)
    }

    var body: some View {
        if land.count == StudyTime.days {
            VStack(alignment: .leading, spacing: 0) {
                Text(pointed.map(text) ?? hint)
                    .font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
                    .frame(minHeight: 20).padding(.horizontal, 26)
                GeometryReader { geo in strip(geo.size.width) }
                    .frame(height: Self.hills + Self.axis)
                    .clipped()
            }
        }
    }

    private func text(_ day: Int) -> String {
        "\(land[day].name): " + (land[day].minutes >= 1 ? HomeFormat.dur(land[day].minutes) : "nichts gelernt")
    }

    private func strip(_ width: CGFloat) -> some View {
        let at = pointed ?? to
        return ZStack(alignment: .topLeading) {
            Image("lz-tier").resizable().scaledToFit().frame(width: 40, height: 36.7)
                .position(x: Self.x(at) * width, y: Self.hills * (1 - CGFloat(land[at].height) / 100) - 18.3 + 7)
                .animation(systemReduceMotion || AppMotion.isReduced ? nil : .easeOut(duration: 0.28), value: at)
            Canvas { ctx, size in paint(ctx, size) }
        }
        .contentShape(Rectangle())
        .gesture(SpatialTapGesture().onEnded { onChoose(Self.day(at: $0.location.x, width)) })
        .gesture(HorizontalPan(onMove: { pointed = Self.day(at: $0, width) }, onEnd: { x, cancelled in
            pointed = nil
            if !cancelled { onChoose(Self.day(at: x, width)) }
        }))
        .accessibilityElement()
        .accessibilityLabel("Letzte 8 Wochen")
        .accessibilityValue(text(to))
        .accessibilityAdjustableAction { direction in
            let by = from != to ? 0 : direction == .increment ? 1 : -1
            onChoose(min(max(to + by, 0), Self.last))
        }
    }

    private func paint(_ ctx: GraphicsContext, _ size: CGSize) {
        let path = Self.curve(land, size.width)
        ctx.fill(path, with: .color(Impala.surfaceActive))
        let half = (Self.x(1) - Self.x(0)) / 2
        let left = from == 0 ? 0 : Self.x(from) - half, right = to == Self.last ? 1 : Self.x(to) + half
        var chosen = ctx
        chosen.clip(to: Path(CGRect(x: left * size.width, y: 0, width: (right - left) * size.width, height: Self.hills)))
        // Erst die Kartenfläche: Sonst schienen der graue Hügel und das Tier durch den Akzent.
        chosen.fill(path, with: .color(Impala.panel))
        chosen.fill(path, with: .color(Impala.accent.opacity(0.62)))
        ctx.fill(Path(CGRect(x: 0, y: Self.hills, width: size.width, height: Self.axis)), with: .color(Impala.surfaceActive))
        for (i, day) in land.enumerated() where !day.tick.isEmpty {
            let now = i == Self.last
            let label = Text(day.tick).font(.system(size: 10, weight: now ? .semibold : .regular)).foregroundStyle(now ? Impala.text : Impala.text2)
            ctx.draw(label, at: CGPoint(x: Self.x(i) * size.width, y: Self.hills + Self.axis / 2), anchor: .center)
        }
    }

    /// Weiche Kurve durch alle Tageshöhen, unten geschlossen.
    private static func curve(_ land: [StudyLandDay], _ w: CGFloat) -> Path {
        let y = { (i: Int) in hills * (1 - CGFloat(land[i].height) / 100) }
        var p = Path()
        p.move(to: CGPoint(x: 0, y: y(0)))
        p.addLine(to: CGPoint(x: x(0) * w, y: y(0)))
        for i in 1...last {
            let mid = (x(i - 1) + x(i)) / 2 * w
            p.addCurve(to: CGPoint(x: x(i) * w, y: y(i)), control1: CGPoint(x: mid, y: y(i - 1)), control2: CGPoint(x: mid, y: y(i)))
        }
        p.addLine(to: CGPoint(x: w, y: y(last)))
        p.addLine(to: CGPoint(x: w, y: hills))
        p.addLine(to: CGPoint(x: 0, y: hills))
        p.closeSubpath()
        return p
    }
}
