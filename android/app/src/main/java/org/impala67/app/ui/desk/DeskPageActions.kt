package org.impala67.app.ui.desk

import org.impala67.app.core.rememberQuery
import android.content.ClipData
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.impala67.app.editor.EditorViewModel
import org.impala67.app.library.cachePdf
import org.impala67.app.library.openPdfExternally
import org.impala67.app.notes.CoverDialog
import org.impala67.app.notes.HistoryDialog
import org.impala67.app.notes.IconDialog
import org.impala67.app.notes.MovePageDialog
import org.impala67.app.notes.duplicatePage
import org.impala67.app.notes.internalLink
import org.impala67.app.notes.markdownFileName
import org.impala67.app.notes.markdownText
import org.impala67.app.notes.pageTitle
import org.impala67.app.notes.printPage
import org.impala67.app.notes.writeText
import org.impala67.app.ui.shell.PageRoute
import org.impala67.app.ui.shell.ShellNav
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageKind
import uniffi.impala_ffi.PageSummary
import uniffi.impala_ffi.lectureColumns

/**
 * Knöpfe rechts in der Seitenzeile über dem Editor (`.page-chrome`, `topbarActionsHtml` in render.js):
 * Teilen-Menü, Favoriten-Stern und ⋯ (mit Untermenü „Fach“). Nur für Notizen: Hefte
 * haben wie in der PWA keine Seitenzeile. Menüpunkte, Reihenfolge und Gruppen wie in der PWA.
 */
