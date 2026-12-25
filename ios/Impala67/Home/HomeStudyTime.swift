import SwiftUI

/// Zugeklappte Lernzeit-Karte (home-lernzeit.js): Mini-Uhr, heutige Zeit, Wochenziel und die stärksten Fächer.
struct StudyTimeTeaser: View {
    let time: StudyTime
    let goalMin: Int
    let m: HomeMetrics
    let onOpen: () -> Void

    var body: some View {
        let small = m.width <= 520
        let gap = min(max(m.width * 0.024, 16), 28)
        Button(action: onOpen) {
            HStack(spacing: gap) {
                MiniDial(sum: time.month, size: small ? 96 : min(m.low - 56, m.width * 0.15))
                VStack(alignment: .leading, spacing: 2) {
                    small12("Lernzeit")
                    Text(HomeFormat.dur(time.todayMin) + " heute")
                        .font(.system(size: min(max(m.width * 0.022, 20), 28), weight: .semibold))
                        .foregroundStyle(Impala.text)
                        .contentTransition(.numericText())
                    WeekGoalText(time: time, goalMin: goalMin)
                    GoalBar(share: time.goalShare(goalMin)).padding(.top, 5)
                    Text("Aufklappen").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.accent).padding(.top, Space.s3)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                if !small, !time.month.subjects.isEmpty {
                    subjects
                        .padding(.leading, gap)
                        .overlay(alignment: .leading) { Impala.edgeSoft.frame(width: 1) }
                        .frame(maxWidth: .infinity)
                }
            }
            .multilineTextAlignment(.leading)
            .padding(.horizontal, 26)
            .padding(.vertical, m.compact ? Space.s3 : 20)
            .frame(maxWidth: .infinity, minHeight: m.narrow ? nil : m.low, maxHeight: .infinity)
            .background(Impala.text.opacity(0.06), in: RoundedRectangle(cornerRadius: Radius.xl, style: .continuous))
            .contentShape(RoundedRectangle(cornerRadius: Radius.xl, style: .continuous))
        }
        .buttonStyle(.plain)
    }

    private var subjects: some View {
        VStack(alignment: .leading, spacing: 7) {
            small12("Letzte 4 Wochen")
            ForEach(Array(time.month.subjects.prefix(4).enumerated()), id: \.offset) { _, s in
                HStack(spacing: 10) {
                    FachSwatch(color: s.color)
                    Text(s.name).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text).lineLimit(1)
                    Spacer(minLength: 0)
                    small12(HomeFormat.dur(s.minutes)).monospacedDigit().fixedSize()
                }
            }
        }
    }

    private func small12(_ s: String) -> some View {
        Text(s).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
    }
}

/// Aufgeklappte Lernzeit-Karte: Zeitraum, Tagesuhr mit Auswertung und die 8-Wochen-Landschaft.
struct StudyTimeCard: View {
    let time: StudyTime
    let goalMin: Int
    let m: HomeMetrics
    let onClose: () -> Void
    let onGoal: () -> Void
    @State private var from = StudyTime.days - StudyTime.month
    @State private var to = StudyTime.last

    /// Länge des Zeitraums, wenn er heute endet und einem der Knöpfe entspricht; sonst (einzelner Tag) 0.
    private var range: Binding<Int> {
        Binding(
            get: { to == StudyTime.last ? to - from + 1 : 0 },
            set: { from = StudyTime.days - $0; to = StudyTime.last }
        )
    }

    var body: some View {
        let sum = studySummary(days: time.days, from: UInt32(from), to: UInt32(to), streak: UInt32(max(0, time.streak)))
        let shape = RoundedRectangle(cornerRadius: Radius.xl, style: .continuous)
        VStack(alignment: .leading, spacing: 0) {
            head.padding(.horizontal, 26).padding(.top, 22)
            HStack(spacing: Space.s4) {
                SettingsSegmented(options: [(1, "Heute"), (7, "7 Tage"), (StudyTime.month, "4 Wochen")], selection: range)
                Spacer(minLength: 0)
                LinkButton("Ziel ändern", action: onGoal)
                    .font(.system(size: TextSize.sm))
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                    .sensoryFeedback(.selection, trigger: goalMin)
            }
            .padding(.horizontal, 26)
            .padding(.top, Space.s4)
            StudyDetail(sum: sum, narrow: m.narrow).id("\(from)-\(to)").padding(.horizontal, 26).padding(.top, 18)
            StudyLandscape(land: time.land, from: from, to: to, hint: sum.hint) { from = $0; to = $0 }.padding(.top, 20)
        }
        .background(Impala.panel)
        .clipShape(shape)
        .overlay(shape.stroke(Impala.edgeSoft, lineWidth: 1))
    }

