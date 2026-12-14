package org.impala67.app.editor

import uniffi.impala_ffi.MdShortcutType
import uniffi.impala_ffi.mdShortcutType

/** Ergebnis eines Markdown-Kürzels: Blocktyp und bei „[x] “ ein schon abgehaktes To-do. */
internal data class Shortcut(val type: BlockType, val checked: Boolean = false)

/**
 * Blocktyp für ein Markdown-Kürzel am Blockanfang (TRANSFORMS in web/editor.js). [prefix] ist der
 * Text bis zum Caret; nur das volle Kürzel zählt, z. B. "# " oder "1. ".
 */
internal fun shortcutType(prefix: String): Shortcut? {
    val res = mdShortcutType(prefix) ?: return null
    if (res.rest.isNotEmpty()) return null
    return when (val t = res.shortcutType) {
        MdShortcutType.H1 -> Shortcut(BlockType.H1)
        MdShortcutType.H2 -> Shortcut(BlockType.H2)
        MdShortcutType.H3 -> Shortcut(BlockType.H3)
        MdShortcutType.Bullet -> Shortcut(BlockType.Bullet)
        MdShortcutType.Number -> Shortcut(BlockType.Number)
        is MdShortcutType.Todo -> Shortcut(BlockType.Todo, t.checked)
        MdShortcutType.Quote -> Shortcut(BlockType.Quote)
        MdShortcutType.Code -> null
    }
}

// funktion: editor.live-kuerzel
/**
 * Live-Kürzel für den ganzen Blocktext (`handleLiveTriggers` in web/editor.js): „---“ wird
 * Trennlinie, „$$“ Formel, „```sprache“ Codeblock – letzteres nur mit dem Caret am Ende und ohne
 * Leerraum dahinter, damit drei Backticks vor bestehendem Text ihn nicht zur „Sprache“ machen.
 */
internal fun isLiveShortcut(text: String, upto: String): Boolean =
    text == "---" || text == "$$" ||
        (upto == text && text.startsWith("```") && text.drop(3).none { it.isWhitespace() || it == '`' })
