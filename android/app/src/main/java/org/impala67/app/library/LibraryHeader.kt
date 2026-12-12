package org.impala67.app.library

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import org.impala67.app.R
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize

internal data class FilterChipItem(
    val id: String,
    val label: String,
    val count: Int,
    @DrawableRes val icon: Int? = null,
)

/** Einheitliche Kopf- und Unterzeile für alle drei Bibliothek-Ansichten (springt nie beim Tab-Wechsel). */
@Composable
internal fun LibraryHeader(
    mode: LibraryMode,
    onModeChange: (LibraryMode) -> Unit,
    query: String,
    onQueryChange: (String) -> Unit,
    narrow: Boolean,
    compact: Boolean,
    onNewPage: () -> Unit,
    onNewHeft: () -> Unit,
    onNewFolder: () -> Unit,
    subbarLeft: (@Composable () -> Unit)?,
    subbarCount: String,
) {
    val c = Impala.colors
    val prompt = when (mode) {
        LibraryMode.NOTION -> "Seiten suchen…"
        LibraryMode.HEFTE -> "Hefte suchen…"
        LibraryMode.ARCHIVE -> "Archiv durchsuchen…"
    }

    Column(Modifier.fillMaxWidth()) {
        if (narrow) {
            Column(Modifier.fillMaxWidth().padding(bottom = if (compact) Space.s3 else Space.s4), verticalArrangement = Arrangement.spacedBy(Space.s3)) {
                Text("Bibliothek", color = c.text, fontSize = TextSize.xl, fontWeight = FontWeight.Bold, letterSpacing = (-0.02).em)
                ModeSegmentBar(mode, onModeChange, compact, fullWidth = true)
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                    LibrarySearchField(query, onQueryChange, prompt, compact, Modifier.weight(1f))
                    if (mode != LibraryMode.ARCHIVE) {
                        PlusActionButton(mode, compact, onNewPage, onNewHeft, onNewFolder)
                    }
                }
            }
        } else {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 40.dp).padding(bottom = if (compact) Space.s3 else Space.s4),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s6)) {
                    Text("Bibliothek", color = c.text, fontSize = TextSize.xl, fontWeight = FontWeight.Bold, letterSpacing = (-0.02).em)
                    ModeSegmentBar(mode, onModeChange, compact, fullWidth = false)
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                    LibrarySearchField(query, onQueryChange, prompt, compact, Modifier.width(250.dp))
                    if (mode == LibraryMode.ARCHIVE) {
                        Spacer(Modifier.size(36.dp))
                    } else {
                        PlusActionButton(mode, compact, onNewPage, onNewHeft, onNewFolder)
                    }
                }
            }
        }

        // Unterzeile: links Filter-Chips oder Pfad, rechts immer rechtsbündig die Zählung
        Row(
            Modifier.fillMaxWidth().heightIn(min = 28.dp).padding(bottom = if (compact) Space.s3 else Space.s5),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s4),
        ) {
            Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                subbarLeft?.invoke()
            }
            if (subbarCount.isNotEmpty()) {
                Text(
                    subbarCount,
                    color = c.text2.copy(alpha = 0.72f),
                    fontSize = TextSize.sm,
                    maxLines = 1,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                )
            }
        }
    }
}

