package org.impala67.app.heft

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke as DrawStroke
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.em
import org.impala67.app.study.LearningInput
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.HeftImage
import uniffi.impala_ffi.HeftObjFrame
import uniffi.impala_ffi.HeftObjGrip
import uniffi.impala_ffi.HeftObjKind
import uniffi.impala_ffi.HeftPageData
import uniffi.impala_ffi.HeftShape
import uniffi.impala_ffi.HeftShapeGrip
import uniffi.impala_ffi.HeftSpot
import uniffi.impala_ffi.HeftText
import uniffi.impala_ffi.heftDragObject
import uniffi.impala_ffi.heftHitObject
import uniffi.impala_ffi.heftObjectGrip
import uniffi.impala_ffi.heftShapeGrip
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

enum class ObjKind { IMAGE, TEXT, SHAPE }

/** Rahmen eines Bilds oder Textfelds in Seiteneinheiten. */
@Immutable
data class ObjFrame(val x: Double, val y: Double, val w: Double, val h: Double)

private fun ObjFrame.toFfi() = HeftObjFrame(x, y, w, h)
private fun HeftObjFrame.toLocal() = ObjFrame(x, y, w, h)
private fun ObjKind.toFfi(): HeftObjKind? = when (this) {
    ObjKind.IMAGE -> HeftObjKind.IMAGE
    ObjKind.TEXT -> HeftObjKind.TEXT
    ObjKind.SHAPE -> null
}

/**
 * Ausgewähltes Bild oder Textfeld (heft.js `sel.imgId` / `sel.txtId`). [live] ist der Rahmen während
 * der Geste und danach, bis die Seite die gespeicherte Fassung zeigt; [dragging] solange der Finger liegt.
 * Bei einer gezeichneten Form (`SHAPE`) ist [shape] diese Vorschau.
 */
@Immutable
data class ObjSel(val heftPageId: String, val kind: ObjKind, val id: String, val live: ObjFrame? = null, val dragging: Boolean = false, val shape: HeftShape? = null)

/** Offenes Textfeld (heft.js `inlineEd`): [text] `null` = neues Feld bei [x]/[y]. */
@Immutable
data class TextEdit(val heftPageId: String, val x: Double, val y: Double, val text: HeftText?)

fun HeftImage.frame() = ObjFrame(x, y, w, h)

/** Die Höhe wird wie in der PWA beim Zeichnen gemessen, nicht dem gespeicherten `h` geglaubt. */
fun HeftText.frame() = ObjFrame(x, y, w ?: 400.0, heftTextHeight(this).toDouble())

/** Breite eines neuen Textfelds (heft.js `closeTextEditor`): 240–420, bis 40 vor den rechten Rand. */
fun newTextWidth(x: Double) = max(240.0, min(420.0, HeftPage.WIDTH - x - 40))

/** Unterkante des Inhalts einer Seite (heft.js `contentBottom`), mindestens 40. */
fun contentBottom(pg: HeftPageData): Double {
    var y = 40.0
    for (s in pg.strokes) for (i in 1 until s.points.size step 3) y = max(y, s.points[i].toDouble())
    for (im in pg.images) y = max(y, im.y + im.h)
    for (t in pg.texts) y = max(y, t.y + heftTextHeight(t))
    return y
}

/** Halten, bis ein Bild/Textfeld gegriffen wird (heft-input.js `PICK_HOLD_MS`). */
const val PICK_HOLD_MS = 450L

/**
 * Bilder und Textfelder einer Seite direkt auswählen (heft-input.js): Mit „Nur Stift“ wählt ein Fingertipp
 * aus, sonst (Finger zeichnet, Maus) das Halten; der Stift zeichnet immer. Eine bestehende Auswahl greift
 * jeder Zeiger: roter Knopf oben rechts löscht, blauer Griff unten rechts skaliert (Text nur in der
 * Breite), die Fläche verschiebt; Antippen eines ausgewählten Textfelds bearbeitet es. Koordinaten in
 * Seiteneinheiten; [unit] liefert die Seiteneinheiten je dp (Griffe einer Form, siehe HeftShapeEdit.kt).
 */
class ObjGesture(private val vm: HeftViewModel, private val heftPageId: String, private val unit: () -> Double) {
    private enum class Mode { NONE, MOVE, RESIZE, SHAPE }

    /** Getroffenes Element mit seinem Rahmen. */
    class Hit(val kind: ObjKind, val id: String, val frame: ObjFrame, val shape: HeftShape? = null)

    private var mode = Mode.NONE
    private var sx = 0.0
    private var sy = 0.0
    private var lx = 0.0
    private var ly = 0.0
    private var orig = ObjFrame(0.0, 0.0, 0.0, 0.0)
    private var tapEdit = false
    private var shapeDrag: ShapeDrag? = null

    /** Gerade wird ein Element verschoben oder skaliert. */
    val busy get() = mode != Mode.NONE

    /** Rahmen wie er gerade zu sehen ist (Vorschau vor dem gespeicherten Stand). */
    private fun shown(sel: ObjSel, stored: ObjFrame) = sel.live ?: stored

