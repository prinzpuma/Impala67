package org.impala67.app.editor

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.PopupProperties
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.SlashCommand
import uniffi.impala_ffi.slashCommands

/** Eine Slash-Eingabe: Block [blockId], Suchbegriff und Caret-Position (Markdown-Index) hinter "/befehl". */
internal data class SlashQuery(val blockId: String, val query: String, val end: Int)

/** Offenes Slash-Menü; die Eingabe schreibt hinein, das Menü liest daraus (EditorScreen hält eine Instanz). */
internal class SlashState {
    var current by mutableStateOf<SlashQuery?>(null); private set
    /** Mit ↑/↓ gewählter Eintrag (Enter/Tab übernimmt ihn). */
    var selected by mutableIntStateOf(0)
    fun open(blockId: String, query: String, end: Int) {
        if (current?.query != query || current?.blockId != blockId) selected = 0
        current = SlashQuery(blockId, query, end)
    }
    fun close() { current = null }
}

/** Menüs am Eingabefeld: Slash, „[[“-Links und die Dateiauswahl für Bild/PDF/Datei. */
internal class EditorMenus(val slash: SlashState, val links: LinkState, val pick: (blockId: String, kind: MediaKind) -> Unit) {
    fun close() { slash.close(); links.close() }
    /** Slash- oder Link-Menü dieses Blocks offen (dann gehören ↑/↓ dem Menü). */
    fun isOpenFor(id: String) = slash.current?.blockId == id || links.current?.blockId == id

    /** Per Esc geschlossener Auslöser („Block:Art:Start“): Weitertippen öffnet ihn nicht wieder (wie die PWA). */
    private var dismissed: String? = null

    fun dismiss() {
        dismissed = slash.current?.let { "${it.blockId}:/:${it.end - it.query.length}" }
            ?: links.current?.let { "${it.blockId}:[[:${it.end - it.query.length}" }
        close()
    }

    /** Darf das Menü für diesen Auslöser öffnen? Ein anderer Auslöser hebt das Esc auf. */
    fun allowed(blockId: String, kind: String, start: Int): Boolean {
        val key = "$blockId:$kind:$start"
        if (dismissed != key) dismissed = null
        return dismissed == null
    }
}

/**
 * Befehle des Slash-Menüs. Texte, Reihenfolge und Suche kommen aus dem Kern (`slashCommands`), hier
 * steht nur, was Android damit tut: Blocktyp bzw. Sonderaktion und das Icon. Strukturblöcke (Toggle,
 * Callout, Gleichung, Tabelle, Spalten) öffnen danach gleich ihren Markdown-Rohtext, Diagramm und SVG
 * sind Codeblöcke mit eigener Sprache.
 */
internal enum class SlashCmd(val key: String, val type: BlockType?, val drawable: Int? = null) {
    Paragraph("p", BlockType.Text),
    H1("h1", BlockType.H1),
    H2("h2", BlockType.H2),
    H3("h3", BlockType.H3),
    Todo("todo", BlockType.Todo, R.drawable.ic_i_check_square),
    Bullet("bullet", BlockType.Bullet),
    Number("number", BlockType.Number),
    Toggle("toggle", null),
    Quote("quote", BlockType.Quote),
    Callout("callout", null, R.drawable.ic_i_bulb),
    Code("code", BlockType.Code),
    Math("math", null),
    Mermaid("mermaid", null, R.drawable.ic_i_graph),
    Svg("svg", null, R.drawable.ic_i_pen_tool),
    Table("table", null),
    Columns("columns", null, R.drawable.ic_i_columns),
    Divider("divider", null),
    Image("image", null, R.drawable.ic_i_image),
    Pdf("pdf", null, R.drawable.ic_i_file),
    File("file", null, R.drawable.ic_i_paperclip),
    Heft("heft", null, R.drawable.ic_i_notebook),
    Link("link", null, R.drawable.ic_i_link);

    private val info: SlashCommand get() = CATALOG.getValue(key)
    val label: String get() = info.label
    val hint: String get() = info.hint
    val glyph: String get() = info.glyph

    private companion object {
        val CATALOG: Map<String, SlashCommand> by lazy { slashCommands("").associateBy { it.key } }
    }
}

/** Befehle, deren Name oder Schlüssel [query] enthält (leer = alle) – Suche im Kern. */
internal fun slashItems(query: String): List<SlashCmd> =
    slashCommands(query).mapNotNull { c -> SlashCmd.entries.firstOrNull { it.key == c.key } }

/**
 * Slash-Menü am Eingabefeld von [blockId]. Das Menü nimmt den Fokus nicht (focusable = false), damit
 * die Tastatur und der Textblock offen bleiben. Ohne Treffer oder für einen anderen Block bleibt es zu.
 * Pfeiltasten, Enter/Tab und Esc behandelt das Textfeld ([handleMenuKey]).
 */
@Composable
internal fun SlashDropdown(menus: EditorMenus, vm: EditorViewModel, blockId: String) {
    val c = Impala.colors
    val slash = menus.slash
    val q = slash.current?.takeIf { it.blockId == blockId }
    val items = slashItems(q?.query.orEmpty())
    DropdownMenu(
        expanded = q != null && items.isNotEmpty(),
        onDismissRequest = { slash.close() },
        properties = PopupProperties(focusable = false),
        containerColor = c.menu,
    ) {
        items.forEachIndexed { i, cmd ->
            DropdownMenuItem(
                modifier = if (i == slash.selected) Modifier.background(c.hoverBg) else Modifier,
                text = {
                    Column {
                        Text(cmd.label)
                        Text(cmd.hint, color = c.text2, fontSize = TextSize.xs)
                    }
                },
                onClick = {
                    slash.close()
                    q?.let { vm.applySlash(blockId, it, cmd, menus) }
                },
                leadingIcon = { SlashIcon(cmd) },
            )
        }
    }
}

@Composable
private fun SlashIcon(cmd: SlashCmd) {
    val drawable = cmd.drawable
    if (drawable != null) {
        Icon(painterResource(drawable), null, Modifier.size(20.dp))
    } else {
        Text(cmd.glyph, Modifier.width(28.dp), color = Impala.colors.text2, textAlign = TextAlign.Center)
    }
}
