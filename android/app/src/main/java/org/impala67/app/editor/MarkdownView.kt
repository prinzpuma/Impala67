package org.impala67.app.editor

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import org.impala67.app.core.ImpalaStore
import uniffi.impala_ffi.MdBlock
import uniffi.impala_ffi.markdownToBlocks
import uniffi.impala_ffi.markdownToCardBlocks

/**
 * Markdown als Blöcke anzeigen (`.md` aus styles.css + editor.css): Überschriften, Listen, Aufgaben,
 * Zitat, Code, Callout, Toggle, Tabelle, Bild, `[[Wiki-Links]]` … Der Block-Markdown kommt aus dem
 * Rust-Kern ([markdownToBlocks]), nur das Inline-Markdown wird hier gestaltet.
 *
 * Mit [store] werden Bilder (`file:<id>`) und `[[Titel]]`-Links aufgelöst; [onOpenPage] öffnet die
 * Zielseite (Seiten-ID). Ohne beides ist es reine Textanzeige.
 */
@Composable
fun MarkdownView(
    markdown: String,
    modifier: Modifier = Modifier,
    store: ImpalaStore? = null,
    onOpenPage: ((String) -> Unit)? = null,
) = Blocks(remember(markdown) { markdownToBlocks(markdown) }, modifier, store, onOpenPage, null)

/**
 * Seite einer Karteikarte in der Schrift [style]. Wie [MarkdownView], nur dürfen Bilder, `$$…$$` und
 * einfaches HTML mitten im Satz stehen ([markdownToCardBlocks]).
 */
@Composable
fun CardMarkdown(markdown: String, style: TextStyle, store: ImpalaStore, modifier: Modifier = Modifier) =
    Blocks(remember(markdown) { markdownToCardBlocks(markdown) }, modifier, store, null, style)

@Composable
private fun Blocks(blocks: List<MdBlock>, modifier: Modifier, store: ImpalaStore?, onOpenPage: ((String) -> Unit)?, base: TextStyle?) {
    val onLink = rememberLinkHandler(store, onOpenPage)
    val ctx = remember(store, onOpenPage, onLink, base) { ReadContext(store, onLink, onOpenPage, base = base) }
    BlockList(blocks, ctx, modifier.fillMaxWidth())
}
