package org.impala67.app.library

import android.graphics.BitmapFactory
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.study.reason
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.CoverImageHit

// funktion: editor.cover-bildsuche
/**
 * Bildsuche im Cover-Dialog wie `cover-search.js` der PWA: freie Bilder aus Wikipedia und Wikimedia
 * Commons, Startbegriff = Seitentitel. Suche, Download und Speichern laufen im Kern; ein Tipp setzt
 * das Bild als Cover von [pageId], danach [onDone].
 */
@Composable
fun CoverImageSearch(store: ImpalaStore, pageId: String, title: String, onDone: () -> Unit) {
    val c = Impala.colors
    val scope = rememberCoroutineScope()
    var query by remember(pageId) { mutableStateOf(store.core.coverSearchStart(title)) }
    var hits by remember { mutableStateOf<List<CoverImageHit>>(emptyList()) }
    var status by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf<CoverImageHit?>(null) }
    var run by remember { mutableStateOf(0) }

    fun search() {
        val q = query.trim()
        if (q.isEmpty()) return
        val mine = ++run
        status = "Suche Bilder …"
        hits = emptyList()
        scope.launch {
            val out = withContext(Dispatchers.IO) { runCatching { store.core.coverImageSearch(q) } }
            if (mine != run) return@launch
            hits = out.getOrDefault(emptyList())
            status = out.exceptionOrNull()?.reason() ?: if (hits.isEmpty()) "Keine Bilder gefunden." else null
        }
    }

    fun pick(hit: CoverImageHit) {
        if (busy != null) return
        busy = hit
        scope.launch {
            val ok = runCatching { store.write { it.setCoverFromWeb(pageId, hit) } }
            busy = null
            ok.onSuccess { onDone() }.onFailure { status = "Bild konnte nicht geladen werden: ${it.reason()}" }
        }
    }

    LaunchedEffect(pageId) { search() }

    Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
            OutlinedTextField(
                query, { query = it }, Modifier.weight(1f),
                singleLine = true,
                placeholder = { Text("Bild suchen, z. B. Eiffelturm") },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { search() }),
            )
            OutlinedButton(::search) { Text("Suchen") }
        }
        status?.let { Text(it, color = c.text2, fontSize = TextSize.xs) }
        hits.chunked(3).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(Space.s1_5)) {
                row.forEach { hit -> CoverHitTile(store, hit, busy == hit, Modifier.weight(1f)) { pick(hit) } }
                repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
        Text("Freie Bilder aus Wikipedia und Wikimedia Commons – Tippen setzt das Bild als Cover.", color = c.text2, fontSize = TextSize.xs)
    }
}

@Composable
private fun CoverHitTile(store: ImpalaStore, hit: CoverImageHit, loading: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val c = Impala.colors
    val thumb by produceState<ImageBitmap?>(null, hit.thumb) {
        value = withContext(Dispatchers.IO) {
            store.core.coverThumb(hit.thumb)?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
        }
    }
    val label = listOf(hit.file, hit.source, hit.credit).filter { it.isNotEmpty() }.joinToString(" · ")
    Box(
        modifier.aspectRatio(4f / 3f).clip(RoundedCornerShape(Radius.sm)).background(c.surfaceSubtle)
            .clickable(onClick = onClick).semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        thumb?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
        if (loading) CircularProgressIndicator(Modifier.size(22.dp), strokeWidth = 2.dp)
    }
}
