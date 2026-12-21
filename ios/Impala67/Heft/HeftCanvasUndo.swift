import PencilKit
import UIKit

/// Rückgängig und Wiederholen über den gemeinsamen Rust-Kern-Stapel (`heftUndo`/`heftRedo`).
/// Alle Aufrufe laufen auf der seriellen `writer`-Warteschlange, sodass offene Schreibvorgänge
/// und Undo/Redo immer streng geordnet ablaufen.
extension HeftCanvas.Coordinator {
    func refreshUndoState() {
        let (core, pageId) = (core, pageId)
        writer.async {
            let state = core.heftUndoState(pageId: pageId)
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.applyUndoState(state) }
            }
        }
    }

    func clearUndo() {
        let (core, pageId) = (core, pageId)
        writer.async {
            core.heftClearUndo(pageId: pageId)
        }
    }

    func undo() {
        applyUndoStep(isRedo: false)
    }

    func redo() {
        applyUndoStep(isRedo: true)
    }

    @objc func handleUndoTap(_ gesture: UITapGestureRecognizer) {
        guard gesture.state == .ended else { return }
        undo()
    }

    @objc func handleRedoTap(_ gesture: UITapGestureRecognizer) {
        guard gesture.state == .ended else { return }
        redo()
    }

    func applyUndoState(_ state: HeftUndoState) {
        guard let link else { return }
        if link.canUndo != state.canUndo { link.canUndo = state.canUndo }
        if link.canRedo != state.canRedo { link.canRedo = state.canRedo }
    }

    private func applyUndoStep(isRedo: Bool) {
        endInline()
        flushErase()
        // Erst alle wartenden Stiftstriche und Batch-Änderungen in den Kern (und auf den Undo-Stapel).
        commitPending()
        flush()
        let (core, pageId) = (core, pageId)
        writer.async {
            let result = attempt(isRedo ? "heftRedo" : "heftUndo") {
                isRedo ? try core.heftRedo(pageId: pageId) : try core.heftUndo(pageId: pageId)
            }
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    guard let result else {
                        self.refreshUndoState()
                        return
                    }
                    self.applyUndoState(HeftUndoState(canUndo: result.canUndo, canRedo: result.canRedo))
                    guard result.changed else { return }
                    self.canvas?.undoManager?.removeAllActions()
                    self.clearLasso()
                    self.clearSelection()
                    if result.structural {
                        self.onStructureChanged?()
                    } else if result.touchedPages.isEmpty {
                        self.reloadLoaded()
                    } else {
                        let near = self.visibleRange().map { Set(self.clamped($0.lowerBound - 2, $0.upperBound + 2)) } ?? []
                        let targets = result.touchedPages.filter { self.loaded[$0] != nil || near.contains($0) }
                        if !targets.isEmpty { self.load(targets, force: true) }
                    }
                }
            }
        }
    }
}
