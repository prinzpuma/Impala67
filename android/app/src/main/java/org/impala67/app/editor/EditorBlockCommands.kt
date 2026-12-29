package org.impala67.app.editor

import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.launch
import org.impala67.app.notes.pageTitle
import uniffi.impala_ffi.MdBlockKind
import uniffi.impala_ffi.MdCommand
import uniffi.impala_ffi.MdFocus
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.SlashCommand
import uniffi.impala_ffi.markdownPlainText

/** Slash-Befehl gewählt. Was mit dem Text passiert, regelt der Kern; hier folgt nur, was die App dazutut. */
internal fun EditorViewModel.applySlash(id: String, q: SlashQuery, cmd: SlashCommand, menus: EditorMenus) {
    val focus = runMenu(MdCommand.Slash(id, cmd.key, q.end.toUInt(), q.query.length.toUInt()))
    when (cmd.key) {
        "link" -> if (focus is MdFocus.Text) menus.links.open(id, "", focus.offset.toInt())
        "heft" -> insertHeft(id)
        "image" -> menus.pick(id, MediaKind.Image)
        "pdf" -> menus.pick(id, MediaKind.Pdf)
        "file" -> menus.pick(id, MediaKind.File)
    }
}

internal fun EditorViewModel.setTextAt(id: String, text: String, caret: Int) {
    mutate(true) { list -> list.map { if (it.id == id) it.withText(text) else it } }
    activate(id, EditMode.Text, caret)
}

/** „[[suche“ vor dem Caret wird zu `[Titel](#id)`, Text dahinter bleibt. */
internal fun EditorViewModel.applyLink(id: String, q: LinkQuery, page: PageSummary) {
    runMenu(MdCommand.Link(id, q.end.toUInt(), page.id, pageTitle(page)))
}

/** Plus im Griff: neuer Absatz mit „/“ darunter, das Slash-Menü öffnet sofort. */
internal fun EditorViewModel.insertSlashBelow(id: String, menus: EditorMenus) {
    val focus = runMenu(MdCommand.SlashBelow(id))
    if (focus is MdFocus.Text) menus.slash.open(focus.id, "", 1)
}

// ---- Blockmenü (editor-menus.js `openBlockMenu`, Aktionen in editor.js) ----

/** „Umwandeln in“ (Ziele: `mdTurnTargets`); nichts geht verloren, siehe `turn_into` im Kern. */
internal fun EditorViewModel.turnInto(id: String, target: String) { runMenu(MdCommand.TurnInto(id, target)) }

/** Farbe setzen: Text- und Hintergrundfarbe schließen sich aus; [name] `null` entfernt beide. */
internal fun EditorViewModel.setBlockColor(id: String, name: String?, background: Boolean) {
    if (name != null) lastBlockColor = name to background
    run(MdCommand.Color(id, name, background), moveFocus = false)
}

/** Letzte Farbe auf den ganzen Block anwenden (Menü „Farbe wiederholen“). */
internal fun EditorViewModel.repeatBlockColor(id: String) =
    setBlockColor(id, lastBlockColor.first, lastBlockColor.second)

/** Strg+Shift+H: letzte Farbe auf den markierten Text (`colorWrap` in web/editor.js), ohne Auswahl auf den Block. */
internal fun EditorViewModel.repeatColor(id: String) {
    val (name, background) = lastBlockColor
    if (selectionStart == selectionEnd || name == null) repeatBlockColor(id)
    else formatInline(if (background) "{bg-$name}" else "{$name}", "{/}")
}

/** Kopie direkt darunter; auch verschachtelte Blöcke bekommen neue IDs. */
internal fun EditorViewModel.duplicateBlock(id: String) { run(MdCommand.Duplicate(id)) }

internal fun EditorViewModel.deleteBlock(id: String) { run(MdCommand.Delete(id), moveFocus = false) }

/** „Lernkarte erstellen“: Klartext des Blocks als Vorderseite, Rückseite leer, mit Verweis auf die Seite. */
internal suspend fun EditorViewModel.cardFromBlock(id: String): Boolean {
    val b = blocks.firstOrNull { it.id == id } ?: return false
    val front = markdownPlainText(b.text())
    store.write { it.createCard(front, "", null, pageId) }
    return true
}

// ---- Medien ----

/**
 * Neuer Bild-/Dateiblock hinter [afterId] (`insertFileBlock`): ein leerer Textblock wird ersetzt. Liefert
 * die ID des neuen Blocks, damit mehrere Dateien der Reihe nach folgen.
 */
internal fun EditorViewModel.insertMediaBlock(afterId: String?, kind: MdBlockKind): String {
    val nb = newBlock(kind)
    if (afterId == null || !run(MdCommand.Insert(afterId, nb), moveFocus = false)) mutate(true) { it + nb }
    if (active?.id == afterId) clearActive()
    return nb.id
}

/** Slash „Heft“: neues Heft als Unterseite anlegen und dahinter einbetten. */
private fun EditorViewModel.insertHeft(afterId: String) {
    viewModelScope.launch {
        val heftId = runCatching { store.write { it.createHeft("Heft", pageId, null) } }.getOrNull() ?: return@launch
        run(MdCommand.Insert(afterId, newBlock(MdBlockKind.Heft(heftId))), moveFocus = false)
    }
}
