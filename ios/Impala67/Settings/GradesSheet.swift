import Foundation
import SwiftUI
import UIKit

/// Farben und Datumstexte der Schulnoten-Ansicht; Schnitt und Beschriftung kommen aus dem Kern (`gradeOverview`).
// funktion: lernen.schulnoten
enum GradeFormat {
    private static let germanLocale = Locale(identifier: "de_DE")
    private static let posixLocale = Locale(identifier: "en_US_POSIX")

    /// Ortsdatum als `JJJJ-MM-TT` für `addGrade(date:)`.
    static func isoDay(_ date: Date) -> String {
        let f = DateFormatter()
        f.locale = posixLocale
        f.calendar = Calendar(identifier: .gregorian)
        f.timeZone = TimeZone.current
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: date)
    }

    /// Heutiges Datum als `TT.MM.JJJJ` für `exportGradesMarkdown(todayLabel:)`.
    static func todayLabel(_ date: Date) -> String {
        let f = DateFormatter()
        f.locale = germanLocale
        f.calendar = Calendar(identifier: .gregorian)
        f.timeZone = TimeZone.current
        f.dateFormat = "dd.MM.yyyy"
        return f.string(from: date)
    }

    /// Farb-Stufe 1..5 passend zu `.grade-t1` … `.grade-t5` in `web/css/lernen.css`.
    static func tierColor(_ tier: UInt8) -> Color {
        switch tier {
        case 1:
            return Impala.success
        case 2:
            return Color(uiColor: UIColor { traits in
                traits.userInterfaceStyle == .dark ? UIColor(hex: 0x4FBEA3) : UIColor(hex: 0x30736B)
            })
        case 3:
            return Impala.warn
        case 4:
            return Color(uiColor: UIColor { traits in
                traits.userInterfaceStyle == .dark ? UIColor(hex: 0xEC9261) : UIColor(hex: 0xBD5523)
            })
        default:
            return Impala.danger
        }
    }
}

