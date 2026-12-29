import Foundation
import Observation
import UIKit

/// Dünne Schicht über dem Rust-Kern (wie `ImpalaStore.kt` in der Android-App und `STATE` in der PWA):
/// Lesen direkt über [core], Schreiben nur über Kern-Funktionen. Der Kern meldet jede Änderung – eigene
/// wie fremde aus dem Sync – als `Changes`; daraufhin zählen die Revisionen hoch, und Ansichten, die sie
/// in `.task(id:)` beobachten, lesen neu. Keine Logik, die im Kern liegt, hier nachbauen.
@MainActor @Observable
final class ImpalaStore {
    let core: ImpalaCore

    /// Jede Seitenänderung, auch reiner Inhalt (Notiztext, Heft-Striche). Nur für Ansichten, die den
    /// Inhalt oder „zuletzt bearbeitet“ zeigen (Startseite, Suche).
    private(set) var pagesRevision = 0
    /// Seitenbaum, Titel, Icons, Ort, Favoriten, Archiv, Arbeitsbereiche – ohne reine Inhaltsänderungen.
    /// Wie `render.js` der PWA: Speichern im Editor bzw. ein Strich im Heft zeichnet Listen und
    /// Kopfzeilen nicht neu. Für fast alle Ansichten der richtige Zähler.
    private(set) var pageMetaRevision = 0
    /// Offene Tabs und Aufklapp-Zustand des Seitenbaums (geräteübergreifend gespeichert).
    private(set) var uiRevision = 0
    /// Karten, Stapel und Bewertungen (Stapelbaum, Lernen, „Heute fällig“).
    private(set) var cardsRevision = 0
    /// Chat-Liste und Chats (Seitenleiste, offener Chat).
    private(set) var chatsRevision = 0
    /// Einstellungen (KI-Quellen, Modell).
    private(set) var settingsRevision = 0
    /// Lernzeit und Tagesartikel (Startseite); auch Einstellungen (Name, Tagesartikel an/aus).
    private(set) var homeRevision = 0
    /// Jede Änderung (Sync-Konflikte entstehen und verschwinden bei beliebigen Änderungen).
    private(set) var revision = 0
    /// Welche Seiten eine Änderung zuletzt betraf, gezählt mit `revision` (jede) bzw. `remoteRevision` (fremde und KI).
    @ObservationIgnored private var touched = TouchLog()
    @ObservationIgnored private var remoteTouched = TouchLog()
    /// Zählt jede Änderung, die nicht aus der Oberfläche kam: anderes Gerät, App-KI, MCP (das Heft lädt dann
    /// nach, siehe `remoteTouches`).
    private(set) var remoteRevision = 0

    /// Zählt nachgelieferte Heft-Bilder (`heftBlob` aus dem Sync kann nach der Seite ankommen).
    private(set) var heftImagesRevision = 0

    /// Jede Meldung des Kerns, für Abläufe ohne Ansicht (`DriveController`: „Nach jeder Änderung“).
    @ObservationIgnored var onChanges: ((Changes) -> Void)?

    @ObservationIgnored private var listener: Listener?

    init(core: ImpalaCore) {
        self.core = core
        let listener = Listener { [weak self] changes in
            Task { @MainActor in self?.apply(changes) }
        }
        self.listener = listener
        core.setChangeListener(listener: listener)
    }

    /// Als Vorlage markierte Seiten für die Auswahl bei „Neu“. Einmal je Stand der Seitenliste gelesen: Mehrere
    /// Menüs zeigen sie, und jedes holte sonst beim Zeichnen alle Seiten auf dem Hauptthread aus dem Kern.
    func templates() -> [PageSummary] {
        let revision = pageMetaRevision
        if let cached = templateCache, cached.revision == revision { return cached.list }
        let list = core.recentPages(limit: UInt32.max).filter(\.isTemplate)
        templateCache = (revision, list)
        return list
    }

    @ObservationIgnored private var templateCache: (revision: Int, list: [PageSummary])?

    /// Zurück in der App: „Heute fällig“, Wochenzeit und Tagesartikel hängen auch an der Uhr, nicht nur an
    /// Änderungen. Ohne neues Lesen zeigte die Startseite morgens noch den Stand von gestern.
    func clockMoved() {
        cardsRevision += 1
        homeRevision += 1
    }

