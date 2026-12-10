import PencilKit
import UIKit

/// Gemeinsamer Rückgängig-/Wiederholen-Stapel auf Basis der Kern-Operationen (`HeftEdit.undo` → `heftApplyOps`).
/// Wird ausschließlich auf der seriellen `writer`-Warteschlange verändert, sodass offene Schreibvorgänge
/// und Undo/Redo immer streng geordnet ablaufen.
final class HeftUndoStack: @unchecked Sendable {
    private static let maxSteps = 100
    private var undoSteps: [[String]] = []
    private var redoSteps: [[String]] = []

    var flags: (canUndo: Bool, canRedo: Bool) { (!undoSteps.isEmpty, !redoSteps.isEmpty) }

    func push(_ ops: [String]) -> (canUndo: Bool, canRedo: Bool) {
        let nonEmpty = ops.filter { !$0.isEmpty && $0 != "[]" }
        guard !nonEmpty.isEmpty else { return flags }
        undoSteps.append(nonEmpty)
        if undoSteps.count > Self.maxSteps { undoSteps.removeFirst(undoSteps.count - Self.maxSteps) }
        redoSteps.removeAll()
        return flags
    }

    func popUndo() -> [String]? { undoSteps.popLast() }
    func popRedo() -> [String]? { redoSteps.popLast() }

    func pushRedo(_ ops: [String]) {
        let nonEmpty = ops.filter { !$0.isEmpty && $0 != "[]" }
        if !nonEmpty.isEmpty { redoSteps.append(nonEmpty) }
    }

    func pushUndoFromRedo(_ ops: [String]) {
        let nonEmpty = ops.filter { !$0.isEmpty && $0 != "[]" }
        if !nonEmpty.isEmpty { undoSteps.append(nonEmpty) }
    }
}

/// Rückgängig und Wiederholen über den Rust-Kern (gilt einheitlich für Striche, Formen, Radierer,
/// Lasso, Bilder und Textfelder).
extension HeftCanvas.Coordinator {
    func recordUndo(_ opsJson: String) {
        recordUndoBatch([opsJson])
    }

    func recordUndoBatch(_ ops: [String]) {
        let filtered = ops.filter { !$0.isEmpty && $0 != "[]" }
        guard !filtered.isEmpty else { return }
        let undoLog = undoLog
        writer.async {
            let flags = undoLog.push(filtered)
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.applyUndoFlags(flags) }
            }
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

    func applyUndoFlags(_ flags: (canUndo: Bool, canRedo: Bool)) {
        guard let link else { return }
        if link.canUndo != flags.canUndo { link.canUndo = flags.canUndo }
        if link.canRedo != flags.canRedo { link.canRedo = flags.canRedo }
    }

    private func applyUndoStep(isRedo: Bool) {
        endInline()
        flushErase()
        // Erst alle wartenden Stiftstriche und Batch-Änderungen in den Kern (und auf den Undo-Stapel).
        commitPending()
        flush()
        let (core, pageId, undoLog) = (core, pageId, undoLog)
        writer.async {
            guard let step = isRedo ? undoLog.popRedo() : undoLog.popUndo() else {
                let flags = undoLog.flags
                DispatchQueue.main.async { [weak self] in
                    MainActor.assumeIsolated { self?.applyUndoFlags(flags) }
                }
                return
            }
            var inverse: [String] = []
            for op in step.reversed() {
                if let edit = attempt("heftApplyOps", { try core.heftApplyOps(pageId: pageId, opsJson: op) }) {
                    inverse.append(edit.undo)
                }
            }
            if isRedo {
                undoLog.pushUndoFromRedo(inverse)
            } else {
                undoLog.pushRedo(inverse)
            }
            let flags = undoLog.flags
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated {
                    guard let self else { return }
                    self.canvas?.undoManager?.removeAllActions()
                    self.clearLasso()
                    self.clearSelection()
                    self.applyUndoFlags(flags)
                    self.reloadLoaded()
                }
            }
        }
    }
}
