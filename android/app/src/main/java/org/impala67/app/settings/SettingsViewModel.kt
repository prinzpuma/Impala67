package org.impala67.app.settings

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.Touches
import org.json.JSONArray
import org.json.JSONObject
import uniffi.impala_ffi.AiModel
import uniffi.impala_ffi.AiPing
import uniffi.impala_ffi.aiCleanBase
import uniffi.impala_ffi.compactText

/** Gefundene Modelle aller Quellen (`S.availableModels`); [error] nur, wenn alle Quellen scheitern. */
data class ModelList(
    val loading: Boolean = false,
    val models: List<AiModel> = emptyList(),
    val error: String? = null,
    val checked: Boolean = false,
)

/** Was die Gefahrenzone löschen würde (Beschriftung und Sperre der Schaltflächen). */
data class DataCounts(val chats: Int, val cards: Int, val decks: Int)

/**
 * Einstellungen (web/settings.js). Kern-Werte kommen über `storedSettings` und gehen über
 * `updateSettings` (wie `STATE.dispatch("settingsSet", …)`); Geräte-Werte schreibt [setPref] in DataStore.
 */
class SettingsViewModel(private val store: ImpalaStore, private val prefs: DevicePrefs) : ViewModel() {
    /** `null` bis zum ersten Lesen. */
    val values: StateFlow<SettingsValues?> = store.query(viewModelScope, Touches.settings) { it.storedSettings() }

    val counts: StateFlow<DataCounts?> = store.query(viewModelScope, Touches.any(Touches.chats, Touches.cards)) { core ->
        val totals = core.cardTotals()
        DataCounts(core.chats().size, totals.cards.toInt(), totals.decks.toInt())
    }

    /** Erkannte Fächer als Vorschläge unter „Themen“ (`hydrateTopicSuggestions` in settings-renderer.js). */
    val topicSuggestions: StateFlow<List<String>?> = store.query(viewModelScope, Touches.any(Touches.settings, Touches.pagesMeta)) { core ->
        core.topicSuggestions(core.storedSettings().homeTopics)
    }

    /** Rückmeldungen für die Snackbar der Shell (z. B. „Name gespeichert.“). */
    private val _messages = MutableSharedFlow<String>(extraBufferCapacity = 8)
    val messages: SharedFlow<String> = _messages

    private val _models = MutableStateFlow(ModelList())
    val models: StateFlow<ModelList> = _models

    /** Begrüßungsname; Speichern beim Verlassen des Feldes wie in der PWA. */
    fun saveUserName(name: String) = patch(mapOf("homeUserName" to name.trim()), "Name gespeichert.")

    fun setHomeArticle(on: Boolean) = patch(mapOf("homeArticle" to on))

    fun saveHomeTopics(topics: String) = patch(mapOf("homeArticleTopics" to topics.trim()), "Themen gespeichert.")

    fun setRelatedPages(on: Boolean) = patch(mapOf("relatedPages" to on))

    fun setAlwaysSendTools(on: Boolean) = patch(mapOf("alwaysSendTools" to on))

    fun saveCustomInstructions(text: String) = patch(mapOf("customInstructions" to text), "Anweisungen gespeichert.")

    /** „Automatisch sichern“ (`handleDriveAutomation` der PWA): festes Intervall … */
    fun setDriveInterval(min: Int, label: String) =
        patch(mapOf("driveAutoSyncMinutes" to min, "driveSyncAfterChange" to false), "Drive sichert automatisch: $label.")

    /** … oder nach jeder Änderung (zusätzlich zum gespeicherten Intervall). */
    fun setDriveAfterChange() = patch(mapOf("driveSyncAfterChange" to true), "Drive sichert nach jeder Änderung.")

    fun setDriveMode(mode: String) = patch(mapOf("driveMode" to if (mode == "sync") "sync" else "backup"))

    // ---------- KI: Modelle und Quellen ----------

    /** „Neu laden“: Modelle aller abfragbaren Quellen (`aiListModels`). */
    fun loadModels() {
        if (_models.value.loading) return
        _models.update { it.copy(loading = true, error = null) }
        viewModelScope.launch {
            val result = runCatching { store.write { it.aiListModels() } }
            _models.value = result.fold(
                { ModelList(models = it, checked = true) },
                { ModelList(models = _models.value.models, error = it.message ?: "Modelle konnten nicht geladen werden.", checked = true) },
            )
        }
    }