/// Schulnoten-Übersicht mit gewichtetem Schnitt, Eingabeformular, Löschen und Markdown-Export.
// funktion: lernen.schulnoten
struct GradesSheet: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss

    @State private var overview: GradeOverview?

    @State private var subject = ""
    @State private var gradeText = ""
    @State private var weightText = "1"
    @State private var date = Date()
    @State private var comment = ""
    @State private var formError: String?
    @State private var formStatus: String?
    @State private var saving = false

    @State private var copied = false
    @State private var copyResetTask: Task<Void, Never>?

    private var groups: [SubjectGrades] { overview?.subjects ?? [] }

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider().overlay(Impala.edgeSoft)

            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    summaryCard
                    newGradeCard

                    if groups.isEmpty {
                        emptyState
                    } else {
                        ForEach(groups, id: \.subject) { group in
                            subjectCard(group)
                        }
                    }
                }
                .frame(maxWidth: 720, alignment: .leading)
                .padding(.horizontal, Space.s6)
                .padding(.vertical, Space.s5)
                .frame(maxWidth: .infinity)
            }
        }
        .background(Impala.panel)
        .task(id: store.revision) {
            await reload()
        }
        .onDisappear {
            copyResetTask?.cancel()
        }
    }

    // MARK: - Kopfbereich

    private var header: some View {
        HStack(spacing: Space.s3) {
            Icon("graduation", size: 20)
                .foregroundStyle(Impala.accent)

            Text("Schulnoten")
                .font(.system(size: TextSize.lg, weight: .semibold))
                .foregroundStyle(Impala.text)

            Spacer(minLength: Space.s2)

            Button {
                copyMarkdown()
            } label: {
                HStack(spacing: 5) {
                    Icon(copied ? "check" : "copy", size: 13)
                    Text(copied ? "Kopiert" : "Als Markdown kopieren")
                }
            }
            .settingsButton(copied ? .primary : .secondary)

            Button("Schließen") {
                dismiss()
            }
            .settingsButton(.secondary)
        }
        .padding(.horizontal, Space.s5)
        .padding(.vertical, Space.s4)
        .background(Impala.panel)
    }

    // MARK: - Gesamtschnitt & Fächer-Chips

    private var summaryCard: some View {
        SettingsCardGroup(title: "Übersicht") {
            VStack(alignment: .leading, spacing: Space.s3) {
                HStack(alignment: .center, spacing: Space.s4) {
                    if let avg = overview?.average {
                        averageBadge(avg, size: 24, horizontalPadding: 14, verticalPadding: 8)
                    } else {
                        Text("–")
                            .font(.system(size: 24, weight: .bold).monospacedDigit())
                            .foregroundStyle(Impala.text2)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.sm))
                            .overlay(
                                RoundedRectangle(cornerRadius: Radius.sm)
                                    .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                            )
                    }

                    VStack(alignment: .leading, spacing: 2) {
                        Text("Gesamtschnitt")
                            .font(.system(size: TextSize.base, weight: .semibold))
                            .foregroundStyle(Impala.text)
                        Text(overview?.count ?? "")
                            .font(.system(size: TextSize.sm))
                            .foregroundStyle(Impala.text2)
                    }

                    Spacer(minLength: 0)
                }

                if !groups.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: Space.s2) {
                            ForEach(groups, id: \.subject) { group in
                                HStack(spacing: 6) {
                                    Text(group.subject)
                                        .font(.system(size: TextSize.xs, weight: .medium))
                                        .foregroundStyle(Impala.text)
                                    if let avg = group.average {
                                        Text("Ø \(avg.text)")
                                            .font(.system(size: TextSize.xs, weight: .semibold).monospacedDigit())
                                            .foregroundStyle(GradeFormat.tierColor(avg.tier))
                                    }
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 5)
                                .background(Impala.panel, in: Capsule())
                                .overlay(Capsule().strokeBorder(Impala.edgeSoft, lineWidth: 1))
                            }
                        }
                    }
                }
            }
            .padding(Space.s4)
        }
    }

    // MARK: - Neue Note

    private var newGradeCard: some View {
        SettingsCardGroup(title: "Neue Note") {
            VStack(alignment: .leading, spacing: Space.s3) {
                HStack(alignment: .bottom, spacing: Space.s2) {
                    labeledField("Fach") {
                        TextField("z. B. Mathe", text: $subject)
                            .settingsInputStyle()
                            .autocorrectionDisabled()
                    }
                    .frame(maxWidth: .infinity)

                    labeledField("Note (1–6)") {
                        TextField("1,7", text: $gradeText)
                            .keyboardType(.decimalPad)
                            .settingsInputStyle()
                    }
                    .frame(width: 96)

                    labeledField("Gewicht") {
                        TextField("1", text: $weightText)
                            .keyboardType(.decimalPad)
                            .settingsInputStyle()
                    }
                    .frame(width: 84)
                }

                HStack(alignment: .bottom, spacing: Space.s2) {
                    labeledField("Datum") {
                        DatePicker("Datum", selection: $date, displayedComponents: .date)
                            .labelsHidden()
                            .datePickerStyle(.compact)
                            .environment(\.locale, Locale(identifier: "de_DE"))
                            .frame(minHeight: 34)
                    }

                    labeledField("Kommentar (optional)") {
                        TextField("z. B. Klausur", text: $comment)
                            .settingsInputStyle()
                    }
                    .frame(maxWidth: .infinity)
                }

                HStack(spacing: Space.s3) {
                    if let formError {
                        Text(formError)
                            .font(.system(size: TextSize.xs))
                            .foregroundStyle(Impala.danger)
                            .fixedSize(horizontal: false, vertical: true)
                    } else if let formStatus {
                        Text(formStatus)
                            .font(.system(size: TextSize.xs))
                            .foregroundStyle(Impala.success)
                    }

                    Spacer(minLength: Space.s2)

                    Button {
                        Task { await addGrade() }
                    } label: {
                        HStack(spacing: 5) {
                            Icon("plus", size: 13)
                            Text("Eintragen")
                        }
                    }
                    .settingsButton(.primary)
                    .disabled(saving)
                }
            }
            .padding(Space.s4)
        }
    }

    // MARK: - Fächerliste

    private var emptyState: some View {
        SettingsCardGroup {
            Text("Trag die erste Note ein — der gewichtete Schnitt erscheint sofort.")
                .font(.system(size: TextSize.sm))
                .foregroundStyle(Impala.text2)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(Space.s4)
        }
    }

    private func subjectCard(_ group: SubjectGrades) -> some View {
        SettingsCardGroup {
            HStack(spacing: Space.s3) {
                Text(group.subject)
                    .font(.system(size: TextSize.md, weight: .semibold))
                    .foregroundStyle(Impala.text)
                Spacer(minLength: Space.s2)
                if let avg = group.average {
                    averageBadge(avg, prefix: "Ø ", size: TextSize.sm, horizontalPadding: 10, verticalPadding: 4)
                }
            }
            .padding(.horizontal, Space.s4)
            .padding(.vertical, Space.s3)

            ForEach(group.grades, id: \.id) { entry in
                SettingsDivider()
                gradeRow(entry)
            }
        }
    }

    private func gradeRow(_ entry: GradeInfo) -> some View {
        let color = GradeFormat.tierColor(entry.grade.tier)
        return HStack(alignment: .center, spacing: Space.s3) {
            Text(entry.grade.text)
                .font(.system(size: TextSize.base, weight: .bold).monospacedDigit())
                .foregroundStyle(color)
                .frame(minWidth: 46)
                .padding(.vertical, 5)
                .background(color.opacity(0.14), in: RoundedRectangle(cornerRadius: Radius.xs))

            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: Space.s2) {
                    Text(entry.weight)
                        .font(.system(size: TextSize.sm, weight: .semibold).monospacedDigit())
                        .foregroundStyle(Impala.text)
                    if !entry.date.isEmpty {
                        Text(entry.date)
                            .font(.system(size: TextSize.xs).monospacedDigit())
                            .foregroundStyle(Impala.text2)
                    }
                }
                if !entry.comment.isEmpty {
                    Text(entry.comment)
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text2)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }

            Spacer(minLength: Space.s2)

            Button {
                deleteGrade(entry.id)
            } label: {
                Icon("trash", size: 15)
                    .foregroundStyle(Impala.danger)
                    .frame(width: 32, height: 32)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Note löschen")
        }
        .padding(.horizontal, Space.s4)
        .padding(.vertical, Space.rowPadding + 2)
    }

    private func averageBadge(
        _ value: GradeText,
        prefix: String = "",
        size: CGFloat,
        horizontalPadding: CGFloat,
        verticalPadding: CGFloat
    ) -> some View {
        let color = GradeFormat.tierColor(value.tier)
        return Text("\(prefix)\(value.text)")
            .font(.system(size: size, weight: .bold).monospacedDigit())
            .foregroundStyle(color)
            .padding(.horizontal, horizontalPadding)
            .padding(.vertical, verticalPadding)
            .background(color.opacity(0.14), in: RoundedRectangle(cornerRadius: Radius.sm))
    }

    private func labeledField<Content: View>(_ label: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.system(size: TextSize.xs, weight: .medium))
                .foregroundStyle(Impala.text2)
            content()
        }
    }

    // MARK: - Aktionen

    private func reload() async {
        let core = store.core
        overview = await Task.detached(priority: .userInitiated) { core.gradeOverview() }.value
    }

    private func addGrade() async {
        // Eingaben prüft der Kern; sein Hinweis erscheint im Formular.
        let (subjectInput, gradeInput, weightInput, commentInput) = (subject, gradeText, weightText, comment)
        let dateString = GradeFormat.isoDay(date)
        let core = store.core

        saving = true
        formError = nil
        formStatus = nil
        let result: Result<String, Error> = await Task.detached(priority: .userInitiated) {
            Result {
                try core.addGrade(
                    subject: subjectInput,
                    grade: gradeInput,
                    weight: weightInput,
                    date: dateString,
                    comment: commentInput
                )
            }
        }.value
        saving = false

        switch result {
        case .success:
            subject = ""
            gradeText = ""
            weightText = "1"
            date = Date()
            comment = ""
            formStatus = "Note eingetragen."
            await reload()
        case .failure(let error):
            Profiler.shared.coreError(error, op: "addGrade", file: #fileID, line: #line)
            formError = Self.userMessage(for: error)
        }
    }

    private func deleteGrade(_ id: String) {
        formError = nil
        formStatus = nil
        store.write("deleteGrade") { try $0.deleteGrade(id: id) }
    }

    private func copyMarkdown() {
        let core = store.core
        let label = GradeFormat.todayLabel(Date())
        Task {
            let markdown = await Task.detached(priority: .userInitiated) {
                core.exportGradesMarkdown(todayLabel: label)
            }.value
            UIPasteboard.general.string = markdown
            copyResetTask?.cancel()
            copied = true
            copyResetTask = Task {
                try? await Task.sleep(for: .seconds(2))
                if !Task.isCancelled {
                    copied = false
                }
            }
        }
    }

    private static func userMessage(for error: Error) -> String {
        if let coreError = error as? CoreError {
            switch coreError {
            case .Storage(let reason): return reason
            case .Invalid(let reason): return reason
            case .NotFound(_, _, let reason): return reason
            case .Rule(_, let reason): return reason
            }
        }
        return error.localizedDescription
    }
}