    private func apply(_ c: Changes) {
        let done = Profiler.shared.begin("store.changes")
        defer { done() }
        // Erst merken, dann zählen: Wer auf den Zähler reagiert, fragt gleich danach `touches`.
        touched.note(c, at: revision + 1)
        revision += 1
        if c.everything || c.pagesAll || !c.pages.isEmpty || !c.hefte.isEmpty || c.workspaces { pagesRevision += 1 }
        if c.everything || c.pagesAll || c.pagesMeta || c.workspaces { pageMetaRevision += 1 }
        if c.everything || c.ui { uiRevision += 1 }
        if c.everything || c.cardsAll || !c.cards.isEmpty || c.decks || c.reviews || c.settings { cardsRevision += 1 }
        if c.everything || c.chatsAll || !c.chats.isEmpty { chatsRevision += 1 }
        if c.everything || c.settings { settingsRevision += 1 }
        if c.everything || c.learningSessions || c.homeArticles || c.settings { homeRevision += 1 }
        if c.remote, !c.heftImages.isEmpty { heftImagesRevision += 1 }
        onChanges?(c)
        if c.remote || c.tools || c.everything {
            remoteTouched.note(c, at: remoteRevision + 1)
            remoteRevision += 1
            // Nur bei offener App: Ein Sync im Hintergrund (`backgroundRefresh`) startet sonst die
            // Erkennung, die `onBackground` gerade angehalten hat.
            if c.everything || (c.remote && !c.hefte.isEmpty), UIApplication.shared.applicationState == .active {
                HeftOcr.startBackgroundScan(core: core)
            }
        }
    }

    /// Reihenfolge-treue Schreib-Warteschlange abseits des Hauptthreads (wie `ImpalaStore.write` der
    /// Android-App). Lesen wartet im Kern nie (Schnappschuss), Ändern aber auf einen laufenden langen
    /// Schreiber (Sync-Import, Checkpoint) – darum Änderungen, deren Ergebnis die Oberfläche nicht
    /// sofort braucht, hierüber absetzen. Die Ansichten erfahren das Ergebnis wie immer über `Changes`.
    nonisolated static let writer = DispatchQueue(label: "impala67.store.write", qos: .userInitiated)

    /// Änderung im Hintergrund; ein Fehler landet wie bei `attempt` im Profiler.
    func write(_ op: String, file: String = #fileID, line: Int = #line,
               _ body: @escaping @Sendable (ImpalaCore) throws -> Void) {
        let core = core
        Self.writer.async { attempt(op, { try body(core) }, file: file, line: line) }
    }

    /// Ob eine Änderung (egal woher) nach `since` (Stand von `revision`) die Seite `id` betrifft – für den offenen
    /// Editor, damit z. B. eine Änderung der KI sofort erscheint und nicht vom nächsten Speichern mit altem Stand
    /// überschrieben wird. Mit `since`, weil SwiftUI mehrere Meldungen zu einem `onChange` zusammenfasst: Nur die
    /// letzte anzusehen ließ frühere (z. B. Striche mitten in einem großen Sync) unbemerkt.
    func touches(_ id: String, since: Int) -> Bool { touched.touches(id, since: since) }

    /// Ob eine fremde Änderung (auch der KI) nach `since` (Stand von `remoteRevision`) die Seite `id` betrifft (Notiz oder Heft).
    func remoteTouches(_ id: String, since: Int) -> Bool { remoteTouched.touches(id, since: since) }
}

/// Letzter Zählerstand, zu dem eine Seite bzw. alle Seiten betroffen waren.
private struct TouchLog {
    private var pages: [String: Int] = [:]
    private var all = 0

    mutating func note(_ c: Changes, at revision: Int) {
        if c.everything || c.pagesAll {
            all = revision
            pages.removeAll()
            return
        }
        for id in c.pages { pages[id] = revision }
        for id in c.hefte { pages[id] = revision }
    }

    func touches(_ id: String, since: Int) -> Bool { max(all, pages[id] ?? 0) > since }
}

/// Rückruf des Kerns; kommt aus beliebigen Threads und kehrt sofort zurück.
private final class Listener: ChangeListener, @unchecked Sendable {
    private let handler: @Sendable (Changes) -> Void
    init(_ handler: @escaping @Sendable (Changes) -> Void) { self.handler = handler }
    func onChanged(changes: Changes) { handler(changes) }
}

extension PageSummary: Identifiable {}
