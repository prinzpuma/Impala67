package org.impala67.app.heft

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import android.app.ActivityManager
import android.content.Context
import android.graphics.RectF
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.structuralEqualityPolicy
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.foundation.border
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.drawscope.Stroke as DrawStroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.HeftShape
import uniffi.impala_ffi.HeftStroke
import uniffi.impala_ffi.heftShapeOutline

/**
 * Eine Heftseite (1000 Einheiten breit, Höhe je Seite) in Grundgröße: Papier, Bilder und gespeicherte
 * Striche; die Kamera ([HeftCamera]) skaliert sie. Eingaben kommen über die gemeinsame Stift-Ebene der
 * Ansicht, bei der sich die Seite in [targets] anmeldet. Frisch geschriebene und gerade radierte Striche
 * zeigt die Seite sofort selbst, bis der Kern die neue Fassung geliefert hat (kein Aufblitzen).
 * Auflösung: Strich-Bitmap und Bilder folgen der Zoomstufe nach der Geste; ab starkem Zoom zeichnet die
 * Seite nur die sichtbaren Striche als Vektoren (scharf, wenig Arbeit).
 */
private val PageShape = RoundedCornerShape(Radius.xs)

@Volatile private var cachedLowRam: Boolean? = null
private fun isLowMemoryDevice(context: Context): Boolean {
    cachedLowRam?.let { return it }
    val am = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
    val info = ActivityManager.MemoryInfo()
    am?.getMemoryInfo(info)
    val low = am?.isLowRamDevice == true || (info.totalMem in 1L..4_500_000_000L)
    cachedLowRam = low
    return low
}

