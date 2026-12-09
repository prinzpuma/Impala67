import SwiftUI

/// Tagesartikel (web/home-article.js): Die KI fasst Notizen einmal am Tag als kurzen Artikel zusammen.
/// Speichern, Gelesen und Sync macht der Kern (`homeArticles`, `saveHomeArticle`, `markHomeArticleRead`);
/// liegt der Artikel eines anderen Geräts schon vor, schreibt das iPad keinen eigenen. Geschrieben wird
/// über den Rust-Assistenten (`AiAssistant.complete`); Anfrage und Antwort-Zerlegung aus dem Kern.
///
/// Thema und Notizen wählt der Kern (`pickArticleTopic`, `articlePoolIds`, `chooseArticleNotes`), bisher
/// ohne die Fach-Erkennung der PWA (`FACH`).
@MainActor @Observable
final class HomeArticleWriter {
    /// Eine Instanz je App-Start (die Startseite wird bei jedem Tabwechsel neu gebaut).
    static let shared = HomeArticleWriter()

    enum Phase { case idle, busy }

    private(set) var phase = Phase.idle
    private(set) var error = ""
    /// Ein automatischer Versuch je App-Start (wie `tried`).
    @ObservationIgnored private var tried = false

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
        // Thema (das am längsten nicht behandelte) und Notizen wählt der Rust-Kern.
        let topic = pickArticleTopic(
            topicsRaw: HomeSettings.read(core).topics, historyFirstTopics: history.map { $0.topics.first ?? "" }
        )
        let notes = core.chooseArticleNotes(candidateIds: core.articlePoolIds(topic: topic))
        if notes.isEmpty && topic == nil {
            throw ArticleError(text: "Noch keine Notizen mit Inhalt — trag Themen in den Einstellungen ein.")
        }
        let subject = topic ?? notes.first?.title ?? "Notizen"
        // Anfrage und Zerlegen der Antwort im Rust-Kern (impala_ai::article), wie die PWA.
        let request = articleRequest(subject: subject, notes: notes, earlierTitles: history.map(\.title))
        let raw = try await chat.complete(request.prompt, system: request.system)
        guard let text = articleText(raw: raw, fallbackTitle: notes.first?.title ?? subject) else {
            throw ArticleError(text: "Die KI hat keinen Text geliefert.")
        }
        return HomeArticleInput(
            id: nil, day: ISODate.today(), title: text.title, body: text.body, topics: [subject], focus: nil,
            sources: notes.map { ArticleSource(id: $0.id, title: $0.title, archived: $0.archived) }
        )
    }
}

// MARK: - Ansicht

/// Tagesartikel auf der Startseite (`homeHtml`): aufklappbar mit Anriss, Quellen und „Gelesen“; gelesen
/// nur ein Hinweis; während des Schreibens bzw. nach einem Fehler eine Zeile mit „Erneut versuchen“.
struct ArticleSection: View {
    let articles: [HomeArticleInfo]
    let writer: HomeArticleWriter
    let onRetry: () -> Void
    let onHistory: () -> Void
    @Environment(ImpalaStore.self) private var store

    var body: some View {
        let history = articles.count > 1 ? "Verlauf (\(articles.count))" : nil
        if let a = HomeArticleWriter.current(articles) {
            if a.readAt != nil {
                note {
                    Text("Tagesartikel „\(a.title)“ gelesen. ")
                    LinkButton("Nochmal lesen", action: onHistory)
                }
            } else {
                ArticleCard(article: a, history: history, onHistory: onHistory) {
                    attempt("markHomeArticleRead", { try store.core.markHomeArticleRead(id: a.id) })
                }
            }
        } else if writer.phase == .busy {
            note {
                ProgressView().controlSize(.small)
                Text("Dein Tagesartikel wird geschrieben …")
            }
        } else if !writer.error.isEmpty {
            note {
                Text("Kein Tagesartikel: \(writer.error) ")
                LinkButton("Erneut versuchen", action: onRetry)
                if let history { LinkButton(history, action: onHistory) }
            }
        }
    }

    private func note<C: View>(@ViewBuilder _ content: () -> C) -> some View {
        HStack(spacing: Space.s2) { content() }
            .font(.system(size: TextSize.sm))
            .foregroundStyle(Impala.text2)
            .padding(.top, Space.s4)
            .transition(.opacity)
    }
}

