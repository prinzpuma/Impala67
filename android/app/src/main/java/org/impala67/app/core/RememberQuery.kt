package org.impala67.app.core

import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import uniffi.impala_ffi.Changes
import uniffi.impala_ffi.ImpalaCore

/**
 * [ImpalaStore.query] für ein Composable: liest neu bei passenden Änderungen und wenn sich [keys] ändern,
 * und endet, sobald das Composable die Oberfläche verlässt.
 */
@Composable
fun <T> rememberQuery(store: ImpalaStore, relevant: (Changes) -> Boolean, vararg keys: Any?, read: (ImpalaCore) -> T): State<T?> {
    val owner = rememberCoroutineScope()
    return remember(store, *keys) { store.query(owner, relevant, read) }.collectAsStateWithLifecycle()
}
