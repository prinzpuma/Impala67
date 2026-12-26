import SwiftUI

/// Schwebende Block-Leiste (Werkzeugleiste der Android-App): Verlauf, Inline-Formate, Blocktyp, Einzug,
/// Löschen, Fertig. Die Markierung des aktuellen Typs gleitet beim Umwandeln. Wird es zu eng
/// (Split View), wandern Formate und Typen in Menüs.
struct BlockBar: View {
    let model: NoteModel
    @Namespace private var ns

    var body: some View {
        ViewThatFits(in: .horizontal) {
            bar(compact: false)
            bar(compact: true)
        }
        .padding(.horizontal, Space.s3)
        .sensoryFeedback(.selection, trigger: model.activeBlock?.type)
    }

    private func bar(compact: Bool) -> some View {
        let block = model.activeBlock
        let current = block?.type
        let isList = [BlockType.bullet, .number, .todo].contains { $0 == current }
        let inline = block.map { $0.isText && !$0.isCode } ?? false
        return HStack(spacing: 2) {
            BarIcon(icon: "undo", label: "Rückgängig", enabled: model.canUndo) { model.undo() }
            BarIcon(icon: "redo", label: "Wiederholen", enabled: model.canRedo) { model.redo() }
            separator
            if compact {
                Menu {
                    ForEach(InlineFormat.allCases, id: \.self) { f in Button(f.label) { model.format(f) } }
                    Button("Link einfügen") { model.askLink() }
                } label: { glyph("Aa", active: false) }
                .disabled(!inline)
                Menu {
                    ForEach(BlockType.allCases, id: \.self) { t in Button(t.label) { model.convert(t) } }
                } label: { glyph(current?.glyph ?? "T", active: true) }
                .disabled(current == nil)
            } else {
                formatButton(.bold, Text("B").bold(), enabled: inline)
                formatButton(.italic, Text("I").italic(), enabled: inline)
                formatButton(.underline, Text("U").underline(), enabled: inline)
                formatButton(.strike, Text("S").strikethrough(), enabled: inline)
                formatButton(.code, Text("`").monospaced(), enabled: inline)
                BarIcon(icon: "marker", label: InlineFormat.highlight.label, enabled: inline) { model.format(.highlight) }
                BarIcon(icon: "link", label: "Link einfügen", enabled: inline) { model.askLink() }
                separator
                ForEach(BlockType.allCases, id: \.self) { t in
                    Button {
                        withAnimation(.snappy(duration: 0.25)) { model.convert(t) }
                    } label: {
                        glyph(t.glyph, active: current == t, mono: t == .code)
                    }
                    .buttonStyle(.plain)
                    .disabled(current == nil)
                    .accessibilityLabel(t.label)
                }
            }
            separator
            BarIcon(icon: "chevron-left", label: "Ausrücken", enabled: isList) { model.indent(-1) }
            BarIcon(icon: "chevron-right", label: "Einrücken", enabled: isList) { model.indent(1) }
            BarIcon(icon: "trash", label: "Block löschen", tint: Impala.danger) { model.deleteActive() }
            separator
            BarIcon(icon: "check", label: "Fertig") { model.endEditing() }
        }
        .padding(.horizontal, Space.s2)
        .padding(.vertical, 6)
        .impalaGlass(interactive: true)
        .fixedSize()
    }

    private func glyph(_ s: String, active: Bool, mono: Bool = false) -> some View {
        Text(s)
            .font(.system(size: TextSize.base, weight: .semibold, design: mono ? .monospaced : .default))
            .foregroundStyle(active ? Impala.accent : Impala.text)
            .frame(minWidth: 34, minHeight: 34)
            .background {
                if active { Capsule().fill(Impala.activeTint).matchedGeometryEffect(id: "type", in: ns) }
            }
            .contentShape(Capsule())
    }

    private func formatButton(_ f: InlineFormat, _ label: Text, enabled: Bool) -> some View {
        Button { model.format(f) } label: {
            label.font(.system(size: TextSize.md)).foregroundStyle(Impala.text)
                .frame(width: 30, height: 34).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.35)
        .accessibilityLabel(f.label)
    }

    private var separator: some View {
        Rectangle().fill(Impala.edge).frame(width: 1, height: 20).padding(.horizontal, Space.s1)
    }
}

private struct BarIcon: View {
    let icon: String
    let label: String
    var enabled = true
    var tint: Color = Impala.text
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Icon(icon, size: 16)
                .foregroundStyle(tint)
                .frame(width: 34, height: 34)
                .contentShape(Circle())
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.35)
        .accessibilityLabel(label)
    }
}