    /** Oberstes Element unter dem Punkt (Textfelder vor Bildern); `tap`: ohne seitenfüllende Bilder. */
    fun hit(xf: Float, yf: Float, tap: Boolean = false): Hit? {
        val pg = vm.page(heftPageId).value ?: return null
        val x = xf.toDouble()
        val y = yf.toDouble()
        // Eine getroffene Linie gewinnt: Formen liegen über den Bildern und meist um einen Text herum.
        if (vm.tools.tool.writes) shapeAt(pg, x, y, unit())?.let { return Hit(ObjKind.SHAPE, it.id, ObjFrame(0.0, 0.0, 0.0, 0.0), it.shape) }
        // funktion: heft.seitenhintergrund
        // Der Seitenhintergrund (PDF-Seite, Arbeitsblatt) ist kein Element: nie antippen oder greifen.
        val textFrames = pg.texts.map { it.frame() }
        val imageFrames = pg.images.map { it.frame() }
        val hit = heftHitObject(
            images = imageFrames.map { it.toFfi() },
            imageBackgrounds = pg.images.map { it.background },
            texts = textFrames.map { it.toFfi() },
            x = x,
            y = y,
            pageHeight = pg.height,
            tap = tap,
        ) ?: return null
        val idx = hit.index.toInt()
        return when (hit.kind) {
            HeftObjKind.TEXT -> pg.texts.getOrNull(idx)?.let { Hit(ObjKind.TEXT, it.id, textFrames[idx]) }
            HeftObjKind.IMAGE -> pg.images.getOrNull(idx)?.let { Hit(ObjKind.IMAGE, it.id, imageFrames[idx]) }
        }
    }

    /** Die bestehende Auswahl dieser Seite greifen (Löschknopf, Griff, Fläche); false = nicht getroffen. */
    fun grab(xf: Float, yf: Float, finger: Boolean, pen: Boolean): Boolean {
        val sel = vm.objSel?.takeIf { it.heftPageId == heftPageId } ?: return false
        val pg = vm.page(heftPageId).value ?: return false
        if (sel.kind == ObjKind.SHAPE) {
            if (!vm.tools.tool.writes) return false
            val shape = sel.shape ?: pg.strokes.find { it.id == sel.id }?.shape ?: return false
            val grip = heftShapeGrip(shape, xf.toDouble(), yf.toDouble(), unit(), pg.height, pen) ?: return false
            startShape(shape, grip, xf, yf)
            return true
        }
        val stored = when (sel.kind) {
            ObjKind.SHAPE -> null
            ObjKind.TEXT -> pg.texts.find { it.id == sel.id }?.frame()
            ObjKind.IMAGE -> pg.images.find { it.id == sel.id }?.frame()
        } ?: return false
        val f = shown(sel, stored)
        val x = xf.toDouble()
        val y = yf.toDouble()
        val grip = heftObjectGrip(f.toFfi(), x, y, finger, allowDelete = true) ?: return false
        when (grip) {
            HeftObjGrip.DELETE -> vm.removeObject()
            HeftObjGrip.RESIZE -> start(Mode.RESIZE, x, y, f)
            HeftObjGrip.MOVE -> { start(Mode.MOVE, x, y, f); tapEdit = sel.kind == ObjKind.TEXT }
        }
        return true
    }

    /** Halten hat [h] gegriffen: auswählen und mit demselben Zeiger verschieben. */
    fun pick(h: Hit, xf: Float, yf: Float) {
        vm.selectObject(heftPageId, h.kind, h.id)
        if (h.shape != null) { startShape(h.shape, HeftShapeGrip.Body, xf, yf); return }
        start(Mode.MOVE, xf.toDouble(), yf.toDouble(), h.frame)
    }

    /** Fingertipp („Nur Stift“): Element wählen, daneben die Auswahl aufheben. */
    fun tap(xf: Float, yf: Float) {
        val h = hit(xf, yf, tap = true)
        if (h != null) vm.selectObject(heftPageId, h.kind, h.id) else vm.clearObject()
    }

    /** Ein neuer Strich hebt die Auswahl auf. */
    fun clear() = vm.clearObject()

    private fun start(m: Mode, x: Double, y: Double, f: ObjFrame) {
        mode = m
        sx = x
        sy = y
        lx = x
        ly = y
        orig = f
        tapEdit = false
        vm.objectPreview(f, dragging = true)
    }

    private fun startShape(shape: HeftShape, grip: HeftShapeGrip, xf: Float, yf: Float) {
        mode = Mode.SHAPE
        shapeDrag = ShapeDrag(shape, grip, HeftSpot(xf.toDouble(), yf.toDouble()))
        vm.shapePreview(shape)
    }

