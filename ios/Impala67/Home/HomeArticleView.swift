import SwiftUI

/// Tagesartikel auf der Startseite (`homeHtml`), zugeklappt: Themen, Titel und Anriss; gelesen nur ein Hinweis;
/// während des Schreibens bzw. nach einem Fehler eine Zeile mit „Erneut versuchen“.
struct ArticleTeaser: View {
    let articles: [HomeArticleInfo]
    let writer: HomeArticleWriter
    let m: HomeMetrics
    let onOpen: () -> Void
    let onRetry: () -> Void
    let onHistory: () -> Void

    /// Gibt es gerade etwas zu zeigen? Sonst bekommt die Lernzeit die ganze Breite.
    static func isVisible(_ articles: [HomeArticleInfo], _ writer: HomeArticleWriter) -> Bool {
        HomeArticleWriter.current(articles) != nil || writer.phase == .busy || !writer.error.isEmpty
    }

    var body: some View {
        if let a = HomeArticleWriter.current(articles) {
            if a.readAt == nil { teaser(a) } else {
                note {
                    Text("Tagesartikel „\(a.title)“ gelesen.")
                    link("Nochmal lesen", onHistory)
                }
            }
        } else if writer.phase == .busy {
            note {
                HStack(spacing: Space.s2) {
                    ProgressView().controlSize(.small)
                    Text("Dein Tagesartikel wird geschrieben …")
                }
            }
        } else if !writer.error.isEmpty {
            note {
                Text("Kein Tagesartikel: \(writer.error)")
                HStack(spacing: Space.s4) {
                    link("Erneut versuchen", onRetry)
                    if articles.count > 1 { link("Verlauf (\(articles.count))", onHistory) }
                }
            }
        }
    }

    private func teaser(_ a: HomeArticleInfo) -> some View {
        Button(action: onOpen) {
            VStack(alignment: .leading, spacing: 6) {
                ArticleTopics(article: a)
                Text(a.title)
                    .font(Impala.readFont(size: min(max(m.height * 0.027, 17), 24), weight: .semibold))
                    .foregroundStyle(Impala.text).lineLimit(2).fixedSize(horizontal: false, vertical: true)
                Text(markdownTeaser(body: a.body)).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2).lineSpacing(3).lineLimit(3)
                    .fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Text("Weiterlesen").font(.system(size: TextSize.sm, weight: .semibold)).foregroundStyle(Impala.accent)
            }
            .multilineTextAlignment(.leading)
            .padding(.horizontal, m.compact ? Space.s4 : 24)
            .padding(.vertical, m.compact ? Space.s3 : 20)
            .frame(maxWidth: .infinity, minHeight: m.narrow ? nil : m.low, maxHeight: .infinity, alignment: .topLeading)
            .articleSurface()
        }
        .buttonStyle(.plain)
    }

    private func note<C: View>(@ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: Space.s1) { content() }
            .font(.system(size: TextSize.sm))
            .foregroundStyle(Impala.text2)
            .padding(.horizontal, 24)
            .padding(.vertical, Space.s4)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .articleSurface()
            .transition(.opacity)
    }

    private func link(_ title: String, _ action: @escaping () -> Void) -> some View {
        LinkButton(title, action: action).frame(minHeight: 36).contentShape(Rectangle())
    }
}

/// Aufgeklappter Tagesartikel: Lesespalte mit Quellen, „Gelesen“ und Verlauf.
struct ArticleCard: View {
    let article: HomeArticleInfo
    let count: Int
    let onClose: () -> Void
    let onHistory: () -> Void
    @Environment(ImpalaStore.self) private var store

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s3) {
            Button(action: onClose) {
                VStack(alignment: .leading, spacing: 6) {
                    ArticleTopics(article: article)
                    Text(article.title).font(Impala.readFont(size: 28, weight: .semibold)).foregroundStyle(Impala.text)
                        .multilineTextAlignment(.leading).lineLimit(4)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Einklappen")
            MarkdownView(article.body, core: store.core)
            ArticleSources(sources: article.sources)
            HStack(spacing: Space.s4) {
                Button { attempt("markHomeArticleRead", { try store.core.markHomeArticleRead(id: article.id) }) } label: { TonalLabel("Gelesen") }
                    .pressable()
                if count > 1 { LinkButton("Verlauf (\(count))", action: onHistory).font(.system(size: TextSize.sm)) }
            }
            .padding(.top, Space.s2)
        }
        .frame(maxWidth: 620)
        .padding(.horizontal, 22)
        .padding(.top, 28)
        .padding(.bottom, 26)
        .frame(maxWidth: .infinity)
        .articleSurface()
    }
}

private struct ArticleTopics: View {
    let article: HomeArticleInfo

    var body: some View {
        Text("Tagesartikel · " + article.topics.joined(separator: " · "))
            .font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2).lineLimit(1)
    }
}

private extension View {
    /// Weiße Karte mit feinem Rand (`.hv-article`).
    func articleSurface() -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.xl, style: .continuous)
        return background(Impala.panel, in: shape).overlay(shape.stroke(Impala.edgeSoft, lineWidth: 1)).contentShape(shape)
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
