import AVKit
import SwiftUI

/// Player eines Blocks. Es spielt immer nur einer: Wer startet, hält den vorigen an.
@MainActor @Observable
final class BlockPlayer {
    let player: AVPlayer
    private(set) var isPlaying = false
    private(set) var time: Double = 0
    @ObservationIgnored private var status: NSKeyValueObservation?
    @ObservationIgnored private static weak var current: BlockPlayer?

    init(_ media: PlayableMedia) {
        player = AVPlayer(playerItem: AVPlayerItem(asset: PlayableMedia.asset(media.url, mime: media.mime)))
        // Auch die Knöpfe des System-Players (Vollbild, Kopfhörer) kommen so hier an.
        status = player.observe(\.timeControlStatus) { [weak self] _, _ in
            Task { @MainActor in self?.statusChanged() }
        }
    }

    /// Länge laut Player (bei Web-Adressen erst nach dem Laden bekannt), 0 = unbekannt.
    var duration: Double {
        let d = player.currentItem?.duration.seconds ?? 0
        return d.isFinite ? d : 0
    }

    var failed: Bool { player.currentItem?.status == .failed }

    func toggle() { isPlaying ? player.pause() : play() }

    func play() {
        if duration > 0, player.currentTime().seconds >= duration - 0.1 { seek(0) }
        claim()
        player.play()
    }

    func pause() { player.pause() }

    func seek(_ seconds: Double) {
        time = seconds
        player.seek(to: CMTime(seconds: seconds, preferredTimescale: 600), toleranceBefore: .zero, toleranceAfter: .zero)
    }

    /// Stand für die Zeitanzeige.
    func tick() {
        let t = player.currentTime().seconds
        if t.isFinite { time = t }
    }

    private func claim() {
        if let other = Self.current, other !== self { other.pause() }
        Self.current = self
        // Ton auch bei Stummschalter, wie in Fotos und Safari.
        let session = AVAudioSession.sharedInstance()
        try? session.setCategory(.playback)
        try? session.setActive(true)
    }

    private func statusChanged() {
        let playing = player.timeControlStatus != .paused
        guard playing != isPlaying else { return }
        isPlaying = playing
        tick()
        if playing {
            if Self.current !== self { claim() }
        } else if Self.current === self, AVAudioSession.sharedInstance().category == .playback {
            // Musik anderer Apps darf weiterlaufen; ein laufendes Diktat (`.record`) bleibt unberührt.
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        }
    }
}

/// Video in der Seite: erstes Bild auf Schwarz, nach dem Antippen der System-Player mit Vollbild.
// funktion: editor.medien-inline
struct VideoBlockView: View {
    let media: PlayableMedia
    let name: String
    @State private var player: BlockPlayer?

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            ZStack {
                Color.black
                if let player {
                    VideoSurface(player: player.player)
                } else {
                    Button(action: start) {
                        ZStack {
                            Color.clear
                            if let poster = media.poster { Image(uiImage: poster).resizable().scaledToFit() }
                            Icon("play", size: 26).foregroundStyle(.white)
                                .frame(width: 56, height: 56)
                                .background(.black.opacity(0.5), in: Circle())
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Video abspielen")
                }
            }
            .aspectRatio(ratio, contentMode: .fit)
            .frame(maxWidth: .infinity, maxHeight: 480)
            .background(.black)
            .clipShape(RoundedRectangle(cornerRadius: Radius.xs))
            if !name.isEmpty { Text(name).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2) }
        }
        .padding(.vertical, 3)
    }

    private var ratio: CGFloat {
        guard let size = media.poster?.size, size.width > 0, size.height > 0 else { return 16 / 9 }
        return size.width / size.height
    }

    private func start() {
        let p = BlockPlayer(media)
        player = p
        p.play()
    }
}

/// Bedienung, Vollbild und AirPlay kommen vom System.
private struct VideoSurface: UIViewControllerRepresentable {
    let player: AVPlayer

    func makeUIViewController(context: Context) -> AVPlayerViewController {
        let vc = AVPlayerViewController()
        vc.player = player
        // Bild-in-Bild bräuchte den Hintergrundmodus „Audio“.
        vc.allowsPictureInPicturePlayback = false
        return vc
    }

    func updateUIViewController(_ vc: AVPlayerViewController, context: Context) {}

    static func dismantleUIViewController(_ vc: AVPlayerViewController, coordinator: ()) {
        vc.player?.pause()
        vc.player = nil
    }
}

/// Audio in der Seite: Name mit Kopfhörer-Symbol, darunter Abspielen, Stelle und Zeit.
struct AudioBlockView: View {
    let media: PlayableMedia
    let name: String
    @State private var player: BlockPlayer?
    /// Beim Schieben folgt der Regler dem Finger, gesprungen wird erst beim Loslassen.
    @State private var dragged: Double?

    var body: some View {
        let playing = player?.isPlaying ?? false
        let duration = max(player?.duration ?? 0, media.duration)
        let time = min(dragged ?? player?.time ?? 0, max(duration, 0))
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: Space.s2) {
                Icon("headphones", size: 16).foregroundStyle(Impala.text2)
                Text(name.isEmpty ? "Audio" : name).font(.system(size: TextSize.md)).foregroundStyle(Impala.text).lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Space.s3).padding(.top, 10)
            HStack(spacing: Space.s2) {
                Button { ready().toggle() } label: {
                    Icon(playing ? "pause" : "play", size: 18).foregroundStyle(Impala.text)
                        .frame(width: 44, height: 44)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel(playing ? "Pause" : "Abspielen")
                Slider(value: Binding(get: { time }, set: { dragged = $0 }), in: 0...max(duration, 0.1)) { editing in
                    if !editing, let to = dragged {
                        ready().seek(to)
                        dragged = nil
                    }
                }
                .tint(Impala.accent)
                .disabled(duration <= 0)
                .accessibilityLabel("Stelle")
                Text(player?.failed == true ? "Nicht abspielbar" : "\(clock(time)) / \(clock(duration))")
                    .font(.system(size: TextSize.xs)).monospacedDigit().foregroundStyle(Impala.text2)
            }
            .padding(.leading, Space.s1).padding(.trailing, Space.s3)
        }
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.sm))
        .overlay(RoundedRectangle(cornerRadius: Radius.sm).strokeBorder(Impala.edgeSoft))
        .padding(.vertical, Space.s1)
        .task(id: playing) {
            while playing, !Task.isCancelled {
                player?.tick()
                try? await Task.sleep(for: .milliseconds(250))
            }
        }
        .onDisappear { player?.pause() }
    }

    private func ready() -> BlockPlayer {
        if let player { return player }
        let p = BlockPlayer(media)
        player = p
        return p
    }

    /// „3:07“, ab einer Stunde „1:02:03“.
    private func clock(_ seconds: Double) -> String {
        let s = Int(max(seconds, 0))
        return s >= 3600 ? String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String(format: "%d:%02d", s / 60, s % 60)
    }
}
