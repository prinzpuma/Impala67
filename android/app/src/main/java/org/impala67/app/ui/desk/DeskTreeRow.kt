package org.impala67.app.ui.desk

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.notes.iconColorTint
import org.impala67.app.notes.pageTitle
import org.impala67.app.notes.resolvedPageIcon
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSubject
import uniffi.impala_ffi.PageSummary

/** Was eine Baumzeile auslöst (Seiten-⋯-Menü wie `pageMenuHtml` in render.js). */
data class DeskTreeActions(
    val open: (String) -> Unit,
    val openNewTab: (String) -> Unit,
    val addChild: (String) -> Unit,
    val newPage: (workspaceId: String) -> Unit,
    /** Bekommt den Zeilenschlüssel: Ein Favorit steht zweimal im Baum, bearbeitet wird in der gewählten Zeile. */
    val rename: (String) -> Unit,
    /** Inline-Umbenennen beendet: neuer Titel oder `null` (Esc). */
    val renamed: (PageSummary, String?) -> Unit,
    val favorite: (PageSummary) -> Unit,
    val archive: (PageSummary) -> Unit,
    val trash: (PageSummary) -> Unit,
    val duplicate: (PageSummary) -> Unit,
    val template: (PageSummary) -> Unit,
    val lectureDb: (PageSummary, Boolean) -> Unit,
    val move: (PageSummary) -> Unit,
    /** Fach der Seite lesen und festlegen (`null` = automatisch), Untermenü „Fach“. */
    val subjectOf: suspend (String) -> PageSubject?,
    val setSubject: (PageSummary, String?) -> Unit,
    /** Gezogene Seite abgelegt (`Drop.row` = Schlüssel der Zielzeile). */
    val drop: (PageSummary, Drop) -> Unit,
)

private const val FAV_MARK = "★ "

/** Abschnittskopf (`.ws-head`): Einklapp-Pfeil, Name, „+“ für eine neue Seite im Arbeitsbereich. Ziel beim Ziehen. */
@Composable
fun DeskTreeHead(item: DeskTreeItem.Head, collapsed: Boolean, drag: TreeDrag, onToggle: () -> Unit, onNew: (String) -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.fillMaxWidth().padding(top = Space.s2)
            .treeRow(drag, item.key, item.title, enabled = false, onHold = {}, onDrop = {})
            .dropMark(drag.zoneOf(item.key)?.let { DropZone.Into })
            .padding(start = Space.s1, top = Space.s1, bottom = Space.s1),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (item.collapseKey != null) Chevron(open = !collapsed, onToggle)
        // Favoriten-Kopf: Stern als Symbol (`ws-icon`), nicht als Zeichen aus dem Kern-Titel.
        val favorites = item.title.startsWith(FAV_MARK)
        if (favorites) Icon(painterResource(R.drawable.ic_i_star), null, Modifier.padding(start = 2.dp, end = 2.dp).size(12.dp), tint = c.text2)
        Text(
            item.title.removePrefix(FAV_MARK), Modifier.weight(1f).padding(start = 2.dp), color = c.text2,
            fontSize = TextSize.xs, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        item.workspaceId?.let { ws -> RowButton(R.drawable.ic_i_plus, "Neue Seite in ${item.title}") { onNew(ws) } }
    }
}

/** Maße des Seitenbaums (`#tree`/`.row` in nav.css): Rand, Einzug je Ebene, Zeilenhöhe; Kompakt etwas enger. */
// funktion: shell.seitenbaum-kompakt
internal class TreeMetrics(val pad: Dp, val indent: Dp, val minHeight: Dp)

@Composable
internal fun treeMetrics(): TreeMetrics =
    if (Impala.appearance.compact) TreeMetrics(3.dp, 10.dp, 30.dp) else TreeMetrics(4.dp, 12.dp, 34.dp)

/** Feine Führungslinie je Ebene unter der Mitte des Symbol-Platzes der Elternzeile (`.row::after`). */
internal fun Modifier.treeGuides(depth: Int, m: TreeMetrics, color: Color): Modifier =
    if (depth <= 0) this else drawBehind {
        val w = 1.dp.toPx()
        for (i in 0 until depth) {
            val x = (m.pad + 10.dp + m.indent * i).toPx()
            drawLine(color, Offset(x, 0f), Offset(x, size.height + 2.dp.toPx()), w)
        }
    }

