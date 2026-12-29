import SwiftUI
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Auswertung der Lernzeit wie web/lernzeit.js (`mergedSeconds`, `totalsByDay`, `weekData`, `streakDays`)
/// über den Rust-Kern (`learning_time.rs`), der die Tagessummen hält und nur geänderte Tage neu rechnet.
struct LearningTime {
    /// Sekunden je Kalendertag (lokal, Schlüssel `JJJJ-MM-TT`), nach Beginn der Sitzung.
    private let totals: [String: UInt64]
    private let nowMs = Int64(Date.now.timeIntervalSince1970 * 1000)

    init(_ core: ImpalaCore) { totals = core.learningTotals(nowMs: nowMs, zone: SystemZone.shared) }

    /// Sekunden der 7 Tage der laufenden Woche (Mo–So).
    func week() -> [Int] {
        learningTimeWeekData(totals: totals, nowMs: nowMs, weekOffset: 0, zone: SystemZone.shared).map { Int($0) }
    }

    /// Tempo: Minuten pro Tag im Schnitt der 14 Tage vor heute (`pace` in lernanalyse.js).
    func pace(calendar: Calendar = .current) -> Double {
        let now = Date(timeIntervalSince1970: Double(nowMs) / 1000)
        let seconds = (1...14).reduce(UInt64(0)) { sum, i in
            guard let day = calendar.date(byAdding: .day, value: -i, to: now) else { return sum }
            return sum + (totals[ISODate.today(day)] ?? 0)
        }
        return Double(seconds) / 60 / 14
    }

    /// Aufeinanderfolgende Tage mit ≥ 5 Minuten; ein noch leerer heutiger Tag bricht die Serie nicht.
    func streakDays() -> Int { Int(learningTimeStreakDays(totals: totals, nowMs: nowMs, zone: SystemZone.shared)) }
}

/// ISO-Zeitpunkte wie `toISOString()` der PWA (mit Millisekunden, UTC).
enum ISODate {
    // Einmal anlegen: Ein Formatter kostet weit mehr als das Umwandeln, und Listen rufen das je Zeile auf.
    // `ISO8601DateFormatter` ist threadsicher, solange sich seine Optionen nicht ändern.
    nonisolated(unsafe) private static let millis: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    nonisolated(unsafe) private static let seconds = ISO8601DateFormatter()

    static func parse(_ iso: String) -> Date? { millis.date(from: iso) ?? seconds.date(from: iso) }

    static func string(_ date: Date = .now) -> String { millis.string(from: date) }

    /// Heutiger Tag als `JJJJ-MM-TT` (lokal, wie `today()` in home-article.js).
    static func today(_ date: Date = .now) -> String {
        let c = Calendar.current.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }
}

/// Wochenziel in Minuten (lernzeit.js `weekGoalMinutes`, nur dieses Gerät wie in der PWA): mindestens 30,
/// sonst 300; „Ziel ändern“ schaltet durch 2 h, 5 h, 8 h und 12 h.
enum WeekGoal {
    static let key = "weekGoalMinutes"
    static let presets = [120, 300, 480, 720]

    static func normalized(_ stored: Int) -> Int {
        Int(learningTimeNormalizeGoal(stored: UInt32(max(0, stored))))
    }

    static func next(after current: Int) -> Int {
        Int(learningTimeCycleGoal(current: UInt32(max(0, current))))
    }
}

// MARK: - Erfassung

/// Lernzeit-Erfassung: meldet dem Kern (`LearningClock`), was sichtbar ist, jede Eingabe und einen Takt. Leerlauf,
/// Pausen, neue Sitzungen und die 40-Minuten-Erinnerung regelt der Kern, gleich für alle Versionen; hier bleiben
/// das Leerlauf-Tier und die Frage, welche Ansicht gerade vorn ist.
@MainActor @Observable
final class LearningTracker {
    static let shared = LearningTracker()

    /// Nach der ersten Eingabe bleibt das Tier noch kurz sichtbar (lernzeit.js `ANIMAL_LINGER_MS`).
    static let animalLinger: Duration = .milliseconds(2500)