    fun move(xf: Float, yf: Float) {
        if (mode == Mode.SHAPE) {
            val h = vm.page(heftPageId).value?.height ?: HeftPage.HEIGHT.toDouble()
            shapeDrag?.let { vm.shapePreview(it.to(xf.toDouble(), yf.toDouble(), unit(), h)) }
            return
        }
        val sel = vm.objSel ?: return
        val kind = sel.kind.toFfi() ?: return
        val grip = when (mode) {
            Mode.NONE, Mode.SHAPE -> return
            Mode.MOVE -> HeftObjGrip.MOVE
            Mode.RESIZE -> HeftObjGrip.RESIZE
        }
        lx = xf.toDouble()
        ly = yf.toDouble()
        val pageH = vm.page(heftPageId).value?.height ?: HeftPage.HEIGHT.toDouble()
        val f = heftDragObject(orig.toFfi(), kind, grip, lx - sx, ly - sy, pageH).toLocal()
        vm.objectPreview(f, dragging = true)
    }

    fun up() {
        if (mode == Mode.SHAPE) { endShape(); return }
        // Kaum bewegt = Antippen: ein ausgewähltes Textfeld öffnet sich zum Bearbeiten.
        if (mode == Mode.MOVE && tapEdit && hypot(lx - sx, ly - sy) < 4) {
            mode = Mode.NONE
            vm.objectPreview(orig, dragging = true)
            vm.objectRelease(orig)
            val sel = vm.objSel ?: return
            vm.page(heftPageId).value?.texts?.find { it.id == sel.id }?.let { vm.editText(heftPageId, it) }
            return
        }
        if (mode != Mode.NONE) vm.objectRelease(orig)
        mode = Mode.NONE
    }

    private fun endShape() {
        mode = Mode.NONE
        shapeDrag = null
        vm.shapeRelease()
    }

    fun cancel() {
        if (mode == Mode.SHAPE) { shapeDrag?.let { vm.shapePreview(it.orig) }; endShape(); return }
        if (mode != Mode.NONE) { vm.objectPreview(orig, dragging = true); vm.objectRelease(orig) }
        mode = Mode.NONE
    }
}

private val SelBlue = Color(0xFF2F6FED)
private val DelRed = Color(0xFFE0483E)
private val selDash = floatArrayOf(6f, 4f)

/** Auswahlrahmen eines Bilds oder Textfelds (heft.js `drawSelection`): gestrichelt, Griff und Löschknopf. */
fun DrawScope.drawObjSelection(f: ObjFrame, k: Float) {
    val x = f.x.toFloat() * k
    val y = f.y.toFloat() * k
    val w = f.w.toFloat() * k
    val h = f.h.toFloat() * k
    drawRect(SelBlue, Offset(x, y), Size(w, h), style = DrawStroke(1.5f * k, pathEffect = PathEffect.dashPathEffect(selDash.map { it * k }.toFloatArray())))
    drawCircle(SelBlue, 7f * k, Offset(x + w, y + h))
    drawCircle(DelRed, 9f * k, Offset(x + w, y))
    val a = 4f * k
    drawLine(Color.White, Offset(x + w - a, y - a), Offset(x + w + a, y + a), 2f * k)
    drawLine(Color.White, Offset(x + w + a, y - a), Offset(x + w - a, y + a), 2f * k)
}

/**
 * Textfeld zum Schreiben über der Seite (heft.js `openTextEditor`, `.heft-text-editor`): Enter bzw.
 * „Fertig“ speichert, Umschalt+Enter bricht um, Esc verwirft, Fokusverlust speichert.
 */
@Composable
fun HeftTextEditor(vm: HeftViewModel, edit: TextEdit, k: Float) {
    val t = edit.text
    val size = (t?.size ?: 30.0).toFloat()
    val w = (t?.w ?: newTextWidth(edit.x)).toFloat()
    val color = HeftPalette.color(t?.color ?: vm.tools.color)
    val c = Impala.colors
    val density = LocalDensity.current
    val focus = remember { FocusRequester() }
    var focused by remember(edit) { mutableStateOf(false) }
    var value by remember(edit) { mutableStateOf(TextFieldValue(vm.textDraft, TextRange(vm.textDraft.length))) }
    val shape = RoundedCornerShape(Radius.sm)
    BasicTextField(
        value = value,
        onValueChange = { LearningInput.typed(); value = it; vm.updateDraft(it.text) },
        modifier = Modifier
            .offset { IntOffset((edit.x * k).roundToInt(), (edit.y * k).roundToInt()) }
            .width(with(density) { max(80f, w * k).toDp() })
            .background(Color.White.copy(alpha = 0.93f), shape)
            .border(with(density) { 1.5f.toDp() }, c.accent, shape)
            .padding(with(density) { (10f * k).toDp() })
            .focusRequester(focus)
            .onFocusChanged { if (it.isFocused) focused = true else if (focused) vm.closeText(commit = true) }
            .onPreviewKeyEvent { ev ->
                if (ev.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                when {
                    ev.key == Key.Escape -> { vm.closeText(commit = false); true }
                    ev.key == Key.Enter && !ev.isShiftPressed -> { vm.closeText(commit = true); true }
                    else -> false
                }
            },
        textStyle = TextStyle(color = color, fontSize = with(density) { (size * k).toSp() }, lineHeight = 1.4.em, fontWeight = FontWeight.Medium),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { vm.closeText(commit = true) }),
        cursorBrush = SolidColor(c.accent),
    )
    LaunchedEffect(edit) { focus.requestFocus() }
}
