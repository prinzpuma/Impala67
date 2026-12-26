import CoreImage
import CoreImage.CIFilterBuiltins
import PhotosUI
import SwiftUI
import UIKit
import VisionKit

/// Kopplung per QR-Code (settings.js `handleCfPairing`, `CloudflarePairing.kt`); Link bauen und lesen
/// macht der Kern (`syncPairingLink`, `parseSyncPairing`).
enum CfPairing {
    /// QR-Code als scharfes Bild (CoreImage, Fehlerkorrektur M).
    static func qrImage(_ text: String, size: CGFloat = 640) -> UIImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        let scale = size / output.extent.width
        let scaled = output.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
        guard let cg = CIContext().createCGImage(scaled, from: scaled.extent) else { return nil }
        return UIImage(cgImage: cg)
    }

    /// Liest den ersten QR-Code aus Bilddaten (Foto oder Screenshot) im Hintergrund per CoreImage.
    static func decodeQr(from data: Data) async -> String? {
        await Task.detached(priority: .userInitiated) { () -> String? in
            guard let ciImage = CIImage(data: data) else { return nil }
            let detector = CIDetector(
                ofType: CIDetectorTypeQRCode,
                context: nil,
                options: [CIDetectorAccuracy: CIDetectorAccuracyHigh]
            )
            let features = detector?.features(in: ciImage) ?? []
            return features.compactMap { ($0 as? CIQRCodeFeature)?.messageString }.first { !$0.isEmpty }
        }.value
    }
}

/// „Gerät koppeln (QR-Code)“: QR mit dem Kopplungs-Link und „Kopplungs-Link kopieren“
/// (Texte wie `CfPairingDialog`).
struct CfPairingSheet: View {
    let url: String
    let key: String
    @Environment(\.dismiss) private var dismiss
    @State private var copied = false

    var body: some View {
        let link = syncPairingLink(url: url, key: key)
        NavigationStack {
            VStack(spacing: Space.s4) {
                Text("Scanne den QR-Code mit Impala67 auf dem anderen Gerät (Einstellungen → Sync & Backup → QR-Code scannen).")
                    .font(.system(size: TextSize.base))
                    .foregroundStyle(Impala.text2)
                    .multilineTextAlignment(.center)
                if let image = CfPairing.qrImage(link) {
                    Image(uiImage: image)
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 240, height: 240)
                        .padding(Space.s3)
                        .background(.white, in: RoundedRectangle(cornerRadius: Radius.md))
                        .accessibilityLabel("Kopplungs-QR-Code")
                        .riseIn(1)
                }
                Button {
                    UIPasteboard.general.string = link
                    withAnimation(.smooth) { copied = true }
                } label: {
                    Label(copied ? "Kopiert" : "Kopplungs-Link kopieren", image: "i-copy")
                        .contentTransition(.interpolate)
                }
                .buttonStyle(.glass)
                .sensoryFeedback(.success, trigger: copied)
                if copied {
                    Text("Kopplungs-Link kopiert – schick ihn an dein anderes Gerät (z. B. per Notiz oder Mail).")
                        .font(.system(size: TextSize.sm))
                        .foregroundStyle(Impala.text2)
                        .multilineTextAlignment(.center)
                        .transition(.opacity.combined(with: .move(edge: .top)))
                }
            }
            .padding(Space.s6)
            .frame(maxWidth: 420)
            .navigationTitle("Gerät automatisch koppeln")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Schließen") { dismiss() } } }
        }
        .presentationDetents([.medium, .large])
    }
}

/// „QR-Code scannen“: VisionKit-Scanner im Sheet mit Foto-/Screenshot-Auswahl; liefert den ersten Impala67-Kopplungscode.
struct CfScannerSheet: View {
    let onResult: (_ url: String, _ key: String) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var status = "Richte die Kamera auf den Kopplungs-QR-Code."
    @State private var photo: PhotosPickerItem?
    @State private var decoding = false
    @State private var photoErrorShown = false

    private var cameraAvailable: Bool {
        DataScannerViewController.isSupported && DataScannerViewController.isAvailable
    }

    var body: some View {
        NavigationStack {
            Group {
                if cameraAvailable {
                    QrScanner { text in
                        handleScanned(text)
                    }
                    .ignoresSafeArea()
                } else {
                    Placeholder(icon: "camera", title: "Kamera nicht verfügbar",
                                text: "Wähle ein Foto oder einen Screenshot mit dem Kopplungs-QR-Code oder kopiere den Kopplungs-Link vom anderen Gerät.")
                }
            }
            .overlay(alignment: .bottom) {
                VStack(spacing: Space.s2) {
                    if cameraAvailable || decoding || photoErrorShown {
                        Text(status)
                            .font(.system(size: TextSize.sm, weight: .medium))
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, Space.s4)
                            .padding(.vertical, Space.s2)
                            .impalaGlass()
                            .contentTransition(.interpolate)
                            .animation(.smooth, value: status)
                    }
                    PhotosPicker(selection: $photo, matching: .images) {
                        Label("QR aus Foto / Screenshot", image: "i-image")
                    }
                    .buttonStyle(.glass)
                    .disabled(decoding)
                }
                .padding(Space.s6)
            }
            .onChange(of: photo) { _, newItem in
                guard let newItem else { return }
                Task { await importPhoto(newItem) }
            }
            .navigationTitle("QR-Code scannen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Abbrechen") { dismiss() } } }
        }
    }

    private func handleScanned(_ text: String) -> Bool {
        guard let pairing = parseSyncPairing(scanned: text) else {
            status = "Unbekannter QR-Code. Bitte Impala67-Code scannen."
            return false
        }
        dismiss()
        onResult(pairing.url, pairing.key)
        return true
    }

    @MainActor
    private func importPhoto(_ item: PhotosPickerItem) async {
        defer { photo = nil }
        decoding = true
        photoErrorShown = false
        status = "Analysiere Bild…"
        defer { decoding = false }
        guard let data = try? await item.loadTransferable(type: Data.self) else {
            status = "Bild konnte nicht geladen werden."
            photoErrorShown = true
            return
        }
        guard let text = await CfPairing.decodeQr(from: data) else {
            status = "Kein QR-Code im Bild gefunden."
            photoErrorShown = true
            return
        }
        if !handleScanned(text) {
            photoErrorShown = true
        }
    }
}

/// `DataScannerViewController` nur für QR-Codes. `onCode` gibt `true` zurück, wenn der Code passt.
private struct QrScanner: UIViewControllerRepresentable {
    let onCode: (String) -> Bool

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let vc = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])],
            qualityLevel: .balanced,
            isHighlightingEnabled: true
        )
        vc.delegate = context.coordinator
        try? vc.startScanning()
        return vc
    }

    func updateUIViewController(_ vc: DataScannerViewController, context: Context) {
        context.coordinator.onCode = onCode
    }

    static func dismantleUIViewController(_ vc: DataScannerViewController, coordinator: Coordinator) {
        vc.stopScanning()
    }

    func makeCoordinator() -> Coordinator { Coordinator(onCode: onCode) }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        var onCode: (String) -> Bool
        private var done = false
        init(onCode: @escaping (String) -> Bool) { self.onCode = onCode }

        func dataScanner(_ scanner: DataScannerViewController, didAdd added: [RecognizedItem], allItems: [RecognizedItem]) {
            guard !done else { return }
            for item in added {
                if case .barcode(let code) = item, let text = code.payloadStringValue, onCode(text) {
                    done = true
                    UINotificationFeedbackGenerator().notificationOccurred(.success)
                    scanner.stopScanning()
                    return
                }
            }
        }
    }
}
