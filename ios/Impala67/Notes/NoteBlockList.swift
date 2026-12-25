import SwiftUI
import UniformTypeIdentifiers

/// Rahmen der geladenen Blöcke (Zeilen-Positionen fürs Ziehen; ändert keine Ansicht).
private final class BlockFrames {
    var rects: [String: CGRect] = [:]
}

/// Blöcke einer Notiz untereinander, mit Griff zum Verschieben, Ablegen von Dateien und Mehrfachauswahl.
/// Nur die Blöcke im sichtbaren Bereich sind geladen: Alle auf einmal hielten lange Notizen sekundenlang an.
/// Der Griff liegt deshalb über der Liste, sonst bräche das Ziehen ab, sobald seine Zeile aus dem Bild läuft.
// funktion: editor.bloecke-ziehen
struct NoteBlockList: View {
    let model: NoteModel
    let scroll: NoteScroll
    /// Holt einen Block ins Bild, der noch nicht geladen ist.
    let reveal: (String) -> Void
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion
    private var reduceMotion: Bool { systemReduceMotion || AppMotion.isReduced }
    @State private var frames = BlockFrames()
    @State private var dragId: String?
    /// Weg des Fingers auf dem Bildschirm und seither gescrollte Strecke.
    @State private var fingerDy: CGFloat = 0
    @State private var scrolled: CGFloat = 0
    @State private var fingerY: CGFloat = 0
    @State private var scrollStart: CGFloat = 0
    private var dragOffset: CGFloat { fingerDy + scrolled }
    /// Lücke, in die der gezogene Block oder die gezogene Datei kommt (0…Anzahl der Blöcke).
    @State private var gap: Int?
    /// Fällt auch dann zurück, wenn das System das Ziehen abbricht (Scrollen, zweiter Finger); `onEnded` kommt dann nicht.
    @GestureState private var dragging = false
    @State private var hovered: String?
    /// Zuletzt angetippter Block: Mit dem Finger gibt es kein Darüberfahren, und Bilder, Dateien oder Linien
    /// werden nie zum Eingabefeld.
    @State private var touched: String?
    @State private var rawBlock: MdBlock?
    /// Rahmen der Blöcke, neben denen gerade ein Griff steht.
    @State private var gripRects: [String: CGRect] = [:]
    /// Die Zeile des gezogenen Blocks ist aus dem Bild gelaufen; dann zeigt die Ebene darüber eine Kopie.
    @State private var dragLost = false

