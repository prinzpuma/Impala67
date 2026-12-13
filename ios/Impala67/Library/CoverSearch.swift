import SwiftUI
import UIKit

// funktion: editor.cover-bildsuche
/// Bildsuche im Cover-Dialog wie `cover-search.js` der PWA: freie Bilder aus Wikipedia und Wikimedia
/// Commons, Startbegriff = Seitentitel. Suche, Download und Speichern laufen im Kern; ein Tipp setzt
/// das Bild als Cover von `pageId` und meldet die neue Bild-ID an `onPicked`.
struct CoverImageSearch: View {
    let pageId: String
    let title: String
    let onPicked: (String) -> Void
    @Environment(ImpalaStore.self) private var store
    @State private var query = ""
    @State private var hits: [CoverImageHit] = []
    @State private var status: String?
    @State private var busy: CoverImageHit?
    @State private var run = 0

    var body: some View {
        VStack(alignment: .leading, spacing: Space.s3) {
            HStack(spacing: Space.s2) {
                TextField("Bild suchen, z. B. Eiffelturm", text: $query)
                    .textFieldStyle(.roundedBorder)
                    .submitLabel(.search)
                    .autocorrectionDisabled()
                    .onSubmit { search() }
                Button { search() } label: { Label("Suchen", systemImage: "magnifyingglass") }
                    .buttonStyle(.glass)
            }
            if let status {
                Text(status).font(.system(size: TextSize.sm)).foregroundStyle(Impala.text2)
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 140), spacing: Space.s2)], spacing: Space.s2) {
                ForEach(hits, id: \.self) { hit in
                    Button { pick(hit) } label: { CoverHitTile(hit: hit, loading: busy == hit) }
                        .buttonStyle(.plain)
                        .disabled(busy != nil)
                        .accessibilityLabel([hit.file, hit.source, hit.credit].filter { !$0.isEmpty }.joined(separator: " · "))
                }
            }
            Text("Freie Bilder aus Wikipedia und Wikimedia Commons – Tippen setzt das Bild als Cover.")
                .font(.system(size: TextSize.xs))
                .foregroundStyle(Impala.text2)
        }
        .task(id: pageId) {
            query = store.core.coverSearchStart(title: title)
            search()
        }
    }

    private func search() {
        let q = query.trimmingCharacters(in: .whitespaces)
        guard !q.isEmpty else { return }
        run += 1
        let mine = run
        status = "Suche Bilder …"
        hits = []
        let core = store.core
        Task {
            let (list, error) = await Task.detached(priority: .userInitiated) { () -> ([CoverImageHit], String?) in
                do { return (try core.coverImageSearch(query: q), nil) } catch { return ([], coverReason(error)) }
            }.value
            guard mine == run else { return }
            hits = list
            status = error ?? (list.isEmpty ? "Keine Bilder gefunden." : nil)
        }
    }

    private func pick(_ hit: CoverImageHit) {
        guard busy == nil else { return }
        busy = hit
        let core = store.core, id = pageId
        Task {
            let (coverId, error) = await Task.detached(priority: .userInitiated) { () -> (String?, String?) in
                do { return (try core.setCoverFromWeb(pageId: id, hit: hit), nil) } catch { return (nil, coverReason(error)) }
            }.value
            busy = nil
            if let coverId { onPicked(coverId) } else { status = "Bild konnte nicht geladen werden: \(error ?? "")" }
        }
    }
}

private func coverReason(_ error: Error) -> String {
    if case CoreError.Invalid(let reason) = error { return reason }
    return error.localizedDescription
}

/// Vorschaubild eines Treffers (über den Kern geladen, mit der Kennung, die Wikimedia verlangt).
private struct CoverHitTile: View {
    let hit: CoverImageHit
    let loading: Bool
    @Environment(ImpalaStore.self) private var store
    @State private var image: UIImage?

    var body: some View {
        Rectangle()
            .fill(Impala.surfaceSubtle)
            .aspectRatio(4 / 3, contentMode: .fit)
            .overlay {
                if let image { Image(uiImage: image).resizable().scaledToFill() }
            }
            .overlay { if loading { ProgressView() } }
            .clipShape(RoundedRectangle(cornerRadius: Radius.sm, style: .continuous))
            .contentShape(Rectangle())
            .task(id: hit.thumb) {
                let core = store.core, url = hit.thumb
                let data = await Task.detached(priority: .utility) { core.coverThumb(url: url) }.value
                image = data.flatMap { UIImage(data: $0) }
            }
    }
}
