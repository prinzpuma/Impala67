package org.impala67.app.ui.shell

import androidx.annotation.DrawableRes
import androidx.navigation3.runtime.NavKey
import kotlinx.serialization.Serializable
import org.impala67.app.R
import org.impala67.app.study.deckLabel
import uniffi.impala_ffi.PracticeKind

/** Ziele der App (Navigation 3). Serialisierbar, damit der Back-Stack Prozess-Neustarts übersteht. */
@Serializable data object HomeRoute : NavKey
@Serializable data object NotesRoute : NavKey
@Serializable data class PageRoute(val id: String) : NavKey
@Serializable data object StudyRoute : NavKey
@Serializable data object MoreRoute : NavKey
@Serializable data object SearchRoute : NavKey
@Serializable data object AiRoute : NavKey
@Serializable data object SettingsRoute : NavKey
@Serializable data class SettingsSectionRoute(val section: String) : NavKey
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
/** Chat im eigenen Tab (Tablet, `chat:<id>`); unbekannte ID = neuer Chat mit dieser ID. */
@Serializable data class ChatRoute(val id: String) : NavKey

/** Hauptbereiche wie das Mobil-Dock der PWA (mobile-view.js): Start, Notizen, Lernen, Mehr. */
enum class TopLevel(val route: NavKey, val label: String, @DrawableRes val icon: Int) {
    Home(HomeRoute, "Start", R.drawable.ic_i_home),
    Notes(NotesRoute, "Notizen", R.drawable.ic_i_note),
    Study(StudyRoute, "Lernen", R.drawable.ic_i_cards),
    More(MoreRoute, "Mehr", R.drawable.ic_i_grid),
}

/** Zu welchem Hauptbereich ein Ziel gehört (markiert den Eintrag in Leiste/Schiene). */
fun NavKey.topLevel(): TopLevel = when (this) {
    NotesRoute, is PageRoute -> TopLevel.Notes
    StudyRoute, is ReviewRoute, is CardBrowserRoute, is StatsRoute, CardArchiveRoute -> TopLevel.Study
    MoreRoute, SettingsRoute, is SettingsSectionRoute, ConflictsRoute, TrashRoute, ArchiveRoute, LibraryRoute,
    GraphRoute, DailyRoute, is PdfRoute -> TopLevel.More
    else -> TopLevel.Home
}

/** Titel in der oberen Leiste. */
fun NavKey.title(): String = when (this) {
    SearchRoute -> "Suche"
    AiRoute, is ChatRoute -> "KI-Assistent"
    SettingsRoute, is SettingsSectionRoute -> "Einstellungen"
    ConflictsRoute -> "Sync-Konflikte"
    TrashRoute -> "Papierkorb"
    ArchiveRoute -> "Archiv"
    LibraryRoute -> "Bibliothek"
    is StatsRoute -> deck?.let { "Statistik: " + deckLabel(it) } ?: "Statistik"
    CardArchiveRoute -> "Archiv"
    GraphRoute -> "Wissensgraph"
    DailyRoute -> "Daily Notes"
    is PdfRoute -> title
    is CardBrowserRoute -> "Karten"
    else -> topLevel().label
}
