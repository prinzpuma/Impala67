package org.impala67.app.ui.desk

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.PageSubject
import uniffi.impala_ffi.defaultSubject
import uniffi.impala_ffi.knownSubjects
import uniffi.impala_ffi.overviewSubject

/** Ebene eines Seiten-⋯-Menüs: Hauptliste oder Untermenü „Fach“ (`data-menu-panel` in ui.js). */
internal enum class PageMenuPanel { ROOT, SUBJECT }

/** Fach der Seite (Kern), erst gelesen, wenn das Menü offen ist. */
@Composable
internal fun rememberPageSubject(open: Boolean, pageId: String, read: suspend (String) -> PageSubject?): PageSubject? {
    val info by produceState<PageSubject?>(null, open, pageId) { value = if (open) read(pageId) else null }
    return info
}

/** „Fach ›“ mit dem aktuellen Fach als Hinweis (`pageMenuGroups` in render.js). */
@Composable
internal fun SubjectEntry(info: PageSubject?, onClick: () -> Unit) =
    MenuEntry(R.drawable.ic_i_graduation, "Fach", hint = info?.name.orEmpty(), arrow = true, onClick = onClick)

/** Untermenü „Fach“ wie `subjectPanel` in render.js: zurück, Hinweis, Automatisch, Fächer. */
@Composable
internal fun SubjectPanel(info: PageSubject?, back: () -> Unit, pick: (String?) -> Unit) {
    val c = Impala.colors
    DropdownMenuItem(
        text = { Text("Fach", color = c.text2, fontSize = TextSize.sm) },
        leadingIcon = { Icon(painterResource(R.drawable.ic_i_chevron_left), null, Modifier.size(16.dp), tint = c.text2) },
        onClick = back,
    )
    Text(
        "Gilt auch für alle Unterseiten.",
        Modifier.padding(horizontal = Space.s4, vertical = Space.s1),
        color = c.text2, fontSize = TextSize.xs,
    )
    val chosen = info?.chosen
    @Composable
    fun option(value: String?, label: String) = MenuEntry(null, label, active = value == chosen) { pick(value) }
    option(null, "Automatisch (" + (info?.automatic ?: "…") + ")")
    HorizontalDivider(color = c.edgeSoft)
    knownSubjects().forEach { option(it, it) }
    option(overviewSubject(), overviewSubject() + " (Sammelseite)")
    option(defaultSubject(), defaultSubject())
}