@Composable
private fun ModeSegmentBar(
    mode: LibraryMode,
    onModeChange: (LibraryMode) -> Unit,
    compact: Boolean,
    fullWidth: Boolean,
) {
    val c = Impala.colors
    val btnRadius = if (compact) 0.dp else Radius.sm
    val shape = RoundedCornerShape(btnRadius)
    val segOn = if (c.isDark) lerp(c.menu, c.text, 0.12f) else c.panel

    Row(
        Modifier
            .then(if (fullWidth) Modifier.fillMaxWidth() else Modifier)
            .clip(shape)
            .background(c.surface)
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        LibraryMode.entries.forEach { m ->
            val active = mode == m
            Row(
                Modifier
                    .then(if (fullWidth) Modifier.weight(1f) else Modifier)
                    .heightIn(min = 32.dp)
                    .then(
                        if (active) Modifier
                            .shadow(1.dp, shape, ambientColor = Color.Black.copy(alpha = 0.25f), spotColor = Color.Black.copy(alpha = 0.25f))
                            .clip(shape)
                            .background(segOn)
                            .border(1.dp, c.edgeSoft, shape)
                        else Modifier.clip(shape),
                    )
                    .clickable { onModeChange(m) }
                    .padding(horizontal = if (fullWidth) 8.dp else 14.dp, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
            ) {
                Icon(painterResource(m.icon), null, Modifier.size(15.dp), tint = if (active) c.text else c.text2)
                Text(
                    m.label,
                    color = if (active) c.text else c.text2,
                    fontSize = TextSize.base,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun LibrarySearchField(
    query: String,
    onQueryChange: (String) -> Unit,
    prompt: String,
    compact: Boolean,
    modifier: Modifier = Modifier,
) {
    val c = Impala.colors
    var focused by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(if (compact) 0.dp else Radius.md)
    Row(
        modifier
            .height(36.dp)
            .clip(shape)
            .background(if (focused) c.surfaceHover else c.surface)
            .then(if (focused) Modifier.border(2.dp, c.accent.copy(alpha = 0.22f), shape) else Modifier)
            .padding(horizontal = Space.s3),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s2),
    ) {
        Icon(painterResource(R.drawable.ic_i_search), null, Modifier.size(15.dp), tint = c.text2)
        Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
            if (query.isEmpty()) Text(prompt, color = c.text2, fontSize = TextSize.base, maxLines = 1, overflow = TextOverflow.Ellipsis)
            BasicTextField(
                value = query,
                onValueChange = onQueryChange,
                singleLine = true,
                textStyle = TextStyle(color = c.text, fontSize = TextSize.base),
                cursorBrush = SolidColor(c.accent),
                modifier = Modifier.fillMaxWidth().onFocusChanged { focused = it.isFocused },
            )
        }
        if (query.isNotEmpty()) {
            Icon(painterResource(R.drawable.ic_i_x), "Leeren", Modifier.size(14.dp).clickable { onQueryChange("") }, tint = c.text2)
        }
    }
}

@Composable
private fun PlusActionButton(
    mode: LibraryMode,
    compact: Boolean,
    onNewPage: () -> Unit,
    onNewHeft: () -> Unit,
    onNewFolder: () -> Unit,
) {
    val c = Impala.colors
    var menuOpen by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(if (compact) 0.dp else Radius.md)
    Box {
        Box(
            Modifier
                .size(36.dp)
                .clip(shape)
                .background(c.surface)
                .clickable {
                    if (mode == LibraryMode.NOTION) onNewPage() else menuOpen = true
                },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painterResource(R.drawable.ic_i_plus),
                contentDescription = if (mode == LibraryMode.NOTION) "Neue Seite" else "Neues Heft oder Ordner",
                modifier = Modifier.size(16.dp),
                tint = c.text2,
            )
        }
        if (mode == LibraryMode.HEFTE) {
            DropdownMenu(expanded = menuOpen, onDismissRequest = { menuOpen = false }) {
                DropdownMenuItem(
                    text = { Text("Neues Heft") },
                    leadingIcon = { Icon(painterResource(R.drawable.ic_i_notebook), null, Modifier.size(16.dp)) },
                    onClick = { menuOpen = false; onNewHeft() },
                )
                DropdownMenuItem(
                    text = { Text("Neuer Ordner") },
                    leadingIcon = { Icon(painterResource(R.drawable.ic_i_folder), null, Modifier.size(16.dp)) },
                    onClick = { menuOpen = false; onNewFolder() },
                )
            }
        }
    }
}

/** Dezente Filter-Chips für Notion und Archiv (transparent + edgeSoft, aktiv in Akzent). */
@Composable
internal fun LibFilterChips(
    filters: List<FilterChipItem>,
    selected: String,
    compact: Boolean,
    onSelect: (String) -> Unit,
) {
    val c = Impala.colors
    val shape = if (compact) RoundedCornerShape(0.dp) else CircleShape
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(Space.s1_5)) {
        filters.forEach { item ->
            val active = item.id == selected
            Row(
                Modifier
                    .heightIn(min = 28.dp)
                    .clip(shape)
                    .background(if (active) c.accent.copy(alpha = 0.16f) else Color.Transparent)
                    .border(1.dp, if (active) c.accentBorder else c.edgeSoft, shape)
                    .clickable { onSelect(item.id) }
                    .padding(horizontal = Space.s3, vertical = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s1_5),
            ) {
                item.icon?.let { res ->
                    Icon(painterResource(res), null, Modifier.size(13.dp), tint = if (active) c.accent else c.text2)
                }
                Text(item.label, color = if (active) c.accent else c.text2, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold, maxLines = 1)
                Text(
                    "${item.count}",
                    Modifier
                        .clip(shape)
                        .background(if (active) c.accent.copy(alpha = 0.18f) else c.surface)
                        .padding(horizontal = 7.dp, vertical = 1.dp),
                    color = if (active) c.accent else c.text2,
                    fontSize = TextSize.xs2,
                    fontWeight = FontWeight.SemiBold,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                )
            }
        }
    }
}