    var body: some View {
        let numbers = model.listNumbers
        return LazyVStack(alignment: .leading, spacing: 2) {
            ForEach(Array(model.blocks.enumerated()), id: \.element.id) { i, b in
                BlockRow(block: b, number: numbers[b.id], first: i == 0, model: model)
                    .equatable()
                    .overlay(alignment: .topLeading) {
                        if dragId == nil {
                            // Tipp auf den Rand neben dem Block holt den Griff.
                            Color.clear.frame(width: 48).contentShape(Rectangle())
                                .onTapGesture { touched = b.id }
                                .offset(x: -48)
                                .accessibilityHidden(true)
                        }
                    }
                    .overlay {
                        // Mehrfachauswahl: Antippen nimmt den Block dazu bzw. heraus.
                        if model.isPicking {
                            let on = model.picked.contains(b.id)
                            RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                                .fill(on ? Impala.accent.opacity(0.14) : Color.clear)
                                .overlay {
                                    RoundedRectangle(cornerRadius: Radius.sm, style: .continuous)
                                        .strokeBorder(on ? Impala.accent.opacity(0.5) : .clear, lineWidth: 1)
                                }
                                .padding(-3)
                                .contentShape(Rectangle())
                                .onTapGesture { model.togglePick(b.id) }
                                .accessibilityAddTraits(on ? .isSelected : [])
                        }
                    }
                    .simultaneousGesture(TapGesture().onEnded { touched = b.id })
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .named("blocks")) } action: { rect in
                        frames.rects[b.id] = rect
                        if gripRects[b.id] != nil || gripIds.contains(b.id) { gripRects[b.id] = rect }
                    }
                    .onAppear { if dragId == b.id { dragLost = false } }
                    .onDisappear {
                        if dragId == b.id { dragLost = true } else { frames.rects[b.id] = nil }
                    }
                    .offset(y: dragId == b.id ? dragOffset : 0)
                    .scaleEffect(dragId == b.id ? 1.01 : 1, anchor: .leading)
                    .shadow(color: .black.opacity(dragId == b.id ? 0.12 : 0), radius: 10, y: 4)
                    .zIndex(dragId == b.id ? 1 : 0)
                    .transition(.opacity.combined(with: .offset(y: -6)))
            }
        }
        .overlay(alignment: .topLeading) { grips }
        .coordinateSpace(.named("blocks"))
        .onContinuousHover(coordinateSpace: .named("blocks")) { phase in
            var id: String?
            if case .active(let p) = phase { id = frames.rects.first { $0.value.minY <= p.y && p.y <= $0.value.maxY }?.key }
            if hovered != id { hovered = id }
        }
        .onChange(of: gripIds, initial: true) { _, ids in
            gripRects = frames.rects.filter { ids.contains($0.key) }
        }
        .task(id: model.focusToken) {
            // Ein neuer oder wiederhergestellter Block kann außerhalb des Bildes liegen: Erst laden, sonst
            // gäbe es kein Eingabefeld.
            guard let id = model.activeId, model.blocks.contains(where: { $0.id == id }) else { return }
            try? await Task.sleep(for: .milliseconds(60))
            if !Task.isCancelled, frames.rects[id] == nil { reveal(id) }
        }
        .overlay(alignment: .topLeading) {
            if let y = lineY {
                Capsule().fill(Impala.accent).frame(height: 2).offset(y: y - 1).allowsHitTesting(false)
            }
        }
        .onDrop(of: [.item], delegate: FileDropDelegate(aim: { point in
            let next = point.map { gapIndex(at: $0.y) }
            if gap != next { gap = next }
        }, take: insert))
        .onChange(of: dragging) { _, on in
            // Abgebrochen: Block zurücklegen, sonst bliebe er versetzt und kein Griff erschiene mehr.
            if !on, dragId != nil { endDrag() }
        }
        .task(id: dragId) {
            while !Task.isCancelled, dragId != nil {
                scroll.follow(fingerY)
                if scrolled != scroll.offset - scrollStart {
                    scrolled = scroll.offset - scrollStart
                    aim()
                }
                try? await Task.sleep(for: .milliseconds(16))
            }
        }
        .animation(reduceMotion ? nil : .snappy(duration: 0.28), value: model.blocks.map(\.id))
        .sensoryFeedback(.impact(weight: .light), trigger: dragId) { old, new in old == nil && new != nil }
        .sheet(item: $rawBlock) { b in
            RawMarkdownSheet(text: model.rawOf(b)) { model.commitRaw(b.id, markdown: $0) }
        }
    }

    /// Griffe (und beim Ziehen über den Bildrand die Kopie des Blocks) über der Liste.
    @ViewBuilder private var grips: some View {
        ForEach(gripIds, id: \.self) { id in
            if let rect = gripRects[id], let b = model.blocks.first(where: { $0.id == id }) {
                let y = rect.minY + (dragId == id ? dragOffset : 0)
                if dragId == id, dragLost {
                    BlockRow(block: b, number: model.listNumbers[id], first: false, model: model)
                        .frame(width: rect.width)
                        .offset(y: y)
                        .allowsHitTesting(false)
                }
                blockGutter(b).offset(x: -48, y: y)
            }
        }
    }

    /// Blöcke mit Griff: der gezogene, sonst der aktive bzw. zuletzt angetippte und der unter dem Zeiger.
    private var gripIds: [String] {
        if let dragId { return [dragId] }
        let main = model.activeId ?? touched
        return [main, hovered == main ? nil : hovered].compactMap { $0 }
    }

    /// Griff links am Block: „+“ fügt darunter einen Absatz mit „/“ ein, „⋮⋮“ verschiebt oder öffnet das Menü.
    private func blockGutter(_ b: MdBlock) -> some View {
        HStack(spacing: 2) {
            if dragId == nil {
                Button {
                    model.insertSlashBelow(b.id)
                } label: {
                    Icon("plus", size: 14)
                        .foregroundStyle(Impala.text2)
                        .frame(width: 22, height: 26)
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .accessibilityLabel("Block darunter einfügen")
            }
            grip(b)
        }
    }

    /// Griff „⋮⋮“ links vom Block (wie in der PWA): Ziehen verschiebt, Halten zeigt das Blockmenü.
    private func grip(_ b: MdBlock) -> some View {
        Text("⋮⋮")
            .font(.system(size: TextSize.xs, weight: .bold))
            .foregroundStyle(Impala.text2)
            .frame(width: 22, height: 26)
            .contentShape(Rectangle())
            .hoverEffect(.highlight)
            .contextMenu { BlockMenuItems(block: b, model: model) { rawBlock = b } }
            .gesture(
                // Bildschirmkoordinaten: Die Blöcke wandern beim Mitscrollen unter dem Finger weg.
                DragGesture(minimumDistance: 3, coordinateSpace: .global)
                    .updating($dragging) { _, on, _ in on = true }
                    .onChanged { v in
                        if dragId != b.id {
                            scrollStart = scroll.offset
                            scrolled = 0
                            dragId = b.id
                        }
                        fingerDy = v.translation.height
                        fingerY = v.location.y
                        aim()
                    }
                    .onEnded { _ in drop(b.id) }
            )
            .accessibilityLabel("Blockmenü")
    }

    /// Lücke an der Höhe `y`: vor dem ersten Block, dessen Mitte darunter liegt.
    private func gapIndex(at y: CGFloat, without id: String? = nil) -> Int {
        model.blocks.firstIndex { $0.id != id && (frames.rects[$0.id]?.midY ?? 0) > y } ?? model.blocks.count
    }

    /// Gezogener Block: Es zählt seine Mitte. Neben sich selbst bleibt er, wo er ist (keine Linie).
    private func aim() {
        guard let id = dragId, let from = model.blocks.firstIndex(where: { $0.id == id }) else { return }
        let to = gapIndex(at: (frames.rects[id]?.midY ?? 0) + dragOffset, without: id)
        let next = to == from || to == from + 1 ? nil : to
        if gap != next { gap = next }
    }

    private var lineY: CGFloat? {
        guard let gap else { return nil }
        if let b = model.blocks[safe: gap] { return frames.rects[b.id].map { $0.minY - 1 } }
        return model.blocks.last.flatMap { frames.rects[$0.id] }.map { $0.maxY + 1 }
    }

    private func drop(_ id: String) {
        withAnimation(reduceMotion ? nil : .spring(duration: 0.35, bounce: 0.2)) {
            if let gap { model.move(id, before: model.blocks[safe: gap]?.id) }
            endDrag()
        }
        touched = id
    }

    private func endDrag() {
        dragId = nil
        fingerDy = 0
        scrolled = 0
        gap = nil
        dragLost = false
    }

    /// Abgelegte Dateien kommen in die Lücke unter dem Finger.
    private func insert(_ providers: [NSItemProvider]) {
        let at = gap ?? model.blocks.count
        let after = at > 0 ? model.blocks[safe: at - 1]?.id : nil
        Task { await model.insertFiles(DroppedFile.load(providers), after: after, first: at == 0) }
    }
}
