import SwiftUI

/// Tagesartikel (web/home-article.js): Die KI fasst Notizen einmal am Tag als kurzen Artikel zusammen.
/// Speichern, Gelesen und Sync macht der Kern (`homeArticles`, `saveHomeArticle`, `markHomeArticleRead`);
/// liegt der Artikel eines anderen Geräts schon vor, schreibt das iPad keinen eigenen. Geschrieben wird
/// über den Rust-Assistenten (`AiAssistant.complete`, gleiche Anweisung wie die PWA).
///
/// Auswahl vereinfacht gegenüber der PWA (ohne Fach-Erkennung `FACH`): Thema aus `homeArticleTopics`
/// (das am längsten nicht behandelte), daraus bevorzugt Notizen, die in den letzten 7 Artikeln nicht
/// vorkamen, neueste zuerst; archivierte nur als Randnotiz. Kandidat für den Kern.
@MainActor @Observable
final class HomeArticleWriter {
    /// Eine Instanz je App-Start (die Startseite wird bei jedem Tabwechsel neu gebaut).
    static let shared = HomeArticleWriter()

    enum Phase { case idle, busy }

    private(set) var phase = Phase.idle
    private(set) var error = ""
    /// Ein automatischer Versuch je App-Start (wie `tried`).
    @ObservationIgnored private var tried = false

    private static let recent = 7, activeNotes = 4, archivedNotes = 2, minText = 40
    private static let noteChars = 1800, archivedChars = 500, notesTotal = 9000

    static func enabled(_ core: ImpalaCore) -> Bool { HomeSettings.read(core).article }

    /// Der Artikel für die Startseite: der neueste, solange er ungelesen oder von heute ist.
    static func current(_ list: [HomeArticleInfo]) -> HomeArticleInfo? {
        guard let a = list.first, a.readAt == nil || a.day == ISODate.today() else { return nil }
        return a
    }

    private static func due(_ core: ImpalaCore) -> Bool {
        guard let a = core.homeArticles(limit: 1).first else { return true }
        return a.readAt != nil && a.day != ISODate.today()
    }

    /// Startet höchstens einen Versuch je App-Start, leicht verzögert; automatisch nur bei erreichbarer KI.
    func ensure(core: ImpalaCore, chat: ChatModel, manual: Bool = false) {
        guard !tried, phase == .idle, Self.enabled(core), Self.due(core) else { return }
        tried = true
        Task {
            try? await Task.sleep(for: .seconds(1.5))
            guard Self.due(core) else { return }
            if !manual && chat.online == false { error = "KI nicht erreichbar."; return }
            phase = .busy
            error = ""
            do {
                let input = try await write(core: core, chat: chat)
                if Self.due(core) { _ = try core.saveHomeArticle(input: input) }
            } catch {
                self.error = (error as? ArticleError)?.text ?? ChatModel.describe(error)
            }
            phase = .idle
        }
    }

    func retry(core: ImpalaCore, chat: ChatModel) {
        guard phase == .idle else { return }
        tried = false
        ensure(core: core, chat: chat, manual: true)
    }

    private struct Note {
        let id: String
        let title: String
        let text: String
        let archived: Bool
    }

    private struct ArticleError: Error { let text: String }

    private func write(core: ImpalaCore, chat: ChatModel) async throws -> HomeArticleInput {
        let history = core.homeArticles(limit: 30)
        let topic = Self.pickTopic(HomeSettings.read(core).topics, history)
        let notes = Self.chooseNotes(core: core, ids: Self.pool(core: core, topic: topic), history: history)
        if notes.isEmpty && topic == nil {
            throw ArticleError(text: "Noch keine Notizen mit Inhalt — trag Themen in den Einstellungen ein.")
        }
        let subject = topic ?? notes.first?.title ?? "Notizen"
        let earlier = history.prefix(5).map { "„\($0.title)“" }.joined(separator: ", ")
        var prompt = "Schreibe einen kurzen Artikel (250–400 Wörter) über: \(subject).\n"
        prompt += notes.isEmpty
            ? "Zu diesem Thema gibt es noch keine Notizen — schreibe aus allgemeinem Wissen.\n"
            : "Grundlage sind meine Notizen unten: Fasse ihre Kernaussagen verständlich zusammen und verknüpfe sie. "
                + "Was nicht aus den Notizen stammt (Hintergrund, Beispiele, Zusammenhänge), schreibst du in einen eigenen Abschnitt „## Hintergrund“ am Ende. "
                + "Widerspricht eine Notiz gesichertem Wissen, weise im Hintergrund kurz darauf hin. "
                + "Archivierte Notizen sind älterer Stoff: höchstens am Rand als Verweis oder Zusammenhang erwähnen, nie zum Hauptthema machen.\n"
        if !earlier.isEmpty { prompt += "Frühere Artikel hießen \(earlier) — wähle einen anderen Schwerpunkt oder Blickwinkel.\n" }
        prompt += "Format: Erste Zeile „# Überschrift“ — sie nennt das konkrete Thema (z. B. „Wechselstrom mit komplexen Zeigern“), nicht nur das Fach. "
            + "Danach Markdown-Fließtext. Keine Einleitung wie „Hier ist dein Artikel“."
        for n in notes { prompt += "\n\n--- \(n.archived ? "Archivierte Notiz" : "Notiz"): \(n.title) ---\n\(n.text)" }

        let raw = try await chat.complete(prompt, system: "Du schreibst kurze, gut lesbare Wissensartikel auf Deutsch für Lernende. Sachlich, anschaulich, ohne Floskeln.")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else { throw ArticleError(text: "Die KI hat keinen Text geliefert.") }
        var title = notes.first?.title ?? subject
        var body = raw
        if let first = raw.split(separator: "\n", maxSplits: 1, omittingEmptySubsequences: false).first,
           first.hasPrefix("# ") {
            title = first.dropFirst(2).trimmingCharacters(in: .whitespaces)
            body = String(raw.dropFirst(first.count)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return HomeArticleInput(
            id: nil, day: ISODate.today(), title: title, body: body, topics: [subject], focus: nil,
            sources: notes.map { ArticleSource(id: $0.id, title: $0.title, archived: $0.archived) }
        )
    }

    /// Eigenes Thema: das am längsten nicht mehr behandelte (aus dem Rust-Kern).
    private static func pickTopic(_ raw: String, _ history: [HomeArticleInfo]) -> String? {
        pickArticleTopic(topicsRaw: raw, historyFirstTopics: history.map { $0.topics.first ?? "" })
    }

    /// Notizen zum Thema (aus dem Rust-Kern).
    private static func pool(core: ImpalaCore, topic: String?) -> [String] {
        core.articlePoolIds(topic: topic)
    }

    private static func chooseNotes(core: ImpalaCore, ids: [String], history: [HomeArticleInfo]) -> [Note] {
        core.chooseArticleNotes(candidateIds: ids).map {
            Note(id: $0.id, title: $0.title, text: $0.text, archived: $0.archived)
        }
    }
}