    /// Leerlauf-Tier sichtbar (nicht in Notizen) und seine Pose, bei jeder Pause die nächste.
    private(set) var showsAnimal = false
    private(set) var pose = IdlePose.allCases.randomElement() ?? .peek
    /// Der KI-Knopf unten rechts ist sichtbar (setzt `AiOrbButton`): Tier weicht aus, Plakette zieht hinein.
    var orbShown = false
    /// Ansicht, die gerade an eine Pause erinnert (Einstellungen, Lernen).
    var breakOwner: UUID?
    @ObservationIgnored private let clock = LearningClock()
    /// Sichtbare Ansichten, die zuletzt geöffnete hinten: Sie wird gemessen, danach wieder die davor.
    @ObservationIgnored private var visible: [(owner: UUID, ctx: LearnContext)] = []
    @ObservationIgnored private weak var core: ImpalaCore?
    @ObservationIgnored private var animalLeave: Task<Void, Never>?

    private var nowMs: Int64 { Int64(Date.now.timeIntervalSince1970 * 1000) }

    /// Ansicht `owner` erscheint oder zeigt etwas anderes.
    func open(_ ctx: LearnContext, owner: UUID, core: ImpalaCore) {
        visible.removeAll { $0.owner == owner }
        visible.append((owner, ctx))
        resume(core: core)
    }

    /// App wieder im Vordergrund: die zuletzt geöffnete Ansicht weiter messen.
    func resume(core: ImpalaCore) {
        self.core = core
        measure()
    }

    /// „Lernanalyse“ (Einstellungen, Lernen) umgeschaltet: gilt sofort, auch für die Ansicht hinter den Einstellungen.
    func recordingChanged() { measure() }

    private func measure() {
        // „Lernanalyse“ aus: keine Lernzeiten aufzeichnen.
        let record = UserDefaults.standard.object(forKey: "impala67Telemetry") as? Bool ?? true
        show(record ? visible.last?.ctx : nil)
    }

    private func show(_ ctx: LearnContext?) {
        if !apply(clock.show(nowMs: nowMs, context: ctx)) { hideAnimal() }
    }

    /// Ansicht `owner` verlassen. Beim Seitenwechsel verschwindet die alte Ansicht erst nach dem Überblenden,
    /// also nach dem Öffnen der neuen: Deren Messung läuft dann weiter.
    func leave(owner: UUID) {
        let wasLast = visible.last?.owner == owner
        if breakOwner == owner { breakOwner = nil }
        visible.removeAll { $0.owner == owner }
        if wasLast { measure() }
    }

    /// App im Hintergrund: pausieren, ohne nachzufragen.
    func suspend() { show(nil) }

    // funktion: lernen.pausen-erinnerung
    /// „5 Min Pause“: pausieren, danach zählt der Lernblock von vorn; die nächste Eingabe setzt fort.
    func takeBreak() {
        breakOwner = nil
        apply(clock.rest(nowMs: nowMs))
    }

    /// „Weiterlernen“: Bis zur nächsten echten Pause kommt keine Erinnerung mehr.
    func keepLearning() {
        breakOwner = nil
        poke()
    }

    /// Eingabe: hält die Sitzung wach und setzt sie nach einer Leerlauf-Pause sofort fort. Das Tier geht erst kurz
    /// danach – sonst ist es beim ersten Touch weg, bevor man es wahrnimmt.
    func poke() {
        guard !apply(clock.poke(nowMs: nowMs)), showsAnimal, animalLeave == nil else { return }
        animalLeave = Task { [weak self] in
            try? await Task.sleep(for: Self.animalLinger)
            guard !Task.isCancelled else { return }
            self?.hideAnimal()
        }
    }

    /// Takt (alle 5 s): Leerlauf und fällige Pause erkennen.
    func tick() {
        apply(clock.tick(nowMs: nowMs, reminders: UserDefaults.standard.bool(forKey: "impala67BreakReminder")))
    }