/// `.hv-article`: Karte mit Thema, Titel und Anriss; Antippen klappt den Artikel weich auf.
private struct ArticleCard: View {
    let article: HomeArticleInfo
    let history: String?
    let onHistory: () -> Void
    let onRead: () -> Void
    @State private var open = false
    @Environment(ImpalaStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s1) {
            Button {
                withAnimation(.spring(duration: 0.45, bounce: 0.12)) { open.toggle() }
            } label: {
                VStack(alignment: .leading, spacing: Space.s1) {
                    Text("Tagesartikel · " + article.topics.joined(separator: " · "))
                        .font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2)
                    Text(article.title).font(.system(size: TextSize.lg, weight: .semibold)).foregroundStyle(Impala.text)
                        .multilineTextAlignment(.leading)
                    if !open {
                        Text(markdownTeaser(body: article.body))
                            .font(.system(size: TextSize.md)).foregroundStyle(Impala.text2).lineSpacing(4)
                            .multilineTextAlignment(.leading)
                        Text("Weiterlesen").font(.system(size: TextSize.xs)).foregroundStyle(Impala.accent).padding(.top, Space.s1)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .buttonStyle(.plain)
            if open {
                VStack(alignment: .leading, spacing: Space.s3) {
                    Divider().overlay(Impala.edgeSoft)
                    MarkdownView(article.body, core: store.core).frame(maxWidth: 640, alignment: .leading)
                    ArticleSources(sources: article.sources)
                    HStack(spacing: Space.s4) {
                        Button(action: onRead) {
                            Text("Gelesen").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.accent)
                                .padding(.horizontal, 14).frame(minHeight: 36)
                                .background(Impala.accent.opacity(0.09), in: Capsule())
                                .overlay(Capsule().stroke(Impala.accent.opacity(0.36), lineWidth: 1))
                        }
                        .pressable()
                        .sensoryFeedback(.success, trigger: article.readAt != nil)
                        if let history { LinkButton(history, action: onHistory) }
                    }
                    .padding(.top, Space.s2)
                }
                .padding(.top, Space.s3)
                .transition(.opacity.combined(with: .move(edge: .top)))
            }
        }
        .padding(.horizontal, Space.s6)
        .padding(.vertical, 20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(open ? Impala.surface : Impala.accent.opacity(0.06), in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .overlay(RoundedRectangle(cornerRadius: 22, style: .continuous).stroke(open ? Impala.edgeSoft : .clear, lineWidth: 1))
        .padding(.top, Space.s6)
    }
}

/// „Aus deinen Notizen“ (`.hv-article-src`): Quellen als Pillen, Antippen öffnet die Seite.
private struct ArticleSources: View {
    let sources: [ArticleSource]
    var onOpen: (() -> Void)?
    @Environment(ShellModel.self) private var shell

    var body: some View {
        if !sources.isEmpty {
            VStack(alignment: .leading, spacing: Space.s2) {
                Text("Aus deinen Notizen").font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2)
                ScrollView(.horizontal) {
                    HStack(spacing: Space.s2) {
                        ForEach(sources, id: \.id) { s in
                            Button {
                                shell.open(s.id)
                                onOpen?()
                            } label: {
                                Text(s.title + (s.archived ? " · Archiv" : ""))
                                    .font(.system(size: TextSize.sm, weight: .medium)).foregroundStyle(Impala.text)
                                    .padding(.horizontal, 14).frame(minHeight: 34)
                                    .background(Impala.accent.opacity(0.09), in: Capsule())
                            }
                            .pressable()
                        }
                    }
                }
                .scrollIndicators(.hidden)
            }
            .padding(.top, Space.s2)
        }
    }
}

/// Verlauf der Tagesartikel (`openHistory`): neueste zuerst und aufgeklappt.
struct ArticleHistorySheet: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var open: Set<String> = []

    var body: some View {
        let _ = store.homeRevision
        let list = store.core.homeArticles(limit: 30)
        NavigationStack {
            List(list, id: \.id) { a in
                VStack(alignment: .leading, spacing: Space.s2) {
                    Button {
                        withAnimation(.smooth) { if open.contains(a.id) { open.remove(a.id) } else { open.insert(a.id) } }
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(Self.date(a.created) + " · " + a.topics.joined(separator: " · "))
                                .font(.system(size: TextSize.xs, weight: .semibold)).foregroundStyle(Impala.text2)
                            Text(a.title).font(.system(size: TextSize.md, weight: .semibold)).foregroundStyle(Impala.text)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .buttonStyle(.plain)
                    if open.contains(a.id) {
                        MarkdownView(a.body, core: store.core)
                        ArticleSources(sources: a.sources) { dismiss() }
                    }
                }
                .padding(.vertical, Space.s1)
            }
            .listStyle(.plain)
            .overlay { if list.isEmpty { Placeholder(icon: "book-open", title: "Noch keine Artikel", text: "") } }
            .navigationTitle("Tagesartikel")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { CloseButton() } }
            .onAppear { if let first = list.first { open = [first.id] } }
        }
        .presentationDetents([.large])
    }

    /// `DATE_FMT` der PWA: „Mi., 4. Nov.“
    private static func date(_ iso: String) -> String {
        guard let d = ISODate.parse(iso) else { return "" }
        return d.formatted(.dateTime.weekday(.abbreviated).day().month(.abbreviated).locale(Locale(identifier: "de_DE")))
    }
}

/// `.hv-link`: unterstrichener Text-Knopf.
struct LinkButton: View {
    let title: String
    let action: () -> Void

    init(_ title: String, action: @escaping () -> Void) {
        self.title = title
        self.action = action
    }

    var body: some View {
        Button(title, action: action)
            .buttonStyle(.plain)
            .underline()
            .foregroundStyle(Impala.text2)
    }
}
