package org.impala67.app.editor

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.TextStyle
import org.impala67.app.core.ImpalaStore
import org.impala67.app.ui.theme.ImpalaColors
import uniffi.impala_ffi.MdBlock

/**
 * Alles, was die Block-Darstellung von außen braucht. Ohne Editor-Felder (nur [store]/[onLink]) ist
 * sie reine Anzeige ([MarkdownView]); der Editor ergänzt Tippen, Auswahl und Rohtext-Bearbeitung.
 */
@Immutable
internal class ReadContext(
    val store: ImpalaStore?,
    val onLink: (String) -> Unit,
    val onOpenPage: ((String) -> Unit)? = null,
    val selectedId: String? = null,
    val editingId: String? = null,
    val onTap: ((MdBlock) -> Unit)? = null,
    val onEditRaw: ((MdBlock) -> Unit)? = null,
    val onToggleTodo: ((String) -> Unit)? = null,
    /** Toggle auf-/zuklappen und den Zustand in der Seite speichern (auch verschachtelt, wie die PWA). */
    val onToggleOpen: ((String) -> Unit)? = null,
    /** Tabellenzellen direkt bearbeiten (editor-table.js): neue Zeilen des Blocks mit dieser ID. */
    val onTableEdit: ((String, List<List<String>>) -> Unit)? = null,
    /** Sprache des Codeblocks mit dieser ID ändern (auch verschachtelt, wie die PWA). */
    val onCodeLanguage: ((String, String) -> Unit)? = null,
    /** Schrift des Fließtexts, wenn sie nicht die der Notizen ist (Karteikarten); alles andere wächst mit. */
    val base: TextStyle? = null,
    /** Notiztext (`.blk-text a`): Links in Textfarbe; sonst (`.md a`: Chat, Karten, Artikel) in Akzentfarbe. */
    val note: Boolean = false,
    val editSlot: (@Composable (MdBlock, TextStyle, Modifier) -> Unit)? = null,
) {
    /** Größe gegenüber dem Fließtext der Notizen. */
    val scale: Float = if (base == null) 1f else base.fontSize.value / NOTE_TEXT_SP

    /** Kinder (Callout, Toggle, Spalten) sind in der Anzeige nur lesbar; bearbeitet wird der Elternblock. */
    fun forChildren() = ReadContext(store, onLink, onOpenPage, onToggleOpen = onToggleOpen, onCodeLanguage = onCodeLanguage, base = base, note = note)

    fun linkColor(c: ImpalaColors) = if (note) c.text else c.accent
}

/**
 * Links aus dem Text: `wiki:<Titel>` ([[Wiki-Link]]), `#<Seiten-ID>` (von der PWA erzeugte Links),
 * sonst eine Web-Adresse.
 */
private val SAFE_LINK = Regex("^(https?:|mailto:|tel:)", RegexOption.IGNORE_CASE)

@Composable
internal fun rememberLinkHandler(store: ImpalaStore?, onOpenPage: ((String) -> Unit)?): (String) -> Unit {
    val uri = LocalUriHandler.current
    return remember(store, onOpenPage, uri) {
        { target ->
            when {
                target.startsWith("wiki:") ->
                    store?.core?.findPageByTitle(target.removePrefix("wiki:"))?.let { onOpenPage?.invoke(it.id) }
                target.startsWith("#") -> onOpenPage?.invoke(target.removePrefix("#"))
                // Nur Web-, Mail- und Telefon-Links öffnen (editor-inline.js `isSafeHref`), sonst nichts.
                SAFE_LINK.containsMatchIn(target) -> runCatching { uri.openUri(target) }
            }
            Unit
        }
    }
}
