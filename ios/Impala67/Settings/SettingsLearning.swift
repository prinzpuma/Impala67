import SwiftUI

/// Einstellungen für den Bereich „Lernen“ (settings-renderer.js `renderLearning`, `SettingsLearning.kt`):
/// Lernverhalten (Overlearning, Selbsteinschätzung, Telemetrie, Pausen-Erinnerung, Wochenziel),
/// Beta-Lernfunktionen und Controller-Steuerung.
struct LearningSettingsSections: View {
    @AppStorage("impala67Overlearn") private var overlearn = false
    @AppStorage("impala67Confidence") private var confidence = false
    @AppStorage("impala67Telemetry") private var telemetry = true
    @AppStorage("impala67BreakReminder") private var breakReminder = false
    @AppStorage(WeekGoal.key) private var weekGoal = 300

    @AppStorage("impala67ControllerEnabled") private var controllerEnabled = false
    @AppStorage("impala67PadHud") private var padHud = true
    @AppStorage("impala67PadVib") private var padVib = true
    @State private var controllerExpanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            SettingsPageHead(.learning)

            // MARK: - Lernverhalten
            SettingsCardGroup(title: "Lernverhalten") {
                SettingsSwitchRow(item: "overlearn", isOn: $overlearn)
                SettingsDivider()
                SettingsSwitchRow(item: "confidence", isOn: $confidence)
                SettingsDivider()
                SettingsSwitchRow(item: "telemetry", isOn: $telemetry)
                SettingsDivider()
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
        .onAppear {
            weekGoal = WeekGoal.normalized(weekGoal)
            controllerExpanded = controllerEnabled
        }
    }
}
