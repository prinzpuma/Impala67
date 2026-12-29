package org.impala67.app.ui.desk

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.text.format.DateFormat
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.impala67.app.ImpalaApp
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.TextSize
import java.util.Date

/**
 * Dezente Uhrzeit rechts in der Tab-Leiste bzw. im Kopf von Notiz und Heft. Nur sichtbar, solange die
 * Systemleisten ausgeblendet sind („Vollbild“) – sonst stünde die Zeit doppelt da. Gegenstück: `StatusClock.swift`.
 */
@Composable
fun StatusClock(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val prefs = remember(context) { (context.applicationContext as ImpalaApp).prefs }
    // Bis die Einstellung gelesen ist, nichts zeigen: sonst blitzte die Uhr bei sichtbaren Systemleisten auf.
    val hidden by prefs.hideSystemBars.collectAsStateWithLifecycle(false)
    if (hidden) Text(
        rememberClockText(context), modifier.padding(horizontal = 8.dp),
        color = Impala.colors.text2, fontSize = TextSize.sm, maxLines = 1, softWrap = false,
        style = TextStyle(fontFeatureSettings = "tnum"),
    )
}

/** Uhrzeit in 12 oder 24 Stunden wie am Gerät eingestellt; der Minutentakt kommt vom System und ruht bei dunklem Bildschirm. */
@Composable
private fun rememberClockText(context: Context): String {
    fun now(): String = DateFormat.getTimeFormat(context).format(Date())
    var text by remember(context) { mutableStateOf(now()) }
    LifecycleStartEffect(context) {
        text = now()
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, intent: Intent) { text = now() }
        }
        val filter = IntentFilter(Intent.ACTION_TIME_TICK).apply {
            addAction(Intent.ACTION_TIME_CHANGED)
            addAction(Intent.ACTION_TIMEZONE_CHANGED)
        }
        ContextCompat.registerReceiver(context, receiver, filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        onStopOrDispose { context.unregisterReceiver(receiver) }
    }
    return text
}
