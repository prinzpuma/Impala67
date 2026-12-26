import PhotosUI
import SwiftUI

/// Farbauswahl für die Hefte (`cover-grid` der PWA).
struct CoverPicker: View {
    @Binding var cover: String

    var body: some View {
        HStack(spacing: Space.s3) {
            ForEach(HeftCover.presets, id: \.self) { c in
                Button { withAnimation(.snappy) { cover = c } } label: {
                    RoundedRectangle(cornerRadius: Radius.xs, style: .continuous)
                        .fill(LinearGradient(colors: HeftCover.colors(c), startPoint: .topLeading, endPoint: .bottomTrailing))
                        .frame(width: 44, height: 58)
                        .overlay {
                            RoundedRectangle(cornerRadius: Radius.xs + 3, style: .continuous)
                                .strokeBorder(cover == c ? Impala.accent : .clear, lineWidth: 2.5)
                                .padding(-4)
                        }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(c)
                .accessibilityAddTraits(cover == c ? .isSelected : [])
            }
        }
        .padding(.vertical, Space.s2)
        .sensoryFeedback(.selection, trigger: cover)
    }
}

/// Foto aus der Mediathek als JPEG fürs Cover; `nil`, wenn es sich nicht lesen ließ.
private func coverData(_ item: PhotosPickerItem) async -> Data? {
    guard let data = try? await item.loadTransferable(type: Data.self) else { return nil }
    return await Task.detached(priority: .userInitiated) { CoverImages.jpeg(data) }.value
}

/// „Neues Heft“ (`openShelfHeftDialog`): Name, eigenes Bild oder Farbe.
struct NewHeftSheet: View {
    @Environment(\.dismiss) private var dismiss
    let onCreate: (String, String, Data?) -> Void
    @State private var title = "Neues Heft"
    @State private var cover = HeftCover.presets[0]
    @State private var photo: PhotosPickerItem?
    @State private var image: Data?
    @State private var thumb: UIImage?