@Composable
fun HeftPageView(vm: HeftViewModel, heftPageId: String, camera: HeftCamera, targets: HeftPageTargets, modifier: Modifier = Modifier) {
    val data by vm.page(heftPageId).collectAsStateWithLifecycle()
    // Höhe aus der Seite, vorher aus der Höhenliste des Hefts: die Seite springt beim Laden nicht.
    val heights by vm.pageHeights.collectAsStateWithLifecycle()
    val pageH = data?.height?.toFloat() ?: heights?.get(heftPageId) ?: HeftPage.HEIGHT
    val cache = remember { StrokeCache() }
    val pending = remember { mutableStateListOf<HeftStroke>() }
    // Merkt für präzise geschnittene Teilstücke die Ursprungs-ID (gegen Marker-Doppeldruck während Bitmap-Neuaufbau).
    val pieceRoots = remember { HashMap<String, String>() }
    var erased by remember { mutableStateOf(emptySet<String>()) }
    var prevSavedIds by remember { mutableStateOf(emptySet<String>()) }
    var ring by remember { mutableStateOf<Offset?>(null) }
    // Gehaltene Form während des Strichs: Umriss in Seiteneinheiten, Farbe und Dicke.
    var shapeLive by remember { mutableStateOf<ShapePreview?>(null) }
    val ink = Impala.colors.accent

    val saved = data?.strokes.orEmpty()
    val savedIds = remember(saved) { saved.mapTo(HashSet()) { it.id } }
    LaunchedEffect(vm.overlayResetRev) {
        if (vm.overlayResetRev > 0) {
            pending.clear()
            pieceRoots.clear()
            erased = emptySet()
        }
    }
    LaunchedEffect(savedIds) {
        val gone = prevSavedIds - savedIds
        prevSavedIds = savedIds
        if (gone.isNotEmpty()) erased = erased - gone
        cache.retain(savedIds + pending.map { it.id })
    }
    val pendingSnapshot = pending.toList()
    val visible = remember(saved, savedIds, pendingSnapshot, erased) {
        saved.filter { it.id !in erased } + pendingSnapshot.filter { it.id !in savedIds && it.id !in erased }
    }
    val visibleNow by rememberUpdatedState(visible)
    // Lasso-Vorschau: Striche, die noch an der alten Stelle liegen, zeichnet die Seite verschoben.
    val sel = vm.lasso?.takeIf { it.heftPageId == heftPageId }
    val drag = sel?.drag
    val moving = remember(visible, drag?.marks) {
        drag?.marks?.let { marks -> visible.filter { marks[it.id] == it.mark() }.mapTo(HashSet()) { it.id } }.orEmpty()
    }
    // Ausgewählte Form: Solange die Vorschau von der gespeicherten abweicht, zeichnet die Seite nur sie.
    val shapeSel = vm.objSel?.takeIf { it.heftPageId == heftPageId && it.kind == ObjKind.SHAPE }
    val shapeStored = remember(saved, shapeSel?.id) { shapeSel?.let { s -> saved.find { it.id == s.id } } }
    val shapeMoving = shapeSel?.shape?.let { live -> shapeSel.dragging || !live.sameAs(shapeStored?.shape) } == true
    val hiddenShape = if (shapeMoving) shapeSel?.id else null
    val settled = remember(saved, erased, moving, hiddenShape) { saved.filter { it.id !in erased && it.id !in moving && it.id != hiddenShape } }
    val moved = remember(visible, moving) { visible.filter { it.id in moving }.mapNotNull(cache::get) }
    val gesture = remember(vm, heftPageId) { LassoGesture(vm, heftPageId) }
    val density = LocalDensity.current.density
    val objects = remember(vm, heftPageId, camera, density) { ObjGesture(vm, heftPageId) { (density * HeftPage.WIDTH / (camera.baseW * camera.z).coerceAtLeast(1f)).toDouble() } }
    // Gewähltes Bild/Textfeld: während der Geste (und bis gespeichert) an der Vorschau-Stelle zeichnen.
    val obj = vm.objSel?.takeIf { it.heftPageId == heftPageId }
    val editing = vm.textEdit?.takeIf { it.heftPageId == heftPageId }
    LaunchedEffect(data) { data?.let(vm::objectSettled) }

    val tracker = remember(vm, heftPageId) {
        EraseTracker(
            vm.store.scope,
            strokes = { visibleNow },
            radius = { vm.tools.eraserSize },
            mode = { vm.tools.eraserMode },
            onStep = { changes ->
                val removedOrig = HashSet<String>()
                val removedAll = HashSet<String>(changes.size)
                val pieces = ArrayList<HeftStroke>()
                for (c in changes) {
                    removedAll += c.id
                    val existingRoot = pieceRoots.remove(c.id)
                    if (existingRoot == null) removedOrig += c.id
                    val root = existingRoot ?: c.id
                    for (p in c.pieces) {
                        pieceRoots[p.id] = root
                        pieces += p
                    }
                }
                if (removedOrig.isNotEmpty()) erased = erased + removedOrig
                pending.removeAll { it.id in removedAll }
                pending += pieces
            },
            onDone = { net -> vm.commitErase(heftPageId, net) },
            onCancel = { before, net ->
                val pieces = net.added.mapTo(HashSet()) { it.id }
                val back = net.removed.toHashSet()
                pieceRoots.keys.removeAll(pieces)
                pending.removeAll { it.id in pieces }
                // Schon gespeicherte Striche blendet `erased` wieder ein, noch nicht gezeichnete kommen zurück in die Vorschau.
                pending += before.filter { it.id in back }
                erased = erased - back
            },
        )
    }

    val sink = remember(vm, heftPageId, gesture, objects, tracker) {
        object : PageInputSink {
            override fun strokeFinished(tool: String, color: String, size: Double, points: List<Float>) {
                val id = uniffi.impala_ffi.heftNewId()
                pending += HeftStroke(id, tool, color, size, points, null)
                vm.addStroke(heftPageId, tool, color, size, points, id)
            }
            override fun shapePreview(shape: HeftShape?, color: String, size: Double) {
                shapeLive = shape?.let { ShapePreview(heftShapeOutline(it), HeftPalette.color(color), size) }
            }
            override fun shapeFinished(shape: HeftShape, color: String, size: Double) {
                val id = uniffi.impala_ffi.heftNewId()
                pending += HeftStroke(id, "shape", color, size, shapePoints(shape), shape)
                vm.addShape(heftPageId, color, size, shape, id)
            }
            override fun writing(on: Boolean) = vm.setWriting(on)
            override fun eraseMove(x: Float, y: Float) { ring = Offset(x, y); tracker.move(x, y) }
            override fun eraseEnd() { ring = null; tracker.end() }
            override fun eraseCancel() { ring = null; tracker.cancel() }
            override fun eraseHover(x: Float, y: Float) { ring = Offset(x, y) }
            override fun eraseHoverEnd() { ring = null }
            override val lasso = gesture
            override fun lassoDismiss() = vm.dismissLasso()
            override val objects = objects
            override fun touchStart() {
                vm.closeText(commit = true)
                vm.collapseOptions()
            }
        }
    }
    // Seite verschwindet mitten im Zug: abschließen, sonst wartete der Radierer ewig auf weitere Punkte.
    DisposableEffect(tracker) { onDispose { tracker.end() } }
    DisposableEffect(heftPageId, targets) {
        val target = PageTarget(sink, objects)
        targets.register(heftPageId, target)
        onDispose { targets.unregister(heftPageId, target) }
    }

    // Ab starkem Zoom (die Bitmap wäre zu grob): nur die Striche im sichtbaren Ausschnitt als Vektoren.
    val detail by remember(camera) { derivedStateOf { camera.baseW * camera.z > DETAIL_PX } }
    val cull by remember(camera, heftPageId) {
        derivedStateOf(structuralEqualityPolicy()) { if (detail) camera.visibleInPage(heftPageId)?.let(::cullRect) else null }
    }

    val pageShape = if (Impala.appearance.compact) RectangleShape else PageShape
    BoxWithConstraints(
        modifier.fillMaxWidth().aspectRatio(HeftPage.ratio(pageH))
            // `.heft-canvas`: weicher Schatten (--elev-3) und feiner heller Ring.
            .shadow(10.dp, pageShape, ambientColor = Color.Black.copy(alpha = 0.3f), spotColor = Color.Black.copy(alpha = 0.6f))
            .clip(pageShape).border(1.dp, Color.White.copy(alpha = 0.06f), pageShape),
    ) {
        val k = constraints.maxWidth / HeftPage.WIDTH
        // Bildschirmbreite der Seite nach der letzten Geste: danach richten sich Bitmap und Bilder.
        val shownW = constraints.maxWidth * camera.settled
        // Gestufte Bitmap-Breite (mind. 1024 px wie feste Basis auf iPad/PWA): verhindert Subpixel-Verlust
        // dünner Striche und spart komplettes Neuzeichnen beim Rauszoomen sowie im Vektor-Detail-Modus (> DETAIL_PX).
        // Auf Geräten mit ≤ 4,5 GB RAM auf 1024 px deckeln, um den Doppelpuffer-Speicher klein zu halten.
        val context = LocalContext.current
        val lowMem = remember(context) { isLowMemoryDevice(context) }
        val bmpW = if (!lowMem && shownW > 1280f && shownW <= DETAIL_PX) 1536 else 1024
        val layer = rememberStrokeLayer(settled, cache, bmpW, pageH)
        LaunchedEffect(layer.drawnKeys, erased) {
            if (pending.isNotEmpty()) {
                pending.removeAll { it.id in layer.drawnKeys || it.id in erased }
                val keep = pending.mapTo(HashSet()) { it.id }
                pieceRoots.keys.retainAll(keep)
            }
        }
        LaunchedEffect(layer.drawnKeys, shapeSel, shapeStored) {
            val live = shapeSel?.shape ?: return@LaunchedEffect
            val stored = shapeStored ?: return@LaunchedEffect
            if (!shapeMoving && layer.drawnKeys[stored.id] == strokeKey(stored)) vm.shapeSettled(heftPageId, live)
        }
        // Vektor-Ausschnitt: gesetzte Striche, die den sichtbaren Bereich berühren (Rahmen aus dem Cache).
        val detailStrokes = cull?.let { c ->
            remember(settled, c) { settled.mapNotNull { s -> cache.entry(s)?.takeIf { RectF.intersects(it.bounds, c) }?.stroke } }
        }
        // Noch nicht in der Bitmap (bzw. im Vektor-Ausschnitt: noch nicht gespeichert) – sonst doppelt gezeichnet.
        val shown = if (detailStrokes != null) savedIds else layer.drawnKeys.keys
        val pendingStrokes = remember(pendingSnapshot, shown, erased, moving, detailStrokes != null) {
            pendingSnapshot.filter { s ->
                if (s.id in shown || s.id in erased || s.id in moving) return@filter false
                // Teilstücke erst zeigen, wenn der ursprüngliche Strich aus der Bitmap raus ist (kein Marker-Doppeldruck).
                val root = pieceRoots[s.id]
                detailStrokes != null || root == null || root !in shown
            }.mapNotNull(cache::get)
        }
        val paper = Paper.of(data?.paper.orEmpty())
        val eraserPx = vm.tools.eraserSize.toFloat() * k
        val stored = data?.images.orEmpty()
        val bitmaps = rememberHeftImages(vm.store, vm.pageId, data?.id, stored, maxSide = imageSide(shownW.roundToInt()))
        val storedTexts = data?.texts.orEmpty()
        val liveImg = obj?.live?.takeIf { obj.kind == ObjKind.IMAGE }
        val liveTxt = obj?.live?.takeIf { obj.kind == ObjKind.TEXT }
        val lassoImgIds = remember(drag?.live, sel?.imageIds) {
            if (drag?.live == true && sel != null && sel.imageIds.isNotEmpty()) sel.imageIds.toHashSet() else emptySet()
        }
        val lassoTxtIds = remember(drag?.live, sel?.textIds) {
            if (drag?.live == true && sel != null && sel.textIds.isNotEmpty()) sel.textIds.toHashSet() else emptySet()
        }
        val images = remember(stored, liveImg, obj?.id, drag, lassoImgIds) {
            stored.map { im ->
                when {
                    liveImg != null && im.id == obj?.id -> im.copy(x = liveImg.x, y = liveImg.y, w = liveImg.w, h = liveImg.h)
                    drag != null && im.id in lassoImgIds -> {
                        val r = drag.mapRect(im.x, im.y, im.w, im.h, 24.0, 24.0)
                        im.copy(x = r[0], y = r[1], w = r[2], h = r[3])
                    }
                    else -> im
                }
            }
        }
        val texts = remember(storedTexts, editing?.text?.id, liveTxt, obj?.id, drag, lassoTxtIds) {
            storedTexts.mapNotNull { t ->
                when {
                    t.id == editing?.text?.id -> null
                    liveTxt != null && t.id == obj?.id -> t.copy(x = liveTxt.x, y = liveTxt.y, w = liveTxt.w)
                    drag != null && t.id in lassoTxtIds -> {
                        val r = drag.mapRect(t.x, t.y, t.w ?: 200.0, t.h ?: 36.0, 60.0, 20.0)
                        t.copy(x = r[0], y = r[1], w = r[2], h = if (t.h != null) r[3] else null)
                    }
                    else -> t
                }
            }
        }
        val selFrame = remember(obj, editing, images, texts) {
            obj?.takeIf { editing == null }?.let { s ->
                when (s.kind) {
                    ObjKind.IMAGE -> images.find { it.id == s.id }?.frame()
                    ObjKind.TEXT -> texts.find { it.id == s.id }?.frame()
                    ObjKind.SHAPE -> null
                }
            }
        }

        val shapeEdit = shapeSel?.let { it.shape ?: shapeStored?.shape }
        val shapeLook = remember(shapeSel?.shape, shapeStored) {
            val live = shapeSel?.shape
            if (live == null || shapeStored == null) null
            else ShapePreview(heftShapeOutline(live), HeftPalette.color(shapeStored.color), shapeStored.size)
        }

        Canvas(Modifier.fillMaxSize()) {
            drawPaper(paper, ink, k, pageH)
            drawHeftImages(images, bitmaps, k)
            if (detailStrokes != null) {
                drawInkStrokes(detailStrokes, k, lod = camera.baseW * camera.settled / HeftPage.WIDTH)
            } else layer.image?.let {
                drawImage(
                    image = it,
                    dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
                    // Mipmaps auf der GPU: dünne Striche fallen beim starken Rauszoomen nicht zwischen Abtastpunkte.
                    filterQuality = FilterQuality.Medium,
                )
            }
            drawInkStrokes(pendingStrokes, k)
            if (drag != null && moved.isNotEmpty()) {
                withTransform({
                    scale(k, k, Offset.Zero)
                    translate(drag.dx, drag.dy)
                    scale(drag.factor, drag.factor, Offset(drag.ax, drag.ay))
                    if (drag.angleRad != 0f) rotate(drag.angleDeg, Offset(drag.cx, drag.cy))
                }) { drawInkStrokes(moved, 1f) }
            }
            drawHeftTexts(texts, k)
            selFrame?.let { drawObjSelection(it, k) }
            shapeEdit?.let { live ->
                shapeLook?.let { drawShapePreview(it, k) }
                drawShapeHandles(live, k, density * HeftPage.WIDTH / (camera.baseW * camera.z).coerceAtLeast(1f), pageH)
            }
            shapeLive?.let { drawShapePreview(it, k) }
            drawLassoPath(gesture.path, k)
            sel?.let { drawLassoSelection(it.shown, k) }
            ring?.let { drawCircle(ink, eraserPx, it * k, style = DrawStroke(1.5.dp.toPx())) }
        }

    }
}

