package org.impala67.app.heft

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import org.json.JSONArray
import org.json.JSONObject

/**
 * Seitenmaße des Kerns (`impala_heft::PAGE_W/PAGE_H`, in der PWA `heft-document-core.js`). Die Breite ist
 * immer [WIDTH]; die Höhe hat jede Seite selbst (`HeftPageData.height`), [HEIGHT] (A4) gilt für leere
 * oder noch nicht geladene Seiten.
 */
object HeftPage {
    const val WIDTH = 1000f
    const val HEIGHT = 1414f
    const val RATIO = WIDTH / HEIGHT

    /** Seitenverhältnis (Breite : Höhe) einer Seite der Höhe [height]. */
    fun ratio(height: Float) = WIDTH / height
}

/**
 * Werkzeuge der Werkzeugleiste. Der Laser zeichnet nur flüchtig, nichts wird gespeichert. Bilder und
 * Textfelder brauchen kein eigenes Werkzeug: Antippen bzw. Halten wählt sie aus (heft-input.js).
 */
enum class HeftTool {
    PEN, MARKER, ERASER, LASSO, LASER;

    /** Stift und Marker schreiben mit Farbe und Dicke. */
    val writes get() = this == PEN || this == MARKER

    /** Ein zweiter Tipp öffnet Optionen (Lasso und Laser haben keine). */
    val hasOptions get() = this == PEN || this == MARKER || this == ERASER
}

/** Wohin „Seite hinzufügen“ die neue Seite legt (heft-toolbar-ui.js `POS`). */
enum class InsertPos(val label: String) { BEFORE("Davor"), AFTER("Danach"), LAST("Am Ende") }

/** Papiertypen des Kerns mit ihren Namen aus `heft-tools.js` (`PAPERS`). */
enum class Paper(val id: String, val label: String) {
    LINED("lined", "Liniert"), GRID("grid", "Kariert"), DOTS("dots", "Punkte"), BLANK("blank", "Blanko");

    companion object {
        fun of(id: String) = entries.firstOrNull { it.id == id } ?: LINED
    }
}

/** Farben und Dicken aus `heft-tools.js` (`COLORS`, `SIZES`, Radierergrößen aus `heft-toolbar-ui.js`). */
object HeftPalette {
    val colors = listOf("#1c1c1e", "#2f6fed", "#e0483e", "#1f9d55", "#f5b800", "#8b7cc8")
    val sizes = listOf("Fein" to 1.6, "Mittel" to 3.0, "Breit" to 5.5)
    val eraser = listOf("Klein" to 10.0, "Mittel" to 16.0, "Groß" to 30.0)
    /** Radier-Arten wie heft-toolbar-ui.js: Wert, Beschriftung, Hinweis. */
    val eraserModes = listOf(
        Triple("precise", "Präzise", "Nur die überfahrene Stelle radieren"),
        Triple("stroke", "Strich", "Ganze Striche radieren"),
    )

    /** CSS-Farbe des Kerns (`#rrggbb`, selten `#rgb`) → Android-ARGB; unlesbares wird Tintenschwarz. */
    fun parse(css: String): Int = runCatching { android.graphics.Color.parseColor(css) }.getOrDefault(0xFF1C1C1E.toInt())

    fun color(css: String) = Color(parse(css))
}

/** Ein Stift der Favoritenleiste (`DEFAULT_PENS`). */
@Immutable
data class PenSlot(val color: String, val size: Double)

/** Werkzeugzustand (in der PWA `tool`, `color`, `size`, `pens`, `penSlot`, `eraserSize`, `onlyPen`). */
@Immutable
data class HeftTools(
    val tool: HeftTool = HeftTool.PEN,
    val pens: List<PenSlot> = listOf(PenSlot("#1c1c1e", 3.0), PenSlot("#2f6fed", 3.0), PenSlot("#e0483e", 1.6)),
    val penSlot: Int = 0,
    /** Aktuelle Farbe und Dicke (`H.color`, `H.size`): Stift und Marker teilen sie wie in der PWA. */
    val color: String = pens[penSlot].color,
    val size: Double = pens[penSlot].size,
    val eraserSize: Double = 16.0,
    /** Wie GoodNotes: `precise` schneidet nur die überfahrene Stelle, `stroke` nimmt ganze Striche (heft-tools.js `eraserMode`). */
    val eraserMode: String = "precise",
    /** Standard wie in der PWA: nur der Stift zeichnet, der Finger scrollt und zoomt. */
    val onlyPen: Boolean = true,
    /** Optionsleiste (Farbe/Dicke bzw. Radiergröße) offen. */
    val expanded: Boolean = false,
    /** Leiste eingeklappt auf eine kleine Kapsel mit Farbpunkt (heft.js `chromeMin`). */
    val collapsed: Boolean = false,
) {
    /** Gespeicherter Teil wie `saveToolPrefs` (heft-tools.js); das Werkzeug selbst startet immer als Stift. */
    fun toJson(): String = JSONObject()
        .put("color", color).put("size", size).put("onlyPen", onlyPen).put("eraserSize", eraserSize).put("eraserMode", eraserMode).put("penSlot", penSlot).put("collapsed", collapsed)
        .put("pens", JSONArray(pens.map { JSONObject().put("color", it.color).put("size", it.size) }))
        .toString()

    companion object {
        /** `loadToolPrefs`: fehlende oder kaputte Werte fallen auf den Standard zurück. */
        fun fromJson(json: String): HeftTools {
            val d = HeftTools()
            val o = runCatching { JSONObject(json) }.getOrNull() ?: return d
            val arr = o.optJSONArray("pens")
            val pens = d.pens.mapIndexed { i, p ->
                val e = arr?.optJSONObject(i)
                PenSlot(e?.optString("color")?.ifEmpty { null } ?: p.color, e?.optDouble("size")?.takeUnless { it.isNaN() } ?: p.size)
            }
            val slot = o.optInt("penSlot", 0).takeIf { it in pens.indices } ?: 0
            // Das Heft startet immer mit dem aktiven Stift-Favoriten (wie `heft.js:99`), damit Farbpunkt und
            // Schreibfarbe übereinstimmen – auch wenn zuletzt der Marker eine andere Farbe hatte.
            return HeftTools(
                pens = pens, penSlot = slot,
                color = pens[slot].color,
                size = pens[slot].size,
                eraserSize = o.optDouble("eraserSize").takeUnless { it.isNaN() } ?: d.eraserSize,
                eraserMode = if (o.optString("eraserMode") == "stroke") "stroke" else "precise",
                onlyPen = o.optBoolean("onlyPen", true),
                collapsed = o.optBoolean("collapsed", false),
            )
        }
    }
}