    var body: some View {
        NavigationStack {
            Form {
                Section("Name") { TextField("Heftname", text: $title) }
                Section {
                    HStack(spacing: Space.s4) {
                        if let thumb {
                            Image(uiImage: thumb)
                                .resizable()
                                .scaledToFill()
                                .frame(width: 58, height: 78)
                                .clipShape(UnevenRoundedRectangle(topLeadingRadius: 3, bottomLeadingRadius: 3, bottomTrailingRadius: 8, topTrailingRadius: 8, style: .continuous))
                        }
                        PhotosPicker(selection: $photo, matching: .images) {
                            Label(image == nil ? "Eigenes Bild wählen" : "Anderes Bild", systemImage: "photo")
                        }
                        if image != nil {
                            Spacer()
                            Button("Entfernen", role: .destructive) { withAnimation(.snappy) { image = nil; thumb = nil } }
                        }
                    }
                } header: {
                    Text("Eigenes Cover")
                } footer: {
                    Text("Ein eigenes Bild füllt das ganze Cover und hat Vorrang vor der Farbe.")
                }
                Section("Farbe") { CoverPicker(cover: $cover) }
            }
            .navigationTitle("Neues Heft")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Heft erstellen") {
                        let t = title.trimmingCharacters(in: .whitespaces)
                        onCreate(t.isEmpty ? "Neues Heft" : t, cover, image)
                        dismiss()
                    }
                }
            }
            .onChange(of: photo) { _, item in
                guard let item else { return }
                Task {
                    let data = await coverData(item)
                    photo = nil
                    guard let data else { return }
                    withAnimation(.snappy) {
                        image = data
                        thumb = UIImage(data: data)
                    }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}

/// „Heftoptionen“ (`openLibCoverPicker`): großes Cover-Vorschaubild, eigenes Bild als erste Wahl,
/// darunter Farbe, Ordner, Archivieren und Papierkorb.
// funktion: heft.mehr-menue
struct HeftOptionsSheet: View {
    @Environment(ImpalaStore.self) private var store
    @Environment(ShellModel.self) private var shell
    @Environment(\.dismiss) private var dismiss
    let page: PageSummary
    @State private var cover = ""
    @State private var coverImg: String?
    @State private var photo: PhotosPickerItem?
    @State private var busy = false
    @State private var failed = false

    private var preview: PageSummary {
        var p = page
        p.cover = cover
        p.coverImg = coverImg
        return p
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    HStack(alignment: .center, spacing: Space.s6) {
                        NotebookCover(page: preview, height: 172)
                            .frame(width: 126)
                            .overlay { if busy { ProgressView().tint(.white) } }
                        VStack(alignment: .leading, spacing: Space.s3) {
                            Text(coverImg == nil
                                 ? "Ein eigenes Bild füllt das ganze Cover – so erkennst du das Heft im Regal sofort."
                                 : "Dein Bild ist das Cover dieses Hefts.")
                                .font(.system(size: TextSize.sm))
                                .foregroundStyle(Impala.text2)
                                .fixedSize(horizontal: false, vertical: true)
                            PhotosPicker(selection: $photo, matching: .images) {
                                Label(coverImg == nil ? "Eigenes Bild wählen" : "Anderes Bild wählen", systemImage: "photo")
                            }
                            .buttonStyle(.glassProminent)
                            .disabled(busy)
                            if coverImg != nil {
                                Button("Bild entfernen", role: .destructive) { setColor(cover) }
                                    .buttonStyle(.borderless)
                            }
                        }
                    }
                    .padding(.vertical, Space.s2)
                } header: {
                    Text("Eigenes Cover")
                }
                Section {
                    CoverPicker(cover: Binding(get: { coverImg == nil ? cover : "" }, set: { setColor($0) }))
                    Button("Farbe zurücksetzen") { setColor("") }
                        .disabled(cover.isEmpty && coverImg == nil)
                } header: {
                    Text(coverImg == nil ? "Farbe" : "Oder eine Farbe")
                } footer: {
                    Text("Aus der Farbe entsteht für jedes Heft ein eigenes Muster.")
                }
                Section("Bild suchen") {
                    CoverImageSearch(pageId: page.id, title: page.title) { id in
                        withAnimation(.snappy) {
                            coverImg = id
                            cover = ""
                        }
                    }
                    .padding(.vertical, Space.s1)
                }
                Section("Ordner") {
                    let folders = store.core.heftFolders(parentId: nil)
                    Picker("In Ordner verschieben", selection: Binding(get: { "" }, set: { target in
                        if !target.isEmpty {
                            _ = attempt("heftMoveToFolder", { try store.core.heftMoveToFolder(heftId: page.id, folderId: target == "root" ? nil : target, order: nil) })
                            dismiss()
                        }
                    })) {
                        Text("Auswählen…").tag("")
                        Text("Hauptbereich (kein Ordner)").tag("root")
                        ForEach(folders, id: \.id) { f in Text(f.title).tag(f.id) }
                    }
                }
                Section {
                    Button { archive() } label: { Label { Text("Archivieren") } icon: { Image("i-archive").renderingMode(.template) } }
                    Button(role: .destructive) { trash() } label: { Label { Text("In Papierkorb") } icon: { Image("i-trash").renderingMode(.template) } }
                }
            }
            .navigationTitle("Heftoptionen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .confirmationAction) { Button("Fertig") { dismiss() } } }
            .onAppear {
                cover = page.cover
                coverImg = page.coverImg
            }
            .onChange(of: photo) { _, item in
                guard let item else { return }
                Task { await useImage(item) }
            }
            .alert("Bild konnte nicht als Cover gesetzt werden.", isPresented: $failed) { Button("OK", role: .cancel) {} }
        }
        .presentationDetents([.large])
    }

    /// Farbe wählen (leer = keine): ein eigenes Bild entfällt dabei wie in der PWA (`data-libcoverset`).
    private func setColor(_ c: String) {
        withAnimation(.snappy) {
            cover = c
            coverImg = nil
        }
        try? store.core.setPageCover(id: page.id, cover: c.isEmpty ? nil : c)
    }

    private func useImage(_ item: PhotosPickerItem) async {
        busy = true
        defer {
            busy = false
            photo = nil
        }
        guard let data = await coverData(item),
              let id = attempt("setCoverImage", { try store.core.setCoverImage(pageId: page.id, bytes: data, mime: "image/jpeg", name: "Cover.jpg") })
        else {
            failed = true
            return
        }
        withAnimation(.snappy) {
            coverImg = id
            cover = ""
        }
    }

    private func archive() {
        shell.close(page.id)
        attempt("archivePage", { try store.core.archivePage(id: page.id) })
        dismiss()
    }

    private func trash() {
        shell.close(page.id)
        attempt("trashPage", { try store.core.trashPage(id: page.id) })
        dismiss()
    }
}
