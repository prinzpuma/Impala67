package org.impala67.app.heft

import android.content.Context
import android.content.SharedPreferences
import java.util.concurrent.ConcurrentHashMap

/**
 * Ansicht eines Hefts wie `anchor()` in heft-viewport.js: Seite [page], Bildschirmmitte als Bruchteil der Seite
 * ([fx], [fy]) und Zoom relativ zur Passbreite. So passt sie auch nach dem Drehen oder in einem anderen Fenster.
 */
class HeftView(val page: Int, val fx: Float, val fy: Float, val zoom: Float)

/**
 * Zuletzt gesehener Ausschnitt je Heft (PWA: `impala67HeftView`): Gerätewahl, bleibt über Neustarts erhalten.
 * Eigener Speicher neben [HeftLastPage], damit dort eine reine Seitenzahl bleibt.
 */
// funktion: heft.letzte-ansicht
object HeftLastView {
    private val views = ConcurrentHashMap<String, HeftView>()
    private var prefs: SharedPreferences? = null

    fun init(context: Context) {
        val sp = context.getSharedPreferences("impala67HeftView", Context.MODE_PRIVATE)
        sp.all.forEach { (id, v) -> (v as? String)?.let(::parse)?.let { views[id] = it } }
        prefs = sp
    }

    operator fun get(pageId: String): HeftView? = views[pageId]

    operator fun set(pageId: String, view: HeftView) {
        val text = "${view.page};${view.fx};${view.fy};${view.zoom}"
        val old = views.put(pageId, view)
        if (old != null && old.page == view.page && old.fx == view.fx && old.fy == view.fy && old.zoom == view.zoom) return
        prefs?.edit()?.putString(pageId, text)?.apply()
    }

    private fun parse(s: String): HeftView? {
        val p = s.split(';')
        val page = p.getOrNull(0)?.toIntOrNull()?.takeIf { it >= 0 } ?: return null
        val n = p.drop(1).mapNotNull { it.toFloatOrNull()?.takeIf(Float::isFinite) }
        return if (n.size == 3) HeftView(page, n[0], n[1], n[2]) else null
    }
}