    private var head: some View {
        Button(action: onClose) {
            VStack(alignment: .leading, spacing: Space.s2) {
                HStack(spacing: 24) {
                    Text("Lernzeit").font(.system(size: 22, weight: .semibold)).foregroundStyle(Impala.text)
                    Spacer(minLength: 0)
                    if !m.narrow { goal.frame(width: 220) }
                    Text("Einklappen").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.accent)
                }
                if m.narrow { goal }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var goal: some View {
        VStack(alignment: .leading, spacing: 5) {
            WeekGoalText(time: time, goalMin: goalMin)
            GoalBar(share: time.goalShare(goalMin))
        }
    }
}

/// Uhr und daneben (schmal: darunter) die Auswertung. Berühren hebt eine Stunde oder ein Fach hervor.
private struct StudyDetail: View {
    let sum: StudySummary
    let narrow: Bool
    @State private var hour: Int?
    @State private var subject: Int?

    var body: some View {
        let layout = narrow ? AnyLayout(VStackLayout(spacing: Space.s4)) : AnyLayout(HStackLayout(spacing: 44))
        layout {
            StudyDial(sum: sum, hour: hour, subject: subject) { hour = $0; subject = nil }
                .frame(maxWidth: narrow ? 320 : 340)
            info.frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(maxWidth: .infinity)
    }

    private var info: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(sum.headline).font(.system(size: 21, weight: .medium)).foregroundStyle(Impala.text)
                .fixedSize(horizontal: false, vertical: true)
            Text("Jeder Strahl ist eine Stunde des Tages. Je länger er ist, desto mehr hast du in dieser Stunde gelernt.")
                .font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2).lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: 380, alignment: .leading)
                .padding(.top, 6)
                .padding(.bottom, Space.s4)
            let longest = max(sum.subjects.first?.minutes ?? 1, 1)
            ForEach(Array(sum.subjects.prefix(5).enumerated()), id: \.offset) { i, s in
                Button {
                    hour = nil
                    subject = subject == i ? nil : i
                } label: {
                    SubjectBar(subject: s, share: s.minutes / longest, dim: subject != nil && subject != i)
                }
                .buttonStyle(.plain)
            }
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 22) { facts }
                VStack(alignment: .leading, spacing: Space.s1) { facts }
            }
            .padding(.top, 14)
        }
    }

    private var facts: some View {
        ForEach(Array(sum.facts.enumerated()), id: \.offset) { _, f in
            (Text(f.value).bold().foregroundStyle(Impala.text) + Text(" " + f.text).foregroundStyle(Impala.text2))
                .font(.system(size: TextSize.xs))
        }
    }
}

private struct SubjectBar: View {
    let subject: StudySubject
    let share: Double
    let dim: Bool

    var body: some View {
        HStack(spacing: 10) {
            FachSwatch(color: subject.color)
            Text(subject.name).foregroundStyle(dim ? Impala.text2 : Impala.text).lineLimit(1).frame(width: 112, alignment: .leading)
            GeometryReader { geo in
                Capsule().fill(Impala.fachColor(subject.color).opacity(dim ? 0.22 : 1))
                    .frame(width: max(3, geo.size.width * min(1, share)), height: 6)
                    .frame(maxHeight: .infinity, alignment: .center)
            }
            Text(HomeFormat.dur(subject.minutes)).foregroundStyle(Impala.text2).monospacedDigit().lineLimit(1).frame(width: 76, alignment: .trailing)
        }
        .font(.system(size: TextSize.sm))
        .frame(height: 32)
        .contentShape(Rectangle())
    }
}

private struct WeekGoalText: View {
    let time: StudyTime
    let goalMin: Int

    var body: some View {
        Text(time.goalShare(goalMin) >= 1
             ? "Wochenziel geschafft: \(HomeFormat.dur(time.weekMin))"
             : "Diese Woche \(HomeFormat.dur(time.weekMin)) von \(HomeFormat.dur(Double(goalMin)))")
            .font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
    }
}

/// `.hv-goalbar`
private struct GoalBar: View {
    let share: Double

    var body: some View {
        GeometryReader { geo in
            ZStack(alignment: .leading) {
                Capsule().fill(Impala.surfaceActive)
                Capsule().fill(Impala.accent).frame(width: geo.size.width * share)
            }
        }
        .frame(height: 5)
        .accessibilityElement()
        .accessibilityLabel("Wochenziel")
        .accessibilityValue("\(Int((share * 100).rounded())) Prozent")
    }
}

private extension StudyTime {
    /// Anteil am Wochenziel in ganzen Prozent, 0 bis 1.
    func goalShare(_ goalMin: Int) -> Double { min(1, (weekMin / Double(max(1, goalMin)) * 100).rounded() / 100) }
}
