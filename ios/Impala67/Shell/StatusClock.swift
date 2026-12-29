import SwiftUI

/// Dezente Uhrzeit rechts in der Tab-Leiste bzw. im Kopf von Notiz und Heft. Nur sichtbar, solange die
/// Statusleiste ausgeblendet ist („Vollbild“) – sonst stünde die Zeit doppelt da. Gegenstück: `StatusClock.kt`.
struct StatusClock: View {
    @AppStorage(AppStatusBar.hiddenKey) private var statusBarHidden = false

    var body: some View {
        if statusBarHidden {
            // Zeichnet nur zum Minutenwechsel neu; 12/24 Stunden wie am Gerät eingestellt.
            TimelineView(.everyMinute) { context in
                Text(context.date, format: .dateTime.hour().minute())
                    .font(.system(size: TextSize.sm).monospacedDigit())
                    .foregroundStyle(Impala.text2)
                    .lineLimit(1)
                    .fixedSize()
            }
            .padding(.horizontal, Space.s2)
        }
    }
}
