import SwiftUI

/// Maße aus home-lernzeit.js: Ring von `inner` bis `outer` um die Mitte, 24 Strahlen ab 0 Uhr oben.
private enum Dial {
    static let inner: CGFloat = 50, outer: CGFloat = 122
    static let size = CGSize(width: 320, height: 296)
    static let mini: CGFloat = 252

    /// Strahlen um den Nullpunkt zeichnen; `dim` blendet nicht gewählte Stunden oder Fächer ab.
    static func rays(_ ctx: GraphicsContext, _ sum: StudySummary, track: Color, dim: (_ hour: Int, _ subject: Int?) -> Bool) {
        for (h, hour) in sum.hours.enumerated() {
            fill(ctx, wedge(inner, outer, h), track, dim(h, nil))
            for part in hour.parts {
                let s = Int(part.subject)
                guard let subject = sum.subjects[safe: s] else { continue }
                let r = { (x: Double) in inner + CGFloat(x) * (outer - inner) }
                fill(ctx, wedge(r(part.inner), r(part.outer), h), Impala.fachColor(subject.color), dim(h, s))
            }
        }
    }

    private static func fill(_ ctx: GraphicsContext, _ path: Path, _ color: Color, _ dimmed: Bool) {
        ctx.fill(path, with: .color(dimmed ? color.opacity(0.22) : color))
    }

    /// Ringstück einer Stunde mit etwas Luft zu den Nachbarn.
    private static func wedge(_ r0: CGFloat, _ r1: CGFloat, _ hour: Int) -> Path {
        let a = Angle.degrees((Double(hour) + 0.09) * 15 - 90), b = Angle.degrees((Double(hour) + 0.91) * 15 - 90)
        var p = Path()
        p.addArc(center: .zero, radius: r0, startAngle: a, endAngle: b, clockwise: false)
        p.addArc(center: .zero, radius: r1, startAngle: b, endAngle: a, clockwise: true)
        p.closeSubpath()
        return p
    }

    /// Stunde unter dem Finger, `p` ab der Mitte; außerhalb des Rings `nil`.
    static func hour(at p: CGPoint) -> Int? {
        guard (inner - 6...outer + 14).contains(hypot(p.x, p.y)) else { return nil }
        let turn = (atan2(p.y, p.x) + .pi / 2) / (2 * .pi)
        return min(Int((turn + 1).truncatingRemainder(dividingBy: 1) * 24), 23)
    }
}

/// Mini-Uhr der zugeklappten Lernzeit-Karte (`.hv-mini-dial`).
struct MiniDial: View {
    let sum: StudySummary
    let size: CGFloat

    var body: some View {
        Canvas { ctx, area in
            ctx.translateBy(x: area.width / 2, y: area.height / 2)
            ctx.scaleBy(x: area.width / Dial.mini, y: area.width / Dial.mini)
            Dial.rays(ctx, sum, track: Impala.surfaceActive) { _, _ in false }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// Tagesuhr (`.hv-dial`): 24 Strahlen = Stunden, Farben = Fächer. Antippen einer Stunde zeigt ihre Zeit in der
/// Mitte und blendet die übrigen ab; `subject` hebt ein Fach hervor.
// funktion: lernen.tagesuhr
struct StudyDial: View {
    let sum: StudySummary
    let hour: Int?
    let subject: Int?
    let onHour: (Int?) -> Void

    private static let hourLabels: [(hour: Int, x: CGFloat, y: CGFloat)] = [(0, 0, -132), (6, 143, 4), (12, 0, 142), (18, -143, 4)]

    var body: some View {
        GeometryReader { geo in
            let k = geo.size.width / Dial.size.width
            Canvas { ctx, area in
                ctx.translateBy(x: area.width / 2, y: area.height / 2)
                ctx.scaleBy(x: k, y: k)
                Dial.rays(ctx, sum, track: Impala.surface) { h, s in
                    (hour != nil && h != hour) || (subject != nil && s != nil && s != subject)
                }
                for l in Self.hourLabels { draw(ctx, "\(l.hour) Uhr", 12, .regular, Impala.text2, x: l.x, baseline: l.y) }
                let minutes = hour.flatMap { sum.hours[safe: $0]?.minutes } ?? sum.total
                draw(ctx, HomeFormat.dur(minutes), 21, .semibold, Impala.text, x: 0, baseline: 3)
                draw(ctx, hour.map { "\($0) bis \($0 + 1) Uhr" } ?? "gelernt", 12, .regular, Impala.text2, x: 0, baseline: 20)
            }
            .contentShape(Rectangle())
            .gesture(SpatialTapGesture().onEnded { tap in
                let hit = Dial.hour(at: CGPoint(x: (tap.location.x - geo.size.width / 2) / k, y: (tap.location.y - geo.size.height / 2) / k))
                onHour(hit == hour ? nil : hit)
            })
        }
        .aspectRatio(Dial.size.width / Dial.size.height, contentMode: .fit)
        .accessibilityElement()
        .accessibilityLabel(sum.headline)
    }

    /// Text um `x` zentriert auf der Grundlinie (wie `text-anchor: middle` im SVG).
    private func draw(_ ctx: GraphicsContext, _ s: String, _ size: CGFloat, _ weight: Font.Weight, _ color: Color, x: CGFloat, baseline: CGFloat) {
        let text = ctx.resolve(Text(s).font(.system(size: size, weight: weight)).foregroundStyle(color))
        let area = text.measure(in: CGSize(width: 320, height: 100))
        ctx.draw(text, at: CGPoint(x: x, y: baseline - text.firstBaseline(in: area)), anchor: .top)
    }
}
