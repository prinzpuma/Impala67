package org.impala67.app.ui.shell

import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable
import uniffi.impala_ffi.PracticeKind

/** Ziele der App (Navigation 3). Serialisierbar, damit der Back-Stack Prozess-Neustarts übersteht. */
@Serializable data object HomeRoute : NavKey
@Serializable data class PageRoute(val id: String) : NavKey
@Serializable data object StudyRoute : NavKey
@Serializable data object SearchRoute : NavKey
@Serializable data object ConflictsRoute : NavKey
@Serializable data object TrashRoute : NavKey
@Serializable data class ReviewRoute(val deck: String? = null, val feynman: Boolean = false, val practice: PracticeKind? = null) : NavKey
@Serializable data class CardBrowserRoute(val deck: String? = null, val card: String? = null) : NavKey
@Serializable data object ArchiveRoute : NavKey
@Serializable data object LibraryRoute : NavKey
/** Statistik und Lernanalyse der Karteikarten, eines Stapels oder (`null`) aller. */
@Serializable data class StatsRoute(val deck: String? = null) : NavKey
/** Archiv der Karteikarten (Anki-Tab „Archiv“). */
@Serializable data object CardArchiveRoute : NavKey
@Serializable data object GraphRoute : NavKey
/** Daily-Notes-Kalender (render.js `renderDaily`). */
@Serializable data object DailyRoute : NavKey
/** Eingebettete PDF-Ansicht (pdfs.js) für eine Datei des Kerns. */
@Serializable data class PdfRoute(val fileId: String, val title: String) : NavKey
/** Chat im eigenen Tab (`chat:<id>`); unbekannte ID = neuer Chat mit dieser ID. */
@Serializable data class ChatRoute(val id: String) : NavKey

/** Hauptbereiche, zu denen [ShellNav.go] wechselt. */
enum class TopLevel(val route: NavKey) {
    Home(HomeRoute),
    Study(StudyRoute),
}

/** Gehört ein Ziel zu den Karteikarten? Dann zeigt die Seitenleiste den Stapelbaum. */
fun NavKey.isStudy(): Boolean = when (this) {
    StudyRoute, is ReviewRoute, is CardBrowserRoute, is StatsRoute, CardArchiveRoute -> true
    else -> false
}
