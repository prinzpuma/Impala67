package org.impala67.app.ai

import kotlinx.coroutines.flow.first
import org.impala67.app.core.ImpalaStore
import org.impala67.app.settings.DevicePrefs
import uniffi.impala_ffi.AiAssistant
import uniffi.impala_ffi.AiOptions

/** Kurzlebiger KI-Helfer des Kerns für Aufgaben außerhalb des Chats, im Hintergrund ausgeführt. */
suspend fun <T> withAssistant(store: ImpalaStore, prefs: DevicePrefs, block: (AiAssistant) -> T): T {
    val syncKey = prefs.cfSyncKey.first().takeIf { it.isNotBlank() }
    return store.write { core ->
        AiAssistant(core, AiOptions(null, null, null, null, null, null, syncKey, null), null, null).use(block)
    }
}