    /** Modell aus der Liste oder „Manuelle Modell-ID“ übernehmen (`data-modelset`). */
    fun selectModel(providerId: String, model: String) {
        val id = model.trim()
        if (id.isEmpty()) return
        patch(mapOf("aiProviderId" to providerId, "aiModel" to id), "Modell: $id")
    }

    /** Eine Quelle speichern (`handleSaveSettings`); ein geleerter Schlüssel wird entfernt. */
    fun saveProvider(changed: AiProvider) = editProviders("Quelle gespeichert.", refreshModels = true) { list ->
        val clean = changed.copy(name = changed.name.trim().ifEmpty { changed.id }, base = aiCleanBase(changed.base))
        list.map { if (it.id == changed.id) clean else it }
    }

    /** War die Quelle gewählt, rückt die nächste nach (`handleRemoveProvider`); sonst zeigte der Chat ins Leere. */
    fun removeProvider(id: String) {
        val now = values.value ?: return
        val rest = now.providers.filter { it.id != id }
        val choice = if (now.providerId == id) mapOf("aiProviderId" to rest.firstOrNull()?.id.orEmpty(), "aiModel" to "") else emptyMap()
        patch(mapOf("aiProviders" to providersJson(rest, keepEmptyKeys = false)) + choice, "Quelle entfernt.")
    }

    /** „Quelle hinzufügen“ (`handleAddProvider`). */
    fun addProvider() = editProviders(null) { list ->
        list + AiProvider("p" + System.currentTimeMillis().toString(36), "Neue Quelle", "", "")
    }

    /** Schnell-Schaltflächen „Impala AI“, „LM Studio“ … legen eine fehlende Standard-Quelle wieder an. */
    fun addPreset(preset: AiProvider) {
        val list = values.value?.providers.orEmpty()
        if (list.any { it.id == preset.id }) {
            _messages.tryEmit("Diese Quelle ist bereits eingerichtet: ${preset.name}")
            return
        }
        val extra = if (preset.id == "local") mapOf("aiProviderId" to "local") else emptyMap()
        patch(mapOf("aiProviders" to providersJson(list + preset, keepEmptyKeys = true)) + extra, "${preset.name} hinzugefügt.")
    }

    /** „Verbindung testen“ mit den noch ungespeicherten Feldwerten. */
    suspend fun ping(base: String, key: String): AiPing = store.write { it.aiPingProvider(aiCleanBase(base), key.trim()) }

    private fun editProviders(
        done: String?,
        refreshModels: Boolean = false,
        change: (List<AiProvider>) -> List<AiProvider>,
    ) {
        val list = values.value?.providers ?: return
        patch(
            fields = mapOf("aiProviders" to providersJson(change(list), keepEmptyKeys = false)),
            done = done,
            afterSave = if (refreshModels) ::loadModels else null,
        )
    }

    // ---------- Backup und Gefahrenzone ----------

    /** „Backup erstellen“ (`handleBackupNow`): Event-Log samt Dateien als JSON in die gewählte Datei. */
    fun exportBackup(resolver: ContentResolver, uri: Uri) = viewModelScope.launch {
        runCatching {
            val json = store.write { it.exportJson(true) }
            withContext(Dispatchers.IO) {
                resolver.openOutputStream(uri, "wt")!!.use { it.write(json.toByteArray()) }
            }
            prefs.setLastBackup(System.currentTimeMillis())
        }.onSuccess { _messages.emit("Backup gespeichert.") }
            .onFailure { _messages.emit("Backup fehlgeschlagen: ${it.message}") }
    }

    /** „Importieren“ (`handleImportChange`): wird konfliktfrei mit dem Bestand zusammengeführt. */
    fun importBackup(resolver: ContentResolver, uri: Uri) = viewModelScope.launch {
        runCatching {
            val json = withContext(Dispatchers.IO) { resolver.openInputStream(uri)!!.use { it.readBytes().decodeToString() } }
            store.write { it.importJson(json) }
        }.onSuccess { _messages.emit("${it.added} Änderungen importiert.") }
            .onFailure { _messages.emit("Import fehlgeschlagen: ${it.message}") }
    }

