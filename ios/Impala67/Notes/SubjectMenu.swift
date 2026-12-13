import SwiftUI

/// Untermenü „Fach ›“ im Seiten-⋯ wie `pageMenuGroups`/`subjectPanel` in render.js: Automatisch (mit
/// erkanntem Fach), die Fächer, „Übersicht (Sammelseite)“ und „Sonstiges“. Gilt auch für alle
/// Unterseiten. Erkennung im Kern (`impala-fach`), erst gelesen, wenn das Menü aufgebaut wird.
struct SubjectMenu: View {
    let pageId: String
    @Environment(ImpalaStore.self) private var store

    private static let subjects = knownSubjects()

    var body: some View {
        let _ = store.pageMetaRevision
        let info = store.core.pageSubject(id: pageId)
        Menu {
            Section("Gilt auch für alle Unterseiten.") {
                option("Automatisch (\(info?.automatic ?? "…"))", value: nil, chosen: info?.chosen)
            }
            Section {
                ForEach(Self.subjects, id: \.self) { option($0, value: $0, chosen: info?.chosen) }
                option("\(overviewSubject()) (Sammelseite)", value: overviewSubject(), chosen: info?.chosen)
                option(defaultSubject(), value: defaultSubject(), chosen: info?.chosen)
            }
        } label: {
            Label { Text("Fach"); Text(info?.name ?? "") } icon: { Image("i-graduation").renderingMode(.template) }
        }
    }

    private func option(_ label: String, value: String?, chosen: String?) -> some View {
        Button {
            if value != chosen { attempt("setPageSubject", { try store.core.setPageSubject(id: pageId, subject: value) }) }
        } label: {
            if value == chosen { Label(label, systemImage: "checkmark") } else { Text(label) }
        }
    }
}
