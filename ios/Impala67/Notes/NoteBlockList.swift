import SwiftUI

/// Bildschirm-Rahmen der Blöcke (Zeilen-Positionen fürs Ziehen; ändert keine Ansicht).
private final class BlockFrames {
    var rects: [String: CGRect] = [:]
}

/// Blöcke einer Notiz untereinander, mit Griff zum Verschieben und Mehrfachauswahl.
struct NoteBlockList: View {
    let model: NoteModel
    @Environment(\.accessibilityReduceMotion) private var systemReduceMotion
    private var reduceMotion: Bool { systemReduceMotion || AppMotion.isReduced }
    @State private var frames = BlockFrames()
    @State private var dragId: String?
    @State private var dragOffset: CGFloat = 0
    /// Fällt auch dann zurück, wenn das System das Ziehen abbricht (Scrollen, zweiter Finger); `onEnded` kommt dann nicht.
    @GestureState private var dragging = false
    @State private var hovered: String?
    @State private var rawBlock: MdBlock?

    var body: some View {
        let numbers = model.listNumbers
        return VStack(alignment: .leading, spacing: 2) {
            ForEach(Array(model.blocks.enumerated()), id: \.element.id) { i, b in
                BlockRow(block: b, number: numbers[b.id], first: i == 0, model: model)
                    .equatable()
                    .overlay(alignment: .topLeading) {
                        if dragId == b.id || (dragId == nil && (model.activeId == b.id || hovered == b.id)) {
                            blockGutter(b).offset(x: -48)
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
        .onChange(of: dragging) { _, on in
            // Abgebrochen: Block zurücklegen, sonst bliebe er versetzt und kein Griff erschiene mehr.
            if !on, dragId != nil {
                dragId = nil
                dragOffset = 0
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
                DragGesture(minimumDistance: 3, coordinateSpace: .named("blocks"))
                    .updating($dragging) { _, on, _ in on = true }
                    .onChanged { v in
                        dragId = b.id
                        dragOffset = v.translation.height
                    }
                    .onEnded { v in drop(b.id, by: v.translation.height) }
            )
            .accessibilityLabel("Blockmenü")
    }

    /// Losgelassen: vor den ersten Block setzen, dessen Mitte unter der neuen Mitte liegt.
    private func drop(_ id: String, by dy: CGFloat) {
        let y = (frames.rects[id]?.midY ?? 0) + dy
        let target = model.blocks.firstIndex { $0.id != id && (frames.rects[$0.id]?.midY ?? 0) > y } ?? model.blocks.count
        withAnimation(reduceMotion ? nil : .spring(duration: 0.35, bounce: 0.2)) {
            model.move(id, to: target)
            dragId = nil
            dragOffset = 0
        }
    }
}
