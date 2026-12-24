package org.impala67.app.heft

import android.graphics.Matrix
import android.os.Build
import android.os.SystemClock
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.ViewConfiguration
import androidx.ink.authoring.InProgressStrokeId
import androidx.ink.authoring.InProgressStrokesFinishedListener
import androidx.ink.authoring.InProgressStrokesView
import androidx.ink.strokes.Stroke
import uniffi.impala_ffi.HeftLassoTouch
import uniffi.impala_ffi.HeftShape
import uniffi.impala_ffi.HeftSpot
import uniffi.impala_ffi.heftFitShape
import uniffi.impala_ffi.heftLassoTouchAction
import uniffi.impala_ffi.heftPullHeldShape
import kotlin.math.hypot

/** Ereignisse einer Seite an ihren Besitzer (Zeichnen, Radieren, Lasso; Koordinaten in Seiteneinheiten). */
interface PageInputSink {
    fun strokeFinished(tool: String, color: String, size: Double, points: List<Float>)
    /** Erkannte Form als Vorschau (`null`: Vorschau weg). */
    fun shapePreview(shape: HeftShape?, color: String, size: Double)
    /** Gehaltene Form fertig: speichern. */
    fun shapeFinished(shape: HeftShape, color: String, size: Double)
    /** Stift oder Radierer liegt auf (Leisten treten zurück) bzw. ist abgehoben. */
    fun writing(on: Boolean)
    fun eraseMove(x: Float, y: Float)
    fun eraseEnd()
    /** Aus dem Radieren mit dem Finger wurde ein Zoom: das eben Radierte zurücknehmen. */
    fun eraseCancel()
    /** Radierer-Ring im Schweben (S-Pen-Taste oder Radierer über dem Blatt, ohne zu radieren). */
    fun eraseHover(x: Float, y: Float)
    fun eraseHoverEnd()
    val lasso: LassoGesture
    /** Fingertipp neben die Auswahl: Lasso beenden. */
    fun lassoDismiss()
    /** Bilder und Textfelder direkt auswählen, verschieben, skalieren. */
    val objects: ObjGesture
    /** Jede angenommene Berührung der Seite (schließt z. B. ein offenes Textfeld). */
    fun touchStart()
}

/** Seite unter einem Zeiger: Empfänger und Lage auf dem Bildschirm (links/oben in Pixeln, [k] Pixel je Seiteneinheit). */
class PageHit(val sink: PageInputSink, val left: Float, val top: Float, val k: Float)

/** Die Ansicht hinter der Stift-Ebene: Seite unter einem Punkt finden, verschieben und mit Schwung auslaufen lassen. */
interface PageInputHost {
    fun locate(x: Float, y: Float): PageHit?
    /** Verschieben um Bildschirmpixel (Finger nach rechts/unten = Inhalt folgt). */
    fun pan(dx: Float, dy: Float)
    /** Loslassen mit Schwung (Pixel je Sekunde). */
    fun fling(vx: Float, vy: Float)
    /** Laufenden Schwung anhalten (neue Berührung). */
    fun stopFling()
}

/** Handballen-Schutz (heft-input.js `PEN_GRACE_MS`): kurz nach dem Stift zählt ein Finger nicht. */
private const val PEN_GRACE_MS = 400L
private var lastPenUpAt = 0L

/** Stift kürzlich abgehoben: Finger-Gesten (Tippen, Zoom) zählen dann nicht (Handballen). */
fun penRecently() = SystemClock.uptimeMillis() - lastPenUpAt < PEN_GRACE_MS

/** Halten ohne Bewegung, bis aus dem Strich eine Form wird (heft-input.js `armHoldSnap`). */
private const val SNAP_HOLD_MS = 550L

/** So weit (Seiteneinheiten) darf der Stift beim Halten wandern. */
private const val SNAP_SLOP = 6f

/** Laser (heft-input.js): rot, 7 breit, verschwindet 900 ms nach dem Abheben. */
private const val LASER_COLOR = "#ef4444"
private const val LASER_SIZE = 7.0
private const val LASER_FADE_MS = 900L

/** Seitentaste des Stifts (z. B. Samsung S-Pen); manche Geräte melden sie als Secondary-Button. */
private const val STYLUS_ERASE_BUTTONS = MotionEvent.BUTTON_STYLUS_PRIMARY or MotionEvent.BUTTON_SECONDARY