@Composable
fun PageActions(store: ImpalaStore, nav: ShellNav, pageId: String, favorite: Boolean) {
    val c = Impala.colors
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val clipboard = LocalClipboard.current
    // Gleiche Instanz wie im Editor darunter (PageActions läuft in dessen `chromeActions`).
    val editor: EditorViewModel = viewModel(key = "editor:$pageId") { EditorViewModel(store, pageId) }
    val summary by rememberQuery(store, Touches.pagesMeta, pageId) { it.page(pageId)?.summary }
    val marks by rememberQuery(store, Touches.page(pageId), pageId) { highlightCount(it.page(pageId)?.content.orEmpty()) }
    val archived by rememberQuery(store, Touches.pagesMeta, pageId) { it.page(pageId)?.archived }
    val isDb by rememberQuery(store, Touches.pagesMeta, pageId) { it.pageDb(pageId) != null }
    var menuOpen by remember { mutableStateOf(false) }
    var shareOpen by remember { mutableStateOf(false) }
    var panel by remember { mutableStateOf(PageMenuPanel.ROOT) }
    var dialog by remember { mutableStateOf<PageDialog?>(null) }
    var moving by remember { mutableStateOf<PageSummary?>(null) }
    var pendingMarkdown by remember { mutableStateOf<String?>(null) }
    var pendingPdf by remember { mutableStateOf<String?>(null) }
    val saveMarkdown = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/markdown")) { uri ->
        val text = pendingMarkdown
        pendingMarkdown = null
        if (uri != null && text != null) scope.launch { writeText(context, uri, text) }
    }
    val savePdf = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/pdf")) { uri ->
        val fileId = pendingPdf
        pendingPdf = null
        if (uri != null && fileId != null) scope.launch {
            val data = store.write { it.file(fileId) } ?: return@launch nav.toast("PDF wird geladen…")
            withContext(Dispatchers.IO) { context.contentResolver.openOutputStream(uri)?.use { it.write(data.bytes) } }
        }
    }

    fun toggleFavorite() {
        scope.launch { store.write { it.setPageFavorite(pageId, !favorite) } }
    }

    fun exportPdf() {
        scope.launch {
            editor.flushAndWait()
            val page = store.write { it.page(pageId) }?.summary ?: return@launch
            printPage(context, store, pageId, page.title.ifBlank { "Unbenannt" })
        }
    }

    fun exportMarkdown() {
        scope.launch {
            editor.flushAndWait()
            val d = store.write { it.page(pageId) } ?: return@launch
            pendingMarkdown = markdownText(d.summary.title, d.content)
            saveMarkdown.launch(markdownFileName(d.summary.title))
        }
    }

    fun copyLink() {
        val link = internalLink(pageId)
        scope.launch {
            clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Interner Link", link)))
            nav.toast("Interner Link kopiert: $link — auf anderen Seiten als [Text]($link) einfügen.")
        }
    }

    fun openMove() {
        scope.launch { store.write { it.page(pageId) }?.summary?.let { moving = it } }
    }

    /** „PDF im neuen Tab öffnen“: eingebettete PDF-Ansicht (pdfs.js); dort geht es auch extern weiter. */
    fun openPdf(page: PageSummary, fileId: String) {
        nav.open(org.impala67.app.ui.shell.PdfRoute(fileId, pageTitle(page)))
    }

    fun downloadPdf(page: PageSummary, fileId: String) {
        pendingPdf = fileId
        savePdf.launch(uniffi.impala_ffi.safeFileName(pageTitle(page), "Dokument") + ".pdf")
    }

    /** `cardsFromHighlights` (extras.js): Lückenkarten aus `==…==` und `{{c1::…}}`, Doppelte übersprungen. */
    fun cardsFromHighlights() {
        scope.launch {
            val n = runCatching { store.write { it.cardsFromHighlights(pageId, null) } }
                .getOrElse { return@launch nav.toast("Karten konnten nicht erstellt werden: " + (it.message ?: it)) }
            nav.toast(if (n > 0u) "$n Karteikarte(n) erstellt." else "Keine neuen Markierungen — für alle gibt es schon Karten.")
        }
    }

    fun duplicate() {
        scope.launch { duplicatePage(store, pageId)?.let { nav.open(PageRoute(it)) } }
    }

    fun toggleTemplate(page: PageSummary) {
        scope.launch { store.write { it.setPageTemplate(pageId, !page.isTemplate) } }
    }

    fun toggleArchive(archived: Boolean) {
        if (!archived) nav.closeTab(pageId)
        scope.launch {
            runCatching { store.write { if (archived) it.unarchivePage(pageId) else it.archivePage(pageId) } }
                .onSuccess { if (archived) nav.toast("Aus dem Archiv geholt") }
                .onFailure { if (archived) nav.toast("Wiederherstellen fehlgeschlagen.") }
        }
    }

    val subject = rememberPageSubject(menuOpen, pageId) { id -> store.write { it.pageSubject(id) } }
    val closeMenu = { menuOpen = false; panel = PageMenuPanel.ROOT }

    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        // „Teilen“ wie `shareMenuHtml` in render.js.
        Box {
            ShareButton { shareOpen = true }
            DropdownMenu(shareOpen, { shareOpen = false }, containerColor = c.menu) {
                MenuEntry(R.drawable.ic_i_printer, "Als PDF exportieren / drucken") { shareOpen = false; exportPdf() }
                MenuEntry(R.drawable.ic_i_download, "Als Markdown speichern", hint = ".md") { shareOpen = false; exportMarkdown() }
                MenuEntry(R.drawable.ic_i_link, "Internen Link kopieren") { shareOpen = false; copyLink() }
            }
        }
        // Favorit: gefüllter Stern in Bernstein (`.fav-active` in page.css).
        SmallButton(
            if (favorite) R.drawable.ic_i_star_fill else R.drawable.ic_i_star,
            if (favorite) "Aus Favoriten entfernen" else "Zu Favoriten hinzufügen", tint = if (favorite) c.warn else null,
        ) { toggleFavorite() }
        Box {
            SmallButton(R.drawable.ic_i_dots, "Weitere Optionen") { menuOpen = true }
            // Gleiche Punkte und Gruppen wie `moreMenuHtml` + `pageMenuGroups` in render.js.
            DropdownMenu(menuOpen, closeMenu, containerColor = c.menu) {
                val page = summary
                if (panel == PageMenuPanel.SUBJECT) {
                    SubjectPanel(subject, { panel = PageMenuPanel.ROOT }) { value ->
                        closeMenu()
                        scope.launch { store.write { it.setPageSubject(pageId, value) } }
                    }
                } else {
                    MenuEntry(R.drawable.ic_i_undo, "Rückgängig", hint = "Strg+Z", enabled = editor.canUndo) { closeMenu(); editor.undo() }
                    MenuEntry(R.drawable.ic_i_redo, "Wiederholen", hint = "Strg+Y", enabled = editor.canRedo) { closeMenu(); editor.redo() }
                    HorizontalDivider(color = c.edgeSoft)
                    MenuEntry(R.drawable.ic_i_history, "Verlauf") { closeMenu(); dialog = PageDialog.History }
                    MenuEntry(R.drawable.ic_i_smile, "Icon ändern") { closeMenu(); dialog = PageDialog.Icon }
                    MenuEntry(R.drawable.ic_i_image, "Cover ändern") { closeMenu(); dialog = PageDialog.Cover }
                    val pdfId = page?.pdfId
                    if (page != null && pdfId != null) {
                        MenuEntry(R.drawable.ic_i_external, "PDF im neuen Tab öffnen") { closeMenu(); openPdf(page, pdfId) }
                        MenuEntry(R.drawable.ic_i_download, "PDF herunterladen") { closeMenu(); downloadPdf(page, pdfId) }
                    }
                    val n = marks ?: 0
                    // funktion: editor.karten-aus-markierungen
                    if (n > 0) MenuEntry(R.drawable.ic_i_cards, "Karten aus Markierungen", hint = "$n") { closeMenu(); cardsFromHighlights() }
                    HorizontalDivider(color = c.edgeSoft)
                    MenuEntry(R.drawable.ic_i_copy, "Duplizieren") { closeMenu(); duplicate() }
                    if (page != null) MenuEntry(R.drawable.ic_i_template, if (page.isTemplate) "Vorlage entfernen" else "Als Vorlage") { closeMenu(); toggleTemplate(page) }
                    // funktion: editor.vorlesungsuebersicht
                    if (page?.kind != PageKind.HEFT) MenuEntry(R.drawable.ic_i_grid, if (isDb == true) "Übersicht aufheben" else "Als Vorlesungsübersicht") {
                        closeMenu()
                        scope.launch { store.write { it.setPageDb(pageId, if (isDb == true) null else lectureColumns()) } }
                    }
                    HorizontalDivider(color = c.edgeSoft)
                    SubjectEntry(subject) { panel = PageMenuPanel.SUBJECT }
                    MenuEntry(R.drawable.ic_i_folder_move, "Verschieben nach…") { closeMenu(); openMove() }
                    HorizontalDivider(color = c.edgeSoft)
                    val isArchived = archived == true
                    // funktion: shell.archiv-holen
                    MenuEntry(if (isArchived) R.drawable.ic_i_undo else R.drawable.ic_i_archive, if (isArchived) "Aus Archiv holen" else "Archivieren") {
                        closeMenu()
                        toggleArchive(isArchived)
                    }
                    MenuEntry(R.drawable.ic_i_trash, "Löschen", danger = true) {
                        closeMenu()
                        nav.closeTab(pageId)
                        scope.launch { store.write { it.trashPage(pageId) } }
                    }
                }
            }
        }
    }

    when (dialog) {
        PageDialog.History -> HistoryDialog(store, pageId) { dialog = null }
        PageDialog.Icon -> IconDialog(store, pageId) { dialog = null }
        PageDialog.Cover -> CoverDialog(store, pageId) { dialog = null }
        null -> Unit
    }
    moving?.let { page -> MovePageDialog(store, page) { moving = null } }
}

/** Zahl für „Karten aus Markierungen (n)“ wie `moreMenuHtml`: `==…==` und Lücken (Kern). */
private fun highlightCount(content: String) = uniffi.impala_ffi.clozeMarkCount(content).toInt()

/** Dialoge der offenen Seite aus dem ⋯-Menü. */
private enum class PageDialog { History, Icon, Cover }

/** „Teilen“ mit Beschriftung wie `.page-share` der PWA. */
@Composable
private fun ShareButton(onClick: () -> Unit) {
    val c = Impala.colors
    Row(
        Modifier.height(32.dp).clip(RoundedCornerShape(Radius.sm)).clickable(onClick = onClick).padding(horizontal = Space.s2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
    ) {
        Icon(painterResource(R.drawable.ic_i_upload), null, Modifier.size(15.dp), tint = c.text2)
        Text("Teilen", color = c.text2, fontSize = TextSize.sm)
    }
}
