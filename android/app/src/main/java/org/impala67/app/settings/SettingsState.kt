package org.impala67.app.settings

import uniffi.impala_ffi.StoredAiProvider
import uniffi.impala_ffi.StoredSettings

/**
 * Eine KI-Quelle wie in `settings.aiProviders`. `key` ist der API-Schlüssel; er reist wie in der PWA
 * Ende-zu-Ende-verschlüsselt mit dem Sync zu den eigenen Geräten.
 */
typealias AiProvider = StoredAiProvider

/** Die synchronisierten Einstellungen, vom Kern gelesen und mit Standardwerten ergänzt (`storedSettings`). */
typealias SettingsValues = StoredSettings
