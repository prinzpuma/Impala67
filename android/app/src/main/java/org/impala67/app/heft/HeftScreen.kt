package org.impala67.app.heft

import androidx.compose.foundation.focusable
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isMetaPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import org.impala67.app.ImpalaApp
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.heft.scan.rememberDocumentScan
import android.net.Uri
import java.io.File
import org.impala67.app.ui.components.pressScale
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.HeftPageData
import kotlin.math.max
import kotlin.math.min

/**
 * Heft öffnen (heft.js, heft-viewport.js): Seiten senkrecht untereinander ([HeftViewport]), Stift
 * schreibt, Finger verschiebt frei und zoomt (Pinch, Doppeltipp). [pageId] ist die Seiten-ID des Hefts, nicht die einer Heftseite.
 * Tablet ([desk]): wie die PWA ohne Kopfzeile – Werkzeuge oben mittig, Ecken-Knöpfe links/rechts oben.
 * Telefon: Kopfzeile, Werkzeuge oben mittig, Seiten und „+“ unten in den Ecken.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
@Composable
fun HeftScreen(
    store: ImpalaStore,
    pageId: String,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    desk: Boolean = false,
    onAi: (() -> Unit)? = null,
    /** ☰ ‹ › links oben, wenn die Tab-Leiste darüber fehlt (Tabs in der Seitenleiste). */
    navButtons: (@Composable () -> Unit)? = null,
) {
    val app = LocalContext.current.applicationContext as ImpalaApp
    val vm = viewModel(key = "heft:$pageId") { HeftViewModel(store, pageId, app.prefs, File(app.filesDir, "heftver")) }
    val ids by vm.pageIds.collectAsStateWithLifecycle()
    val title by vm.title.collectAsStateWithLifecycle()
    val pages = ids.orEmpty()
    val snackbar = remember { SnackbarHostState() }
    val lazy = rememberLazyListState(HeftLastPage[pageId])
    val camera = remember(lazy) { HeftCamera(lazy) }
    val scope = rememberCoroutineScope()
    var focus by remember { mutableStateOf<String?>(null) }
    var showPages by remember { mutableStateOf(false) }
    var insertPos by remember { mutableStateOf(InsertPos.AFTER) }

    LaunchedEffect(vm) { vm.messages.collect { snackbar.showSnackbar(it) } }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { vm.flushStrokes() }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { vm.syncClipboard() }
    DisposableEffect(vm) { onDispose { vm.flushStrokes() } }
    // Lesemodus nur auf dem Telefon (mobile.js); auf dem Tablet schreibt der Stift immer.
    LaunchedEffect(desk) { if (desk) vm.setReading(false) else vm.openForReading() }
    LaunchedEffect(pages, focus) {
        val at = pages.indexOf(focus)
        if (at >= 0) { lazy.animateScrollToItem(at); focus = null }
    }
    // Aktuelle Seite = die in der Mitte der Ansicht (der Knopf „Neue Seite“ am Ende zählt nicht).
    val current by remember {
        derivedStateOf {
            val info = lazy.layoutInfo
            val mid = (info.viewportStartOffset + info.viewportEndOffset) / 2
            val at = info.visibleItemsInfo.firstOrNull { mid in it.offset until it.offset + it.size }?.index ?: lazy.firstVisibleItemIndex
            min(at, max(0, info.totalItemsCount - 2))
        }
    }
    LaunchedEffect(current) { HeftLastPage[pageId] = current }
    val currentId = pages.getOrNull(current)
    val currentData by remember(currentId) { currentId?.let(vm::page) ?: MutableStateFlow<HeftPageData?>(null) }.collectAsStateWithLifecycle()
    val googleScan = rememberDocumentScan(
        onScanned = { scans -> scope.launch { focus = vm.addScanned(current + 1, scans) } },
        onError = vm::message,
    )
    // Einstellungen → App → „Impala-Scanner“: eigener Scanner statt Google-Scanner.
    val impalaScanner by app.prefs.impalaScanner.collectAsStateWithLifecycle(false)
    var impalaOpen by remember { mutableStateOf(false) }
    val scan: () -> Unit = { if (impalaScanner) impalaOpen = true else googleScan() }
    if (impalaOpen) {
        org.impala67.app.heft.scan.ImpalaScanner(
            onInsert = { scans -> impalaOpen = false; scope.launch { focus = vm.addScanned(current + 1, scans) } },
            onToast = vm::message,
            onClose = { impalaOpen = false },
        )
    }
    val target by rememberUpdatedState(currentId)
    val imagePick = rememberHeftImagePick(onImage = { img -> target?.let { vm.addImage(it, img) } }, onError = vm::message)
    var importing by remember { mutableStateOf<List<Uri>?>(null) }
    val filePick = rememberHeftFilePick { importing = it }
    val media = HeftMediaActions(
        writeText = { currentId?.let(vm::startText) },
        pickImage = imagePick.pick,
        takePhoto = imagePick.photo,
    )

    val pageActions = HeftPageActions(
        add = { paper, pos ->
            val at = when (pos) {
                InsertPos.BEFORE -> current
                InsertPos.AFTER -> current + 1
                InsertPos.LAST -> null
            }
            focus = vm.addPage(at, paper)
        },
        setPaper = { p -> currentId?.let { vm.setPaper(it, p) } },
        remove = { currentId?.let(vm::removePage) },
        canRemove = pages.size > 1,
        scan = scan,
        importFiles = filePick,
        overview = { showPages = true },
        currentPaper = currentData?.paper?.let(Paper::of),
        insertPos = insertPos,
        setInsertPos = { insertPos = it },
    )
    val pageLabel = if (pages.isEmpty()) "" else "Seite ${current + 1} von ${pages.size}"
    // heft.js:1521–1550: Strg+Z/Y, Esc schließt Popover bzw. Auswahl, Entf/Rücktaste löscht Auswahl, Bild oder Textfeld.
    val keyFocus = remember { FocusRequester() }
    LaunchedEffect(vm.textEdit) { if (vm.textEdit == null) runCatching { keyFocus.requestFocus() } }
    val keys = Modifier.focusRequester(keyFocus).focusable().onPreviewKeyEvent { e ->
        if (e.type != KeyEventType.KeyDown || vm.textEdit != null || vm.reading) return@onPreviewKeyEvent false
        val ctrl = e.isCtrlPressed || e.isMetaPressed
        when {
            ctrl && e.key == Key.Z && !e.isShiftPressed -> { vm.undo(); true }
            ctrl && (e.key == Key.Y || (e.key == Key.Z && e.isShiftPressed)) -> { vm.redo(); true }
            ctrl && e.key == Key.C && vm.lasso != null -> { vm.lassoCopy(); true }
            ctrl && e.key == Key.X && vm.lasso != null -> { vm.lassoCut(); true }
            ctrl && e.key == Key.V && vm.hasClipboard -> {
                val id = currentId ?: return@onPreviewKeyEvent false
                vm.lassoPaste(id)
                true
            }
            e.key == Key.Escape -> when {
                showPages -> { showPages = false; true }
                vm.lasso != null -> { vm.dismissLasso(); true }
                vm.objSel != null -> { vm.clearObject(); true }
                else -> false
            }
            e.key == Key.Delete || e.key == Key.Backspace -> when {
                // funktion: heft.lasso-loeschen
                vm.lasso != null -> { vm.lassoDelete(); true }
                vm.objSel != null -> { vm.removeObject(); true }
                else -> false
            }
            else -> false
        }
    }
    Scaffold(
        modifier.then(keys),
        containerColor = if (desk) Impala.colors.panel else Impala.colors.bg0,
        topBar = {
            if (!desk) HeftTopBar(
                title = title ?: "Heft",
                pageLabel = pageLabel,
                onBack = onBack,
                canUndo = vm.canUndo,
                canRedo = vm.canRedo,
                onUndo = vm::undo,
                onRedo = vm::redo,
                reading = vm.reading,
                onReading = vm::setReading,
                onAi = onAi,
            )
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { inner ->
        Box(Modifier.padding(inner).fillMaxSize()) {
            HeftViewport(
                vm = vm,
                pages = pages,
                camera = camera,
                desk = desk,
                onAddPage = { scope.launch { focus = vm.addPage(null, vm.lastPaper()) } },
            )
            if (ids == null) {
                Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    LoadingIndicator()
                    Text("Heft laden…", color = Impala.colors.text2, fontSize = TextSize.sm)
                }
            }

            // Leisten über dem Heft; beim Schreiben treten sie zurück, im Lesemodus fehlen Werkzeuge und „+“.
            HeftChrome(vm) {
                if (desk) {
                    Row(
                        Modifier.align(Alignment.TopCenter).fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        Row(
                            Modifier.padding(top = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (navButtons != null) Row(
                                Modifier.heftFloat(RoundedCornerShape(19.dp), border = false).padding(horizontal = 3.dp, vertical = 3.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) { navButtons() }
                            HeftCornerPages({ showPages = true })
                        }
                        Box(Modifier.weight(1f), contentAlignment = Alignment.TopCenter) {
                            if (!vm.reading) HeftToolbar(vm, phone = false, media = media)
                        }
                        HeftCornerActions(pageActions, onAi ?: {}, Modifier.padding(top = 4.dp))
                    }
                } else {
                    if (!vm.reading) HeftToolbar(vm, phone = true, media = media, modifier = Modifier.align(Alignment.TopCenter).padding(start = 8.dp, end = 8.dp, top = 8.dp))
                    PagesPill(
                        label = if (pages.isEmpty()) "" else "${current + 1} / ${pages.size}",
                        onClick = { showPages = true },
                        modifier = Modifier.align(Alignment.BottomStart).padding(start = 16.dp, bottom = 16.dp),
                    )
                    var addMenu by remember { mutableStateOf(false) }
                    if (!vm.reading) Box(Modifier.align(Alignment.BottomEnd).padding(end = 16.dp, bottom = 16.dp)) {
                        HeftCornerButton("Seite hinzufügen", { addMenu = true }, Modifier.size(48.dp), active = addMenu) {
                            Icon(painterResource(R.drawable.ic_i_plus), null, Modifier.size(22.dp))
                        }
                        HeftAddMenu(addMenu, { addMenu = false }, pageActions)
                    }
                }

                val showPastePill = !vm.reading && vm.tools.tool == HeftTool.LASSO && vm.hasClipboard
                AnimatedVisibility(
                    visible = vm.lasso != null || vm.objSel?.kind == ObjKind.SHAPE || showPastePill,
                    modifier = Modifier.align(Alignment.BottomCenter).padding(bottom = if (desk) 28.dp else 76.dp),
                    enter = fadeIn(MaterialTheme.motionScheme.defaultEffectsSpec()) + slideInVertically { it / 2 },
                    exit = fadeOut(MaterialTheme.motionScheme.fastEffectsSpec()) + slideOutVertically { it / 2 },
                    label = "heft-lasso-bar",
                ) {
                    HeftLassoBar(vm, onPaste = { currentId?.let { vm.lassoPaste(it) } })
                }
            }
        }
    }

    if (showPages) {
        HeftPagesSheet(
            vm = vm,
            pages = pages,
            current = current,
            desk = desk,
            title = title ?: "Heft",
            onJump = { id -> showPages = false; focus = id },
            onImport = { showPages = false; filePick() },
            onDismiss = { showPages = false },
        )
    }
    importing?.let { uris ->
        HeftImportDialog(vm, uris, current, onDone = { first -> importing = null; if (first != null) focus = first }, onDismiss = { importing = null })
    }
}

/**
 * Ebene der Leisten. Schreib-Rückzug (heft.js `setWriting`): beim Schreiben treten alle Leisten auf
 * 30 % zurück. Eigener Baustein, damit nur diese Ebene neu zeichnet, nicht die Seiten.
 */
@Composable
private fun HeftChrome(vm: HeftViewModel, content: @Composable BoxScope.() -> Unit) {
    val writing = vm.writing
    val fade by animateFloatAsState(if (writing) 0.3f else 1f, tween(if (writing) 140 else 320), label = "heft-writing")
    Box(Modifier.fillMaxSize().graphicsLayer { alpha = fade }, content = content)
}

/** Telefon unten links: Seitenübersicht mit „n / m“ (der Zähler wechselt weich beim Blättern). */
@Composable
private fun PagesPill(label: String, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val c = Impala.colors
    val motion = MaterialTheme.motionScheme;
    val interaction = remember { MutableInteractionSource() }
    Row(
        modifier.height(48.dp).pressScale(interaction, 0.95f).heftFloat()
            .clickable(interaction, ripple(), role = Role.Button, onClickLabel = "Seiten", onClick = onClick)
            .padding(horizontal = 16.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_i_pages_stack), "Seiten", Modifier.size(19.dp), c.text)
        AnimatedContent(
            label,
            transitionSpec = {
                (fadeIn(motion.fastEffectsSpec()) + slideInVertically { it / 2 })
                    .togetherWith(fadeOut(motion.fastEffectsSpec()) + slideOutVertically { -it / 2 })
            },
            label = "heft-page-count",
        ) { Text(it, color = c.text, fontSize = TextSize.sm, fontWeight = FontWeight.SemiBold) }
    }
}

