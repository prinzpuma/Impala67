import SwiftUI
import UIKit

/// Codeblock mit Sprache (antippen ändert sie), farbigem Code und Kopier-Knopf (app.js: Haken für einen
/// Moment nach dem Kopieren).
/// Mermaid und SVG zeigen die Grafik; beim Bearbeiten Code mit Live-Vorschau darunter (350 ms).
// funktion: editor.code-hervorhebung
struct CodeBlockView: View {
    let block: MdBlock
    let language: String
    let text: String
    let editing: Bool
    let model: NoteModel
    @State private var copied = false
    @State private var askLanguage = false
    @State private var draft = ""

    var body: some View {
        let diagram = diagramKind(language)
        // Um beide Ansichten herum: Die Abfrage nimmt dem Eingabefeld den Fokus, der Block wechselt dabei in die Anzeige.
        Group {
            if let diagram, !editing {
                RichBlock(kind: diagram, source: text)
                    .padding(.vertical, Space.s1)
                    .contentShape(Rectangle())
                    .onTapGesture { if !model.isReadOnly { model.activate(block.id, at: nil) } }
            } else {
                panel(diagram)
            }
        }
        .alert("Sprache", isPresented: $askLanguage) {
            TextField("text", text: $draft).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Übernehmen") { model.setCodeLanguage(block.id, draft) }
            Button("Abbrechen", role: .cancel) {}
        }
    }

    @ViewBuilder private var languageLabel: some View {
        let label = Text(language.isEmpty ? "text" : language).font(.system(size: TextSize.xs)).foregroundStyle(Impala.text2)
        if model.isReadOnly {
            label
        } else {
            Button {
                draft = language.isEmpty ? "javascript" : language
                askLanguage = true
            } label: {
                label.frame(minHeight: 22).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Sprache ändern")
        }
    }

    private func panel(_ diagram: RichKind?) -> some View {
        let font = BlockFont.of(block)
        return VStack(alignment: .leading, spacing: Space.s1) {
            HStack {
                languageLabel
                Spacer()
                if !editing {
                    Button {
                        UIPasteboard.general.string = text
                        withAnimation(.snappy) { copied = true }
                        model.showToast("Code kopiert.")
                    } label: {
                        Icon(copied ? "check" : "copy", size: 14).foregroundStyle(Impala.text2)
                            .contentTransition(.opacity)
                            .frame(width: 26, height: 22)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Code kopieren")
                    .sensoryFeedback(.success, trigger: copied) { _, now in now }
                }
            }
            if editing {
                BlockInput(block: block, color: Impala.text, model: model)
                if let diagram {
                    RichBlock(kind: diagram, source: text, debounce: .milliseconds(350)).padding(.top, Space.s2)
                }
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    Text(highlightedCode(text.isEmpty ? " " : text, language: language))
                        .font(font.font).lineSpacing(font.lineSpacing).foregroundStyle(Impala.text)
                        .fixedSize()
                }
                .contentShape(Rectangle())
                .onTapGesture { if !model.isReadOnly { model.activate(block.id, at: nil) } }
            }
        }
        .padding(.horizontal, Space.s4).padding(.vertical, 10)
        .background(Impala.surface, in: RoundedRectangle(cornerRadius: Radius.sm))
        .overlay(RoundedRectangle(cornerRadius: Radius.sm).strokeBorder(Impala.edgeSoft))
        .padding(.vertical, Space.s1)
        .task(id: copied) {
            guard copied else { return }
            try? await Task.sleep(for: .seconds(1.5))
            withAnimation(.snappy) { copied = false }
        }
    }
}
