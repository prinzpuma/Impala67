import SwiftUI

/// Einstellungen für den Bereich „Lernen“ (settings-renderer.js `renderLearning`, `SettingsLearning.kt`):
/// Pausen-Erinnerung, Wochenziel, Lernanalyse, Schulnoten und Controller-Steuerung.
struct LearningSettingsSections: View {
    @Environment(ImpalaStore.self) private var store

    @AppStorage("impala67Telemetry") private var telemetry = true
    @AppStorage("impala67BreakReminder") private var breakReminder = false
    @AppStorage(WeekGoal.key) private var weekGoal = 300

    @AppStorage("impala67ControllerEnabled") private var controllerEnabled = false
    @AppStorage("impala67PadHud") private var padHud = true
    @AppStorage("impala67PadVib") private var padVib = true
    @State private var controllerExpanded = false

    @State private var showGrades = false
    @State private var gradesSummary = "Noch keine Noten"
    @State private var activeSubjects: [String] = []
    private static let allSubjects = knownSubjects()

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsPageHead(.learning)

            // MARK: - Lernen
            SettingsCardGroup(title: "Beim Lernen") {
                SettingsSwitchRow(item: "break-reminder", isOn: $breakReminder)
                SettingsDivider()
                SettingsRow(item: "week-goal") {
                    Picker("Wochenziel", selection: $weekGoal) {
                        ForEach(WeekGoal.presets, id: \.self) { minutes in
                            Text(HomeFormat.dur(Double(minutes))).tag(minutes)
                        }
                    }
                    .labelsHidden()
                    .pickerStyle(.menu)
                    .tint(Impala.text)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(Impala.panel, in: RoundedRectangle(cornerRadius: Radius.sm))
                    .overlay(
                        RoundedRectangle(cornerRadius: Radius.sm)
                            .strokeBorder(Impala.edgeSoft, lineWidth: 1)
                    )
                }
                SettingsDivider()
                SettingsSwitchRow(item: "telemetry", isOn: $telemetry)
                    .onChange(of: telemetry) { LearningTracker.shared.recordingChanged() }
            }

            // MARK: - Schulnoten
            // funktion: lernen.schulnoten
            SettingsCardGroup(title: "Schulnoten") {
                SettingsLinkRow(
                    title: "Schulnoten",
                    description: gradesSummary,
                    icon: "graduation",
                    actionTitle: "Öffnen"
                ) {
                    showGrades = true
                }
            }

            // MARK: - Fächer
            // funktion: lernen.faecher
            SettingsCardGroup(
                title: "Fächer",
                footnote: "Notizen und Hefte werden automatisch einem Fach zugeordnet. Über das Seitenmenü lässt sich das Fach jederzeit manuell festlegen."
            ) {
                if !activeSubjects.isEmpty {
                    VStack(alignment: .leading, spacing: Space.s2) {
                        Text("Erkannt in deinen Notizen")
                            .font(.system(size: TextSize.xs, weight: .semibold))
                            .foregroundStyle(Impala.text2)
                        ScrollView(.horizontal, showsIndicators: false) {
                            HStack(spacing: 6) {
                                ForEach(activeSubjects, id: \.self) { subject in
                                    Text(subject)
                                        .font(.system(size: TextSize.xs, weight: .medium))
                                        .foregroundStyle(Impala.accent)
                                        .padding(.horizontal, 10)
                                        .padding(.vertical, 5)
                                        .background(Impala.activeTint, in: Capsule())
                                }
                            }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, Space.s4)
                    .padding(.vertical, Space.s3)

                    SettingsDivider()
                }

                VStack(alignment: .leading, spacing: Space.s2) {
                    Text("Alle Fächer (\(Self.allSubjects.count))")
                        .font(.system(size: TextSize.xs, weight: .semibold))
                        .foregroundStyle(Impala.text2)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(Self.allSubjects, id: \.self) { subject in
                                let isActive = activeSubjects.contains(subject)
                                Text(subject)
                                    .font(.system(size: TextSize.xs, weight: .medium))
                                    .foregroundStyle(isActive ? Impala.text : Impala.text2)
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 5)
                                    .background(isActive ? Impala.activeTint : Impala.panel, in: Capsule())
                                    .overlay(
                                        Capsule()
                                            .strokeBorder(isActive ? Impala.accentBorder : Impala.edgeSoft, lineWidth: 1)
                                    )
                            }
                        }
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Space.s4)
                .padding(.vertical, Space.s3)
            }

            // MARK: - Controller
            SettingsCardGroup(
                title: "Controller",
                footnote: "Unterstützt kabellose Bluetooth-Controller (PlayStation DualSense, Xbox Wireless, Nintendo Switch Pro und MFi-Controller)."
            ) {
                SettingsDisclosure(
                    title: SettingsCatalog.item("controller-status").label,
                    subtitle: "Kabellose Bluetooth-Controller (PlayStation, Xbox, Switch Pro, MFi)",
                    badge: controllerEnabled ? "Aktiv" : nil,
                    isExpanded: $controllerExpanded
                ) {
                    SettingsSwitchRow(
                        title: "Controller-Steuerung",
                        description: "Karten abfragen, umdrehen und bewerten per Gamepad",
                        isOn: $controllerEnabled
                    )
                    if controllerEnabled {
                        SettingsDivider()
                        SettingsSwitchRow(
                            title: "Tastenhinweise",
                            description: "Blendet Tastenbelegung während des Lernens dezent am Bildschirmrand ein",
                            isOn: $padHud
                        )
                        SettingsDivider()
                        SettingsSwitchRow(
                            title: "Vibration",
                            description: "Taktile Rückmeldung beim Umdrehen und Bewerten",
                            isOn: $padVib
                        )
                        SettingsDivider()
                        SettingsRow(
                            title: "Tastenbelegung",
                            description: "A = Aufdecken · B / 1 = Nochmal · X / 2 = Schwer · Y / 3 = Gut · RB / 4 = Einfach"
                        )
                    }
                }
            }
        }
        .sheet(isPresented: $showGrades) {
            GradesSheet()
        }
        .task(id: store.revision) {
            let core = store.core
            let grades = await Task.detached(priority: .userInitiated) {
                core.grades()
            }.value
            gradesSummary = GradeFormat.summary(grades: grades)
        }
        .task(id: store.pageMetaRevision) {
            let core = store.core
            let next = await Task.detached(priority: .utility) {
                core.topicSuggestions(topics: "")
            }.value
            if !Task.isCancelled { activeSubjects = next }
        }
        .onAppear {
            weekGoal = WeekGoal.normalized(weekGoal)
            controllerExpanded = controllerEnabled
        }
    }
}