    /// Führt aus, was die Lernuhr zurückgibt; `true`: Leerlauf, das Tier bleibt.
    @discardableResult
    private func apply(_ step: ClockStep) -> Bool {
        if let save = step.save { _ = try? core?.saveLearningSession(input: save) }
        if step.remind { breakOwner = visible.last?.owner }
        if step.animal, !showsAnimal || animalLeave != nil {
            hideAnimal()
            let all = IdlePose.allCases
            pose = all[((all.firstIndex(of: pose) ?? 0) + 1) % all.count]
            showsAnimal = true
        }
        return step.animal
    }

    private func hideAnimal() {
        animalLeave?.cancel()
        animalLeave = nil
        if showsAnimal { showsAnimal = false }
    }
}

extension View {
    /// Misst die Lernzeit, solange die Ansicht sichtbar und die App im Vordergrund ist.
    func learningTime(_ ctx: LearnContext) -> some View { modifier(LearningTimeModifier(ctx: ctx)) }
}

/// Meldet jede Berührung im Fenster als Eingabe. Ein `TapGesture` sieht kein Blättern: Wer eine lange Antwort oder
/// Notiz mit dem Finger scrollte, galt nach der Frist als abwesend.
private struct TouchWatcher: UIViewRepresentable {
    func makeUIView(context: Context) -> WatcherView { WatcherView() }
    func updateUIView(_ view: WatcherView, context: Context) {}

    final class WatcherView: UIView {
        private let recognizer = TouchRecognizer(target: nil, action: nil)

        override func didMoveToWindow() {
            super.didMoveToWindow()
            recognizer.view?.removeGestureRecognizer(recognizer)
            window?.addGestureRecognizer(recognizer)
        }
    }

    /// Erkennt nie etwas und hält keine andere Geste auf.
    final class TouchRecognizer: UIGestureRecognizer {
        override init(target: Any?, action: Selector?) {
            super.init(target: target, action: action)
            cancelsTouchesInView = false
            delaysTouchesEnded = false
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            LearningTracker.shared.poke()
            state = .failed
        }
    }
}

private struct LearningTimeModifier: ViewModifier {
    let ctx: LearnContext
    @Environment(ImpalaStore.self) private var store
    @Environment(\.scenePhase) private var phase
    @State private var owner = UUID()
    private var tracker: LearningTracker { .shared }

    func body(content: Content) -> some View {
        content
            .background(TouchWatcher().frame(width: 0, height: 0).allowsHitTesting(false))
            // Tippen zählt in jedem Textfeld (Chat, Erklärung, Notiz) als Eingabe.
            .onReceive(NotificationCenter.default.publisher(for: UITextView.textDidChangeNotification)) { _ in tracker.poke() }
            .onReceive(NotificationCenter.default.publisher(for: UITextField.textDidChangeNotification)) { _ in tracker.poke() }
            .onContinuousHover { _ in tracker.poke() }
            .overlay(alignment: .bottomTrailing) {
                if tracker.showsAnimal && !(tracker.pose == .badge && tracker.orbShown) {
                    IdleAnimal(pose: tracker.pose, avoidOrb: tracker.orbShown)
                }
            }
            .animation(.spring(duration: 0.4, bounce: 0.2), value: tracker.showsAnimal)
            .onAppear { tracker.open(ctx, owner: owner, core: store.core) }
            .onDisappear { tracker.leave(owner: owner) }
            .onChange(of: ctx) { tracker.open(ctx, owner: owner, core: store.core) }
            .onChange(of: phase) { _, p in
                if p == .active { tracker.resume(core: store.core) } else { tracker.suspend() }
            }
            .alert("Zeit für eine kurze Pause?", isPresented: Binding(get: { tracker.breakOwner == owner }, set: { if !$0 { tracker.breakOwner = nil } })) {
                Button("5 Min Pause") { tracker.takeBreak() }
                Button("Weiterlernen", role: .cancel) { tracker.keepLearning() }
            } message: {
                Text("Du lernst schon 40 Minuten am Stück. Eine 5-minütige Pause hilft deinem Gehirn, das Gelernte zu festigen.")
            }
            .task(id: ctx.category + (ctx.sourceId ?? "")) {
                while !Task.isCancelled {
                    try? await Task.sleep(for: .seconds(5))
                    tracker.tick()
                }
            }
    }
}
