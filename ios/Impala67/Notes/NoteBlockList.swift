import SwiftUI
import UniformTypeIdentifiers

/// Bildschirm-Rahmen der Blöcke (Zeilen-Positionen fürs Ziehen; ändert keine Ansicht).
private final class BlockFrames {
    var rects: [String: CGRect] = [:]
}

/// Blöcke einer Notiz untereinander, mit Griff zum Verschieben, Ablegen von Dateien und Mehrfachauswahl.
// funktion: editor.bloecke-ziehen
struct NoteBlockList: View {
    let model: NoteModel
    let scroll: NoteScroll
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

    var body: some View {
        let numbers = model.listNumbers
        return VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(model.blocks.enumerated()), id: \.element.id) { i, b in
                BlockRow(block: b, number: numbers[b.id], first: i == 0, model: model)
                    .equatable()
                    .overlay(alignment: .topLeading) {
                        if dragId == b.id || (dragId == nil && showsGutter(b.id)) {
                            blockGutter(b).offset(x: -48)
                        } else if dragId == nil {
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
                    .onHover { inside in
                        if inside { hovered = b.id } else if hovered == b.id { hovered = nil }
                    }
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .named("blocks")) } action: { frames.rects[b.id] = $0 }
                    .offset(y: dragId == b.id ? dragOffset : 0)
                    .scaleEffect(dragId == b.id ? 1.01 : 1, anchor: .leading)
                    .shadow(color: .black.opacity(dragId == b.id ? 0.12 : 0), radius: 10, y: 4)
                    .zIndex(dragId == b.id ? 1 : 0)
                    .transition(.opacity.combined(with: .offset(y: -6)))
            }
        }
        .coordinateSpace(.named("blocks"))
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

    private func showsGutter(_ id: String) -> Bool {
        model.activeId == id || hovered == id || (model.activeId == nil && touched == id)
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
    }

    /// Abgelegte Dateien kommen in die Lücke unter dem Finger.
    private func insert(_ providers: [NSItemProvider]) {
        let at = gap ?? model.blocks.count
        let after = at > 0 ? model.blocks[safe: at - 1]?.id : nil
        Task { await model.insertFiles(DroppedFile.load(providers), after: after, first: at == 0) }
    }
}