/**
 * Seitenzeile (`.row`): Einrückung je Ebene wie [treeMetrics], aktiv mit Akzent-Tönung. Halten öffnet das ⋯-Menü,
 * Halten und Ziehen verschiebt die Seite; beim Umbenennen steht der Titel als Eingabefeld in der Zeile.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
fun DeskTreePageRow(
    item: DeskTreeItem.Page,
    active: Boolean,
    collapsed: Boolean,
    isDb: Boolean,
    renaming: Boolean,
    tabOpen: Boolean = false,
    drag: TreeDrag,
    onToggle: () -> Unit,
    actions: DeskTreeActions,
) {
    val c = Impala.colors
    val page = item.page
    var menuOpen by remember { mutableStateOf(false) }
    // Ein Ziehen schließt das per Halten geöffnete Menü wieder.
    LaunchedEffect(drag.source) { if (drag.source == item.key) menuOpen = false }
    val m = treeMetrics()
    Row(
        Modifier.fillMaxWidth().heightIn(min = m.minHeight)
            .treeGuides(item.depth, m, c.text.copy(alpha = 0.07f))
            .dropMark(drag.zoneOf(item.key))
            .clip(RoundedCornerShape(Radius.md))
            .background(if (active) c.accent.copy(alpha = 0.14f) else Color.Transparent)
            .combinedClickable(onLongClickLabel = "Weitere Optionen", onLongClick = {}) { actions.open(page.id) }
            // Nach dem Klick-Modifier, damit das Ziehen die Zeigerereignisse zuerst sieht.
            .treeRow(drag, item.key, pageTitle(page), enabled = !renaming && item.section == "tree", onHold = { menuOpen = true }) { actions.drop(page, it) }
            .padding(start = m.pad + m.indent * item.depth, end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        val resolved = resolvedPageIcon(page, isDb = isDb, hasKids = item.hasKids)
        val hasColor = resolved.color.isNotEmpty()
        val leadTint = iconColorTint(resolved.color, c, fallback = if (active) c.accent else c.text2)
        if (item.hasKids) {
            Chevron(open = !collapsed, onToggle, tint = leadTint)
        } else {
            Box(Modifier.size(20.dp), contentAlignment = Alignment.Center) {
                Box(
                    Modifier
                        .size(if (hasColor) 7.dp else 5.dp)
                        .clip(CircleShape)
                        .background(leadTint.copy(alpha = if (hasColor || active) 0.9f else 0.42f)),
                )
            }
        }
        if (renaming) {
            RenameField(pageTitle(page), Modifier.weight(1f).padding(start = Space.s1)) { actions.renamed(page, it) }
        } else {
            Text(
                pageTitle(page), Modifier.weight(1f).padding(start = Space.s1),
                color = if (active || tabOpen) c.text else c.text2,
                fontWeight = if (tabOpen && !active) FontWeight.Medium else FontWeight.Normal,
                fontSize = TextSize.base,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            if (tabOpen) {
                Box(Modifier.padding(horizontal = 4.dp).size(6.dp).clip(CircleShape).background(c.accent))
            }
        }
        Box {
            RowButton(R.drawable.ic_i_dots, "Weitere Optionen") { menuOpen = true }
            PageMenu(page, item.key, isDb, menuOpen, { menuOpen = false }, actions)
        }
        RowButton(R.drawable.ic_i_plus, "Unterseite anlegen") { actions.addChild(page.id) }
    }
}

/**
 * Titel in der Zeile bearbeiten (`data-renamename`): Enter und Fokusverlust bestätigen, Esc bricht ab.
 * Nach dem ersten Ende ist Schluss, damit der Fokusverlust nach Enter/Esc nicht noch einmal speichert.
 */
// funktion: shell.umbenennen-inline
@Composable
private fun RenameField(initial: String, modifier: Modifier, onDone: (String?) -> Unit) {
    val c = Impala.colors
    var value by remember { mutableStateOf(TextFieldValue(initial, TextRange(0, initial.length))) }
    var done by remember { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    val focus = remember { FocusRequester() }
    fun finish(text: String?) { if (!done) { done = true; onDone(text) } }
    BasicTextField(
        value, { value = it },
        modifier.focusRequester(focus)
            .onFocusChanged { if (it.isFocused) focused = true else if (focused) finish(value.text) }
            .onPreviewKeyEvent { if (it.key == Key.Escape) { finish(null); true } else false },
        singleLine = true,
        textStyle = TextStyle(color = c.text, fontSize = TextSize.base),
        cursorBrush = SolidColor(c.accent),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { finish(value.text) }),
    )
    LaunchedEffect(Unit) { focus.requestFocus() }
}

