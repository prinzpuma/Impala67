import SwiftUI
import UIKit
import UniformTypeIdentifiers

/// Datei aus einer anderen App, fertig zum Ablegen im Kern.
struct DroppedFile: Sendable {
    let data: Data
    let mime: String
    let name: String

    /// Bilder und echte Dateien; gezogener Text oder Links haben keinen Dateinamen und bleiben außen vor.
    static func accepts(_ p: NSItemProvider) -> Bool {
        p.hasItemConformingToTypeIdentifier(UTType.image.identifier) || (p.suggestedName != nil && fileType(p) != nil)
    }

    private static func fileType(_ p: NSItemProvider) -> UTType? {
        p.registeredTypeIdentifiers.compactMap { UTType($0) }.first { $0.conforms(to: .data) && !$0.conforms(to: .url) }
    }

    @MainActor
    static func load(_ providers: [NSItemProvider]) async -> [DroppedFile] {
        var out: [DroppedFile] = []
        for p in providers {
            let file = p.hasItemConformingToTypeIdentifier(UTType.image.identifier) ? await image(p, number: out.count + 1) : await other(p)
            if let file { out.append(file) }
        }
        return out
    }

    /// PNG und JPEG unverändert, alles andere (HEIC …) als JPEG.
    @MainActor
    private static func image(_ p: NSItemProvider, number: Int) async -> DroppedFile? {
        let type = [UTType.png, .jpeg].first { p.hasItemConformingToTypeIdentifier($0.identifier) } ?? .image
        let data: Data? = await withCheckedContinuation { c in
            _ = p.loadDataRepresentation(forTypeIdentifier: type.identifier) { d, _ in c.resume(returning: d) }
        }
        guard let data else { return nil }
        // Manche Apps hängen die Endung an den Vorschlag, manche nicht.
        let base = p.suggestedName.map { ($0 as NSString).deletingPathExtension } ?? (number == 1 ? "Bild" : "Bild \(number)")
        if type == .png { return DroppedFile(data: data, mime: "image/png", name: base + ".png") }
        guard let jpeg = type == .jpeg ? data : UIImage(data: data)?.jpegData(compressionQuality: 0.85) else { return nil }
        return DroppedFile(data: jpeg, mime: "image/jpeg", name: base + ".jpg")
    }

    @MainActor
    private static func other(_ p: NSItemProvider) async -> DroppedFile? {
        guard let type = fileType(p) else { return nil }
        return await withCheckedContinuation { c in
            // Die Datei gibt es nur bis zum Ende dieses Rückrufs.
            _ = p.loadFileRepresentation(forTypeIdentifier: type.identifier) { url, _ in
                guard let url, let data = try? Data(contentsOf: url) else { c.resume(returning: nil); return }
                let mime = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? type.preferredMIMEType
                c.resume(returning: DroppedFile(data: data, mime: mime ?? "application/octet-stream", name: url.lastPathComponent))
            }
        }
    }
}

/// Ziel für Dateien aus anderen Apps. `aim` bekommt die Stelle unter dem Finger, `nil` beim Verlassen.
// funktion: editor.dateien-droppen
struct FileDropDelegate: DropDelegate {
    var aim: (CGPoint?) -> Void = { _ in }
    let take: ([NSItemProvider]) -> Void

    private func files(_ info: DropInfo) -> [NSItemProvider] {
        info.itemProviders(for: [.item]).filter(DroppedFile.accepts)
    }

    func validateDrop(info: DropInfo) -> Bool { !files(info).isEmpty }
    func dropEntered(info: DropInfo) { aim(info.location) }
    func dropUpdated(info: DropInfo) -> DropProposal? {
        aim(info.location)
        return DropProposal(operation: .copy)
    }
    func dropExited(info: DropInfo) { aim(nil) }
    func performDrop(info: DropInfo) -> Bool {
        take(files(info))
        aim(nil)
        return true
    }
}
