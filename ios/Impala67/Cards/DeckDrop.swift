import SwiftUI

// funktion: shell.ziehen-ordnen
/// Stapel per Ziehen ordnen (Stapel-Ziehen in app-sidebar-events.js, `DeskDecks.kt`).
extension CardsModel {
    /// Gezogenen Stapel ablegen: davor/danach ordnet Geschwister, Mitte macht ihn zum Unterstapel,
    /// `target` nil (freie Fläche) holt ihn auf die oberste Ebene. Liefert, ob sich etwas geändert hat.
    func drop(_ moved: String, onto target: String?, zone: DropZone, core: ImpalaCore) -> Bool {
        guard let target else { return Deck.parent(moved).isEmpty ? false : move(moved, into: nil, core: core) }
        if zone == .into {
            // „Standard“ nimmt keine Unterstapel auf und bleibt selbst oben; schon dort: nichts zu tun.
            guard target != Deck.standard, moved != Deck.standard, !Self.inTree(target, of: moved), Deck.parent(moved) != target else { return false }
            return move(moved, into: target, core: core)
        }
        // Ordnen gilt je Ebene: Das Ziel muss ein Geschwister sein.
        let parent = Deck.parent(target)
        guard moved != target, Deck.parent(moved) == parent else { return false }
        var names = (overview?.decks ?? []).map(\.name).filter { Deck.parent($0) == parent && $0 != moved }
        guard let i = names.firstIndex(of: target) else { return false }
        names.insert(moved, at: zone == .before ? i : i + 1)
        return succeeds { try core.reorderDecks(names: names) }
    }

    private func move(_ name: String, into target: String?, core: ImpalaCore) -> Bool {
        succeeds {
            let to = try core.moveDeck(name: name, target: target)
            follow(from: name, to: to)
            // Aufklappen, damit der Stapel an seinem neuen Platz zu sehen ist.
            if let target { attempt("setTreeOpen", { try core.setTreeOpen(key: "deck:" + target, open: true) }) }
        }
    }

    /// Die offene Ansicht folgt dem neuen Namen eines Stapels, auch wenn sie einen seiner Unterstapel zeigt.
    func follow(from: String, to: String) {
        guard let d = view.deck, Self.inTree(d, of: from) else { return }
        let deck = to + d.dropFirst(from.count)
        switch view {
        case .review(_, let practice): view = .review(deck: deck, practice: practice)
        case .stats: view = .stats(deck: deck)
        case .browse(_, let card): view = .browse(deck: deck, card: card)
        case .decks, .archive: break
        }
    }

    private static func inTree(_ name: String, of root: String) -> Bool {
        name == root || name.hasPrefix(root + Deck.sep)
    }

    private func succeeds(_ block: () throws -> Void) -> Bool {
        var ok = false
        run { try block(); ok = true }
        return ok
    }
}