@Composable
private fun PageMenu(page: PageSummary, rowKey: String, isDb: Boolean, open: Boolean, close: () -> Unit, actions: DeskTreeActions) {
    var panel by remember { mutableStateOf(PageMenuPanel.ROOT) }
    val subject = rememberPageSubject(open, page.id, actions.subjectOf)
    val done = { panel = PageMenuPanel.ROOT; close() }
    // Gleiche Punkte wie `pageMenuHtml` in render.js (Seiten-⋯ der Seitenleiste).
    DropdownMenu(open, done, containerColor = Impala.colors.menu) {
        when (panel) {
            PageMenuPanel.SUBJECT -> SubjectPanel(subject, { panel = PageMenuPanel.ROOT }) { done(); actions.setSubject(page, it) }
            PageMenuPanel.ROOT -> {
                MenuEntry(R.drawable.ic_i_external, "In neuem Tab öffnen") { done(); actions.openNewTab(page.id) }
                MenuEntry(R.drawable.ic_i_pen, "Umbenennen") { done(); actions.rename(rowKey) }
                MenuEntry(R.drawable.ic_i_star, if (page.favorite) "Favorit entfernen" else "Zu Favoriten") { done(); actions.favorite(page) }
                HorizontalDivider(color = Impala.colors.edgeSoft)
                MenuEntry(R.drawable.ic_i_copy, "Duplizieren") { done(); actions.duplicate(page) }
                MenuEntry(R.drawable.ic_i_template, if (page.isTemplate) "Vorlage entfernen" else "Als Vorlage") { done(); actions.template(page) }
                if (page.kind != PageKind.HEFT) {
                    MenuEntry(R.drawable.ic_i_grid, if (isDb) "Übersicht aufheben" else "Als Vorlesungsübersicht") { done(); actions.lectureDb(page, !isDb) }
                }
                HorizontalDivider(color = Impala.colors.edgeSoft)
                SubjectEntry(subject) { panel = PageMenuPanel.SUBJECT }
                MenuEntry(R.drawable.ic_i_folder_move, "Verschieben nach…") { done(); actions.move(page) }
                HorizontalDivider(color = Impala.colors.edgeSoft)
                MenuEntry(R.drawable.ic_i_archive, "Archivieren") { done(); actions.archive(page) }
                MenuEntry(R.drawable.ic_i_trash, "Löschen", danger = true) { done(); actions.trash(page) }
            }
        }
    }
}

@Composable
internal fun MenuEntry(
    icon: Int?,
    label: String,
    danger: Boolean = false,
    hint: String? = null,
    enabled: Boolean = true,
    /** Öffnet ein Untermenü: Hinweis plus Pfeil (`.menu-arrow`). */
    arrow: Boolean = false,
    /** Gewählter Wert: Häkchen (`.menu-check`). */
    active: Boolean = false,
    onClick: () -> Unit,
) {
    val c = Impala.colors
    DropdownMenuItem(
        text = { Text(label) },
        leadingIcon = icon?.let { { Icon(painterResource(it), null, Modifier.size(16.dp)) } },
        // `.menu-hint` (z. B. „Strg+Z“), Untermenü-Pfeil oder Häkchen
        trailingIcon = when {
            arrow -> { {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s1)) {
                    if (!hint.isNullOrEmpty()) Text(hint, color = c.text2, fontSize = TextSize.xs)
                    Icon(painterResource(R.drawable.ic_i_chevron_right), null, Modifier.size(14.dp), tint = c.text2)
                }
            } }
            active -> { { Icon(painterResource(R.drawable.ic_i_check), null, Modifier.size(15.dp), tint = c.accent) } }
            hint != null -> { { Text(hint, color = c.text2, fontSize = TextSize.xs) } }
            else -> null
        },
        enabled = enabled,
        onClick = onClick,
        colors = if (danger) MenuDefaults.itemColors(textColor = c.danger, leadingIconColor = c.danger) else MenuDefaults.itemColors(),
    )
}

/** Kleiner Pfeil (`.row-chevron`), gedreht, wenn offen; sitzt im 20-dp-Symbolplatz der Zeile. */
@Composable
internal fun Chevron(
    open: Boolean,
    onToggle: () -> Unit,
    labels: Pair<String, String> = "Einklappen" to "Ausklappen",
    tint: Color = Impala.colors.text2,
) {
    Box(Modifier.size(20.dp).clip(RoundedCornerShape(Radius.xs)).clickable(onClick = onToggle), contentAlignment = Alignment.Center) {
        Icon(
            painterResource(R.drawable.ic_i_chevron_right), if (open) labels.first else labels.second,
            Modifier.size(15.dp).rotate(if (open) 90f else 0f), tint = tint,
        )
    }
}

/** `.row-add`: auf Touch immer sichtbar (kein Hover). */
@Composable
internal fun RowButton(icon: Int, label: String, onClick: () -> Unit) {
    Box(Modifier.size(28.dp).clip(RoundedCornerShape(Radius.xs)).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Icon(painterResource(icon), label, Modifier.size(14.dp), tint = Impala.colors.text2)
    }
}