    /** „Alle lokalen Seiten löschen“ (`handleResetAll`). */
    fun clearPages() = run("Alle Seiten wurden gelöscht.") { it.clearPages() }

    /** „Alle Chats löschen“ (`handleDeleteAllChats`); gilt per Sync auch auf den anderen Geräten. */
    fun deleteAllChats() = viewModelScope.launch {
        runCatching { store.write { core -> core.chats().onEach { core.deleteChat(it.id) }.size } }
            .onSuccess { n -> _messages.emit(if (n == 1) "1 Chat gelöscht." else "$n Chats gelöscht.") }
            .onFailure { _messages.emit("Löschen fehlgeschlagen: ${it.message}") }
    }

    /** „Alle Karteikarten löschen“ (`handleDeleteAllCards`). */
    fun deleteAllCards() = viewModelScope.launch {
        runCatching { store.write { it.deleteAllCards() } }
            .onSuccess { n -> _messages.emit(if (n == 1uL) "1 Karteikarte gelöscht." else "$n Karteikarten gelöscht.") }
            .onFailure { _messages.emit("Löschen fehlgeschlagen: ${it.message}") }
    }

    /** Zeile „Speicher-Kontrolle“ (Text aus dem Kern); `null`, solange geprüft oder aufgeräumt wird. */
    val storageCheck = MutableStateFlow<String?>(null)

    fun checkStorage() = viewModelScope.launch {
        storageCheck.value = runCatching { store.write { it.storageCheck().text } }
            .getOrElse { "Speicher konnte nicht geprüft werden." }
    }

    /** „Aufräumen“: Log verdichten, frei gewordenen Platz melden, danach neu prüfen. */
    fun cleanUpStorage(context: Context) = viewModelScope.launch {
        storageCheck.value = null
        val before = storageUse(context).used
        runCatching { store.write { it.compactLocal() } }
            .onSuccess { _messages.emit(compactText(it, (before - storageUse(context).used).coerceAtLeast(0).toULong())) }
            .onFailure { _messages.emit("Aufräumen fehlgeschlagen: ${it.message}") }
        checkStorage()
    }

    private fun run(done: String, block: (uniffi.impala_ffi.ImpalaCore) -> Unit) = viewModelScope.launch {
        runCatching { store.write(block) }
            .onSuccess { _messages.emit(done) }
            .onFailure { _messages.emit("Fehlgeschlagen: ${it.message}") }
    }

    /** Geräteeinstellung schreiben, z. B. `setPref { setThemeMode(ThemeMode.DARK) }`. */
    fun setPref(block: suspend DevicePrefs.() -> Unit) {
        viewModelScope.launch {
            runCatching { prefs.block() }.onFailure { _messages.emit("Speichern fehlgeschlagen.") }
        }
    }

    /** Ein Patch für `settingsSet`: nur die übergebenen Schlüssel ändern sich. */
    private fun patch(fields: Map<String, Any>, done: String? = null, afterSave: (() -> Unit)? = null) {
        viewModelScope.launch {
            runCatching { store.write { it.updateSettings(JSONObject(fields).toString()) } }
                .onSuccess {
                    done?.let { _messages.emit(it) }
                    afterSave?.invoke()
                }
                .onFailure { _messages.emit("Speichern fehlgeschlagen.") }
        }
    }

    private companion object {
        /**
         * Quellen als Patch. Ein leerer Schlüssel geht als `null` hinaus (der Kern entfernt ihn ausdrücklich);
         * nur neue Voreinstellungen schicken `""`, das einen vorhandenen Schlüssel nicht anrührt.
         */
        fun providersJson(list: List<AiProvider>, keepEmptyKeys: Boolean) = JSONArray(list.map {
            JSONObject().put("id", it.id).put("name", it.name).put("base", it.base)
                .put("key", if (it.key.isBlank() && !keepEmptyKeys) JSONObject.NULL else it.key.trim())
        })
    }
}