/**
 * Dekodiergröße der Bilder in Zweierpotenzen: so dekodiert nicht jede Zoomstufe dieselben Bilder neu
 * (der Cache-Schlüssel enthält die Größe), und scharf bleiben sie trotzdem.
 */
private fun imageSide(width: Int): Int = (Integer.highestOneBit(max(1, width - 1)) shl 1).coerceIn(512, 4096)

/** Ab dieser Bildschirmbreite der Seite (Pixel) zeichnet sie Striche als Vektoren statt aus der Bitmap (1536 + 20 %). */
private const val DETAIL_PX = 1840f

/**
 * Ausschnitt für die Vektor-Striche: sichtbarer Bereich plus ein Viertel Rand je Seite, auf ein
 * 125er-Raster nach außen gerundet. So ändert er sich beim Verschieben nur selten (dann neu gesammelt).
 */
private fun cullRect(v: RectF): RectF {
    val mx = v.width() / 4
    val my = v.height() / 4
    fun down(a: Float) = floor(a / CULL_GRID) * CULL_GRID
    fun up(a: Float) = ceil(a / CULL_GRID) * CULL_GRID
    return RectF(down(v.left - mx), down(v.top - my), up(v.right + mx), up(v.bottom + my))
}

private const val CULL_GRID = 125f