/** Bis zu diesem Weg (Seiteneinheiten) wird ein gerade begonnener Strich beim Drücken der S-Pen-Taste verworfen. */
private const val HOLD_ERASE_CANCEL_DIST = 10f

/**
 * Stifteingabe des Hefts (in der PWA `heft-input.js`): eine `InProgressStrokesView` über der ganzen
 * Ansicht (Frontbuffer, geringe Latenz, Größe = Bildschirm statt Seite). Beim Aufsetzen sucht [locate]
 * die Seite unter dem Zeiger; deren Empfänger bekommt die ganze Geste in Seiteneinheiten. Die
 * MotionEvent→Welt-Matrix rechnet Bildschirmpixel in Seiteneinheiten um, Strichkoordinaten sind gleich
 * Seitenkoordinaten. Der Finger scrollt und zoomt, solange „nur Stift“ gilt.
 */
class PageInput(
    private val view: InProgressStrokesView,
    private val host: PageInputHost,
    private val currentTools: () -> HeftTools,
) {
    /** Seite der laufenden Geste: Empfänger, Bildschirmlage und Pixel je Seiteneinheit (beim Aufsetzen festgelegt). */
    private var sink: PageInputSink = NoSink
    private var k = 1f
    private var ox = 0f
    private var oy = 0f
    private val tools: HeftTools get() = currentTools()

    private class Meta(val tool: String, val color: String, val size: Double, val laser: Boolean, val sink: PageInputSink)

    private val running = HashMap<InProgressStrokeId, Meta>()
    private val identity = Matrix()
    private var current: InProgressStrokeId? = null
    private var pointerId = -1
    /** Die laufende Geste führt ein Finger (kein Stift, keine Maus). */
    private var fingerActive = false
    private var mode = Mode.INK
    /** Radieren wurde temporär über die gedrückte S-Pen-Seitentaste gestartet (endet beim Loslassen). */
    private var holdErase = false
    private var hoverSink: PageInputSink? = null

    private enum class Mode { INK, ERASE, LASSO, OBJ, PAN, IDLE }

    /** Verschieben (Finger bei „nur Stift“, alles neben den Seiten). */
    private val velocity = VelocityTracker.obtain()
    private val slop = ViewConfiguration.get(view.context).scaledTouchSlop.toFloat()
    private var lastX = 0f
    private var lastY = 0f
    private var travel = 0f
    private var dragging = false

    /** Finger (wenn er zeichnet) oder Maus liegt auf einem Bild/Textfeld: Halten greift es. */
    private var pickHit: ObjGesture.Hit? = null
    private val pick = Runnable { holdPick() }

    /** Punkte des laufenden Strichs in Seiteneinheiten `[x, y, druck, …]` (für die Formerkennung). */
    private val pts = ArrayList<Float>()
    private var anchorX = 0f
    private var anchorY = 0f
    private var snapped: HeftShape? = null
    /** Form, wie sie erkannt wurde, und die Stelle des Stifts dabei: von hier aus formt Weiterziehen um. */
    private var snapBase: HeftShape? = null
    private var snapFrom = HeftSpot(0.0, 0.0)
    private var meta: Meta? = null
    private val snap = Runnable { trySnap() }

    init {
        // Kein `eagerInit()`: Der Frontbuffer-SurfaceControl darf erst beim ersten echten Strich entstehen,
        // wenn Rotation, Systemleisten und Fensterposition (`positionInWindow`) fertig gelayoutet sind.
        view.addFinishedStrokesListener(object : InProgressStrokesFinishedListener {
            override fun onStrokesFinished(strokes: Map<InProgressStrokeId, Stroke>) {
                val done = HashSet<InProgressStrokeId>()
                for ((id, stroke) in strokes) {
                    val info = running.remove(id)
                    if (info?.laser == true) {
                        // Laserstriche werden nie gespeichert und verschwinden nach kurzer Zeit.
                        view.postDelayed({ view.removeFinishedStrokes(setOf(id)) }, LASER_FADE_MS)
                        continue
                    }
                    done += id
                    if (info != null) info.sink.strokeFinished(info.tool, info.color, info.size, HeftInk.points(stroke))
                }
                // Erst zwei Frames später entfernen: bis dahin zeichnet die Seite den Strich selbst.
                if (done.isNotEmpty()) view.postOnAnimation { view.postOnAnimation { view.removeFinishedStrokes(done) } }
            }
        })
    }

    private fun px(x: Float) = (x - ox) / k
    private fun py(y: Float) = (y - oy) / k

    private fun accepts(type: Int) = when (type) {
        MotionEvent.TOOL_TYPE_STYLUS, MotionEvent.TOOL_TYPE_ERASER, MotionEvent.TOOL_TYPE_MOUSE -> true
        else -> !tools.onlyPen
    }

    fun onHover(ev: MotionEvent): Boolean {
        if (pointerId != -1) { clearHover(); return false }
        when (ev.actionMasked) {
            MotionEvent.ACTION_HOVER_EXIT -> { clearHover(); return false }
            MotionEvent.ACTION_HOVER_ENTER, MotionEvent.ACTION_HOVER_MOVE,
            MotionEvent.ACTION_BUTTON_PRESS, MotionEvent.ACTION_BUTTON_RELEASE -> {
                val eraser = isStylusEraser(ev, 0) || (isPen(ev.getToolType(0)) && tools.tool == HeftTool.ERASER)
                if (!eraser) { clearHover(); return false }
                val hit = host.locate(ev.x, ev.y)
                if (hit == null) { clearHover(); return false }
                if (hoverSink !== hit.sink) hoverSink?.eraseHoverEnd()
                hoverSink = hit.sink
                hit.sink.eraseHover((ev.x - hit.left) / hit.k, (ev.y - hit.top) / hit.k)
                return true
            }
            else -> return false
        }
    }

    private fun clearHover() {
        hoverSink?.eraseHoverEnd()
        hoverSink = null
    }

    fun onTouch(ev: MotionEvent): Boolean {
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                clearHover()
                val i = ev.actionIndex
                if (pointerId != -1) {
                    // Stift setzt auf, während ein Finger verschiebt, zeichnet, radiert oder zieht: Das war der
                    // Handballen. Angefangenes zurücknehmen, der Stift gewinnt (heft-input.js `onDown`).
                    if (!fingerActive || !isPen(ev.getToolType(i))) return true
                    abort(finger = true)
                }
                fingerActive = ev.getToolType(i) == MotionEvent.TOOL_TYPE_FINGER
                host.stopFling()
                val hit = host.locate(ev.getX(i), ev.getY(i)) ?: return startPan(ev, i)
                sink = hit.sink
                k = hit.k
                ox = hit.left
                oy = hit.top
                val type = ev.getToolType(i)
                val finger = type == MotionEvent.TOOL_TYPE_FINGER
                val buttonErase = isStylusButtonErase(ev, i)
                val stylusEraser = type == MotionEvent.TOOL_TYPE_ERASER || buttonErase
                val lasso = tools.tool == HeftTool.LASSO && !stylusEraser
                val picks = tools.tool != HeftTool.LASSO && tools.tool != HeftTool.LASER && tools.tool != HeftTool.ERASER && !stylusEraser
                // Eine bestehende Auswahl greift jeder Zeiger (auch der Finger bei „Nur Stift“).
                val pen = type == MotionEvent.TOOL_TYPE_STYLUS
                if (picks && !(finger && penRecently()) && sink.objects.grab(px(ev.getX(i)), py(ev.getY(i)), finger, pen)) {
                    pointerId = ev.getPointerId(i)
                    view.parent?.requestDisallowInterceptTouchEvent(true)
                    mode = Mode.OBJ
                    return true
                }
                if (lasso) {
                    val x = px(ev.getX(i))
                    val y = py(ev.getY(i))
                    if (finger && tools.onlyPen) {
                        // „Nur Stift“: auf der Auswahl greift der Finger, daneben beendet er eine aktive Auswahl;
                        // ohne Auswahl scrollt der Finger, ohne das Lasso-Werkzeug abzuwählen.
                        if (!sink.lasso.hasSelection()) return startPan(ev, i)
                        when (heftLassoTouchAction(true, true, sink.lasso.onSelection(x, y, finger))) {
                            HeftLassoTouch.DISMISS -> { if (!penRecently()) sink.lassoDismiss(); return startPan(ev, i) }
                            HeftLassoTouch.INTERACT, HeftLassoTouch.NONE -> Unit
                        }
                    }
                } else if (!accepts(type)) {
                    return startPan(ev, i)
                }
                pointerId = ev.getPointerId(i)
                view.parent?.requestDisallowInterceptTouchEvent(true)
                sink.touchStart()
                mode = when {
                    lasso -> Mode.LASSO
                    tools.tool == HeftTool.ERASER || stylusEraser -> Mode.ERASE
                    else -> Mode.INK
                }
                holdErase = mode == Mode.ERASE && tools.tool != HeftTool.ERASER && type != MotionEvent.TOOL_TYPE_ERASER && buttonErase
                when (mode) {
                    Mode.ERASE -> { sink.objects.clear(); sink.writing(true); erase(ev, i, history = false) }
                    Mode.LASSO -> sink.lasso.down(px(ev.getX(i)), py(ev.getY(i)), finger)
                    Mode.INK -> {
                        sink.objects.clear()
                        begin(ev, i)
                        val x = px(ev.getX(i))
                        val y = py(ev.getY(i))
                        if (picks && type != MotionEvent.TOOL_TYPE_STYLUS && tools.tool.writes) {
                            pickHit = sink.objects.hit(x, y)?.also { view.postDelayed(pick, PICK_HOLD_MS) }
                        }
                    }
                    Mode.OBJ, Mode.PAN, Mode.IDLE -> Unit
                }
                return true
            }
            MotionEvent.ACTION_MOVE -> {
                val i = ev.findPointerIndex(pointerId)
                if (i < 0) return pointerId != -1
                val buttonErase = isStylusButtonErase(ev, i)
                when (mode) {
                    Mode.ERASE -> {
                        if (holdErase && !buttonErase) {
                            sink.eraseEnd()
                            sink.writing(false)
                            holdErase = false
                            mode = Mode.IDLE
                        } else {
                            erase(ev, i, history = true)
                        }
                    }
                    Mode.IDLE -> {
                        if (buttonErase) startHoldErase(ev, i)
                    }
                    Mode.LASSO -> {
                        if (buttonErase) {
                            sink.lasso.cancel()
                            startHoldErase(ev, i)
                        } else {
                            sink.lasso.move(px(ev.getX(i)), py(ev.getY(i)))
                        }
                    }
                    Mode.OBJ -> sink.objects.move(px(ev.getX(i)), py(ev.getY(i)))
                    Mode.INK -> {
                        if (buttonErase) switchToHoldErase(ev, i)
                        else inkMove(ev, i)
                    }
                    Mode.PAN -> panMove(ev, i)
                }
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                if (ev.getPointerId(ev.actionIndex) != pointerId) return pointerId != -1
                when (mode) {
                    Mode.ERASE -> sink.eraseEnd()
                    Mode.LASSO -> sink.lasso.up()
                    Mode.OBJ -> sink.objects.up()
                    Mode.INK -> inkUp(ev)
                    Mode.PAN -> panUp(ev)
                    Mode.IDLE -> Unit
                }
                if (ev.getToolType(ev.actionIndex) != MotionEvent.TOOL_TYPE_FINGER) lastPenUpAt = SystemClock.uptimeMillis()
                reset()
                return true
            }
            MotionEvent.ACTION_CANCEL -> {
                if (pointerId == -1) return false
                abort(fingerActive, ev)
                return true
            }
        }
        return pointerId != -1
    }

    /** Laufende Geste abbrechen; Radiertes vom Finger kommt zurück, Radiertes vom Stift bleibt. */
    private fun abort(finger: Boolean, ev: MotionEvent? = null) {
        when (mode) {
            Mode.ERASE -> if (finger) sink.eraseCancel() else sink.eraseEnd()
            Mode.LASSO -> sink.lasso.cancel()
            Mode.OBJ -> sink.objects.cancel()
            Mode.INK -> {
                current?.let { running.remove(it); view.cancelStroke(it, ev) }
                if (snapped != null) meta?.let { sink.shapePreview(null, it.color, it.size) }
            }
            Mode.PAN, Mode.IDLE -> Unit
        }
        reset()
    }

    private fun isPen(type: Int) = type == MotionEvent.TOOL_TYPE_STYLUS || type == MotionEvent.TOOL_TYPE_ERASER

    private fun isStylusButtonErase(ev: MotionEvent, i: Int) =
        ev.getToolType(i) == MotionEvent.TOOL_TYPE_STYLUS && (ev.buttonState and STYLUS_ERASE_BUTTONS) != 0

    private fun isStylusEraser(ev: MotionEvent, i: Int) =
        ev.getToolType(i) == MotionEvent.TOOL_TYPE_ERASER || isStylusButtonErase(ev, i)

    private fun startHoldErase(ev: MotionEvent, i: Int) {
        holdErase = true
        mode = Mode.ERASE
        sink.objects.clear()
        sink.writing(true)
        erase(ev, i, history = false)
    }

    /** S-Pen-Taste während eines Strichs gedrückt: winzigen Ansatz verwerfen, sonst Strich abschließen und radieren. */
    private fun switchToHoldErase(ev: MotionEvent, i: Int) {
        view.removeCallbacks(snap)
        cancelPick()
        if (snapped == null && !movedBeyond(HOLD_ERASE_CANCEL_DIST)) {
            current?.let { running.remove(it); view.cancelStroke(it, ev) }
        } else {
            inkUp(ev)
        }
        snapped = null
        snapBase = null
        meta = null
        pts.clear()
        current = null
        startHoldErase(ev, i)
    }

    private fun movedBeyond(dist: Float): Boolean {
        if (pts.size < 6) return false
        val x0 = pts[0]
        val y0 = pts[1]
        var j = 3
        while (j + 1 < pts.size) {
            if (hypot(pts[j] - x0, pts[j + 1] - y0) > dist) return true
            j += 3
        }
        return false
    }

    /** Verschieben beginnen (erst nach der Berührungsschwelle bewegt sich die Ansicht). */
    private fun startPan(ev: MotionEvent, i: Int): Boolean {
        pointerId = ev.getPointerId(i)
        mode = Mode.PAN
        lastX = ev.getX(i)
        lastY = ev.getY(i)
        travel = 0f
        dragging = false
        velocity.clear()
        velocity.addMovement(ev)
        return true
    }

    private fun panMove(ev: MotionEvent, i: Int) {
        velocity.addMovement(ev)
        val x = ev.getX(i)
        val y = ev.getY(i)
        var dx = x - lastX
        var dy = y - lastY
        lastX = x
        lastY = y
        if (!dragging) {
            travel += hypot(dx, dy)
            if (travel <= slop) return
            dragging = true
            // Den Weg bis zur Schwelle schlucken, damit die Seite nicht ruckt.
            val keep = (travel - slop) / travel
            dx *= keep
            dy *= keep
        }
        host.pan(dx, dy)
    }

    private fun panUp(ev: MotionEvent) {
        velocity.addMovement(ev)
        if (!dragging) return
        velocity.computeCurrentVelocity(1000)
        host.fling(velocity.getXVelocity(pointerId), velocity.getYVelocity(pointerId))
    }

    private fun begin(ev: MotionEvent, i: Int) {
        val t = tools
        val laser = t.tool == HeftTool.LASER
        val name = if (t.tool == HeftTool.MARKER) "marker" else "pen"
        val m = if (laser) Meta("pen", LASER_COLOR, LASER_SIZE, laser = true, sink) else Meta(name, t.color, t.size, laser = false, sink)
        val brush = HeftInk.brush(m.tool, m.color, m.size)
        // Welt = Seiteneinheiten: Bildschirmpixel minus Seitenecke, geteilt durch k; Strich = Welt.
        val motionToWorld = Matrix().apply { setTranslate(-ox, -oy); postScale(1f / k, 1f / k) }
        val id = view.startStroke(ev, pointerId, brush, motionToWorld, identity)
        running[id] = m
        current = id
        meta = m
        if (laser) return
        sink.writing(true)
        pts.clear()
        addPoint(px(ev.getX(i)), py(ev.getY(i)), ev.getPressure(i))
        armSnap(px(ev.getX(i)), py(ev.getY(i)))
    }

    private fun addPoint(x: Float, y: Float, p: Float) {
        pts += x; pts += y; pts += p.coerceIn(0f, 1f)
    }

    private fun inkMove(ev: MotionEvent, i: Int) {
        val base = snapBase
        if (snapped != null && base != null) {
            val unit = view.resources.displayMetrics.density / k
            val next = heftPullHeldShape(base, snapFrom, HeftSpot(px(ev.getX(i)).toDouble(), py(ev.getY(i)).toDouble()), unit.toDouble())
            snapped = next
            meta?.let { sink.shapePreview(next, it.color, it.size) }
            return
        }
        current?.let { view.addToStroke(ev, pointerId, it) }
        if (meta?.laser != false) return
        for (h in 0 until ev.historySize) addPoint(px(ev.getHistoricalX(i, h)), py(ev.getHistoricalY(i, h)), ev.getHistoricalPressure(i, h))
        val x = px(ev.getX(i))
        val y = py(ev.getY(i))
        addPoint(x, y, ev.getPressure(i))
        if (pickHit != null && pts.size >= 3 && hypot(x - pts[0], y - pts[1]) > SNAP_SLOP) cancelPick()
        if (hypot(x - anchorX, y - anchorY) > SNAP_SLOP) armSnap(x, y)
    }

    private fun cancelPick() {
        view.removeCallbacks(pick)
        pickHit = null
    }

    /** Halten auf Bild/Textfeld: angefangenen Strich verwerfen, Element greifen und weiter verschieben. */
    private fun holdPick() {
        val h = pickHit ?: return
        pickHit = null
        if (mode != Mode.INK || snapped != null || pts.size < 3) return
        val x = pts[0]
        val y = pts[1]
        view.removeCallbacks(snap)
        current?.let { running.remove(it); view.cancelStroke(it, null) }
        current = null
        meta = null
        pts.clear()
        sink.writing(false)
        mode = Mode.OBJ
        sink.objects.pick(h, x, y)
        view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    }

    private fun inkUp(ev: MotionEvent) {
        view.removeCallbacks(snap)
        val shape = snapped
        val m = meta
        if (shape != null && m != null) {
            sink.shapeFinished(shape, m.color, m.size)
            sink.shapePreview(null, m.color, m.size)
        } else {
            current?.let { view.finishStroke(ev, pointerId, it) }
        }
    }

    /** Halte-Uhr neu stellen: erst wenn der Stift 550 ms an einer Stelle bleibt, wird erkannt. */
    private fun armSnap(x: Float, y: Float) {
        anchorX = x
        anchorY = y
        view.removeCallbacks(snap)
        view.postDelayed(snap, SNAP_HOLD_MS)
    }

    /** Aus dem gehaltenen Strich eine Form machen (Kern: `heftFitShape`); der Tintenstrich verschwindet. */
    private fun trySnap() {
        val m = meta ?: return
        if (mode != Mode.INK || snapped != null || m.laser || pts.size < 8 * 3) return
        val shape = runCatching { heftFitShape(pts.toList()) }.getOrNull() ?: return
        snapped = shape
        snapBase = shape
        snapFrom = HeftSpot(pts[pts.size - 3].toDouble(), pts[pts.size - 2].toDouble())
        current?.let { running.remove(it); view.cancelStroke(it, null) }
        current = null
        sink.shapePreview(shape, m.color, m.size)
        view.performHapticFeedback(if (Build.VERSION.SDK_INT >= 30) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY)
    }

    /** Radierer: alle Zwischenpunkte der Bewegung, damit schnelle Züge keinen Strich überspringen. */
    private fun erase(ev: MotionEvent, i: Int, history: Boolean) {
        if (history) for (h in 0 until ev.historySize) sink.eraseMove(px(ev.getHistoricalX(i, h)), py(ev.getHistoricalY(i, h)))
        sink.eraseMove(px(ev.getX(i)), py(ev.getY(i)))
    }

    fun dispose() {
        // Mitten in der Geste (Drehen, Fenster verschoben): beenden, sonst blieben Leisten, Radierer und Auswahl hängen.
        if (pointerId != -1) abort(fingerActive)
        velocity.recycle()
    }

    private fun reset() {
        if (mode == Mode.INK || mode == Mode.ERASE) sink.writing(false)
        view.removeCallbacks(snap)
        cancelPick()
        snapped = null
        snapBase = null
        meta = null
        pts.clear()
        current = null
        pointerId = -1
        holdErase = false
        mode = Mode.INK
    }
}

/** Empfänger ohne Seite (vor der ersten Geste). */
private object NoSink : PageInputSink {
    override fun strokeFinished(tool: String, color: String, size: Double, points: List<Float>) = Unit
    override fun shapePreview(shape: HeftShape?, color: String, size: Double) = Unit
    override fun shapeFinished(shape: HeftShape, color: String, size: Double) = Unit
    override fun writing(on: Boolean) = Unit
    override fun eraseMove(x: Float, y: Float) = Unit
    override fun eraseEnd() = Unit
    override fun eraseCancel() = Unit
    override fun eraseHover(x: Float, y: Float) = Unit
    override fun eraseHoverEnd() = Unit
    override val lasso: LassoGesture get() = error("keine Seite")
    override fun lassoDismiss() = Unit
    override val objects: ObjGesture get() = error("keine Seite")
    override fun touchStart() = Unit
}
