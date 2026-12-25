import AVFoundation
import QuickLook
import SwiftUI
import UniformTypeIdentifiers

/// Kopien gespeicherter Dateien für Player und Vorschau. Der Kern schreibt sie selbst: Ein langes Video läuft
/// so nie als Ganzes durch den Speicher der App.
enum MediaCache {
    private static let root = URL.cachesDirectory.appending(path: "media", directoryHint: .isDirectory)
    private static let limit = 512 * 1024 * 1024

    /// Datei im Cache; `nil`, wenn der Kern sie nicht hat oder der Platz fehlt. Nicht auf dem Hauptthread rufen.
    static func file(_ core: ImpalaCore, id: String, info: MediaInfo, name: String) -> URL? {
        // Ordner je Datei: Zwei Dateien mit gleichem Namen überschrieben sich sonst.
        let dir = root.appending(path: safeFileName(title: id, fallback: "datei"), directoryHint: .isDirectory)
        var fileName = safeFileName(title: name, fallback: "Datei")
        // Player und Vorschau erkennen das Format an der Endung.
        if (fileName as NSString).pathExtension.isEmpty, let ext = UTType(mimeType: info.mime)?.preferredFilenameExtension {
            fileName += ".\(ext)"
        }
        let url = dir.appending(path: fileName)
        let size = (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize
        if size == nil || UInt64(size ?? 0) != info.size {
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            guard attempt("copyFile", { try core.copyFile(id: id, path: url.path(percentEncoded: false)) }) == true else { return nil }
        }
        try? FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: dir.path(percentEncoded: false))
        trim(keep: dir)
        return url
    }

    /// Über der Grenze gehen die am längsten unbenutzten Kopien zuerst.
    private static func trim(keep: URL) {
        let fm = FileManager.default
        let dirs = (try? fm.contentsOfDirectory(at: root, includingPropertiesForKeys: [.contentModificationDateKey])) ?? []
        let dated = dirs.map { ($0, (try? $0.resourceValues(forKeys: [.contentModificationDateKey]))?.contentModificationDate ?? .distantPast) }
        var used = 0
        for (dir, _) in dated.sorted(by: { $0.1 > $1.1 }) {
            let files = (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: [.fileSizeKey])) ?? []
            used += files.reduce(0) { $0 + ((try? $1.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? 0) }
            if used > limit, dir.lastPathComponent != keep.lastPathComponent { try? fm.removeItem(at: dir) }
        }
    }
}

/// Abspielbare Quelle eines Blocks. `poster` ist das erste Bild eines Videos.
struct PlayableMedia: Sendable {
    let url: URL
    let mime: String
    let duration: Double
    let poster: UIImage?

    static func load(_ url: URL, mime: String) async -> PlayableMedia? {
        // Web-Adressen erst beim Abspielen laden.
        guard url.isFileURL else { return PlayableMedia(url: url, mime: mime, duration: 0, poster: nil) }
        let asset = asset(url, mime: mime)
        guard (try? await asset.load(.isPlayable)) == true else { return nil }
        let duration = (try? await asset.load(.duration))?.seconds ?? 0
        var poster: UIImage?
        if mime.hasPrefix("video/") {
            let images = AVAssetImageGenerator(asset: asset)
            images.appliesPreferredTrackTransform = true
            images.maximumSize = CGSize(width: 1600, height: 1600)
            poster = (try? await images.image(at: .zero)).map { UIImage(cgImage: $0.image) }
        }
        return PlayableMedia(url: url, mime: mime, duration: duration.isFinite ? duration : 0, poster: poster)
    }

    /// Mit dem gespeicherten Typ: Die Endung im Dateinamen kann fehlen oder falsch sein.
    static func asset(_ url: URL, mime: String) -> AVURLAsset {
        AVURLAsset(url: url, options: url.isFileURL ? [AVURLAssetOverrideMIMETypeKey: mime] : nil)
    }
}

/// Datei oder Medium in der Notiz (`hydrateFileBlock` in web/editor.js): Video und Audio spielen direkt hier, Bilder
/// werden gezeigt, alles andere öffnet die Vorschau (Quick Look).
struct FileBlockView: View {
    let src: String
    let name: String
    @Environment(ImpalaStore.self) private var store
    @State private var shown: Shown?
    @State private var preview: URL?

    private enum Shown {
        case media(PlayableMedia)
        case image
        /// Zeile mit Namen; Typ und Speicher-ID für die Vorschau.
        case other(MediaInfo)
    }

    var body: some View {
        Group {
            switch shown {
            case .media(let media) where media.mime.hasPrefix("video/"): VideoBlockView(media: media, name: name)
            case .media(let media): AudioBlockView(media: media, name: name)
            case .image: NoteImage(alt: name, src: src)
            case .other, nil: LinkCard(icon: "paperclip", label: name.isEmpty ? "Datei" : name) { open() }
            }
        }
        .quickLookPreview($preview)
        .onChange(of: src) { shown = nil }
        // Fehlt die Datei noch (Sync lädt sie nach der Notiz), bei jeder fremden Änderung erneut versuchen.
        .task(id: "\(src)|\(shown == nil ? store.remoteRevision : -1)") {
            guard shown == nil else { return }
            let next = await Self.look(store.core, src: src, name: name)
            if !Task.isCancelled { shown = next }
        }
    }

    private nonisolated static func look(_ core: ImpalaCore, src: String, name: String) async -> Shown? {
        await Task.detached(priority: .userInitiated) { () -> Shown? in
            guard let info = attempt("mediaInfo", { try core.mediaInfo(src: src, name: name) }) ?? nil else { return nil }
            if info.mime.hasPrefix("image/") { return .image }
            guard info.mime.hasPrefix("video/") || info.mime.hasPrefix("audio/") else { return .other(info) }
            let url: URL? = if let id = info.fileId { MediaCache.file(core, id: id, info: info, name: name) } else { webURL(src) }
            guard let url, let media = await PlayableMedia.load(url, mime: info.mime) else { return .other(info) }
            return .media(media)
        }.value
    }

    private nonisolated static func webURL(_ src: String) -> URL? {
        guard let url = URL(string: src), let scheme = url.scheme?.lowercased(), scheme == "https" || scheme == "http" else { return nil }
        return url
    }

    private func open() {
        guard case .other(let info)? = shown else { return }
        guard let id = info.fileId else {
            if let url = Self.webURL(src) { UIApplication.shared.open(url) }
            return
        }
        let core = store.core, name = name
        Task {
            preview = await Task.detached(priority: .userInitiated) { MediaCache.file(core, id: id, info: info, name: name) }.value
        }
    }
}
