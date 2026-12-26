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

    private struct ArticleError: Error { let text: String }

    private func write(core: ImpalaCore, chat: ChatModel) async throws -> HomeArticleInput {
        let history = core.homeArticles(limit: 30)
        let topic = Self.pickTopic(HomeSettings.read(core).topics, history)
        let notes = core.chooseArticleNotes(candidateIds: Self.pool(core: core, topic: topic))
        if notes.isEmpty && topic == nil {
            throw ArticleError(text: "Noch keine Notizen mit Inhalt — trag Themen in den Einstellungen ein.")
        }
        let subject = topic ?? notes.first?.title ?? "Notizen"
        let built = buildArticlePrompt(topic: subject, focus: nil, earlierTitles: history.map(\.title), notes: notes)
        let raw = try await chat.complete(built.prompt, system: built.system)
        guard let parsed = parseArticleResponse(raw: raw, fallbackTitle: notes.first?.title ?? subject) else {
            throw ArticleError(text: "Die KI hat keinen Text geliefert.")
        }
        return HomeArticleInput(
            id: nil, day: ISODate.today(), title: parsed.title, body: parsed.body,
            topics: built.topics.isEmpty ? [subject] : built.topics, focus: nil,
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
}
