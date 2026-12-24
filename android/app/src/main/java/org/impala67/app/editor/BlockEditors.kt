package org.impala67.app.editor

import androidx.compose.foundation.border
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.impala67.app.study.LearningInput
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.Radius
import uniffi.impala_ffi.EditorTrigger
import uniffi.impala_ffi.MdBlock
import uniffi.impala_ffi.MdBlockKind

/**
 * Eingabefeld des gerade bearbeiteten Textblocks. Der Text ist der Markdown-Text des Blocks; fett,
 * kursiv, Links usw. werden nur gestaltet, die Zeichen bleiben stehen ([InlineTransformation]).
 * Enter teilt den Block, Rücktaste am Anfang verschmilzt (hier per Tastenereignis: Hardware-Tastatur
 * und Bildschirmtastaturen, die DEL als Taste senden).
 */
@Composable
internal fun BlockTextField(block: MdBlock, a: Active, vm: EditorViewModel, menus: EditorMenus, style: TextStyle, modifier: Modifier) {
    val c = Impala.colors
    val isCode = block.kind is MdBlockKind.Code
    val text = block.text()
    var value by remember(a.nonce) { mutableStateOf(TextFieldValue(text, TextRange(a.cursor.coerceIn(0, text.length)))) }
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    // Ohne nonce-Schlüssel: Wird dasselbe Feld neu aktiviert (Fett, Link, Tab, Rückgängig), behält es den
    // Fokus und meldet kein neues Fokus-Ereignis – ein zurückgesetztes `hadFocus` ließe den Block aktiv.
    var hadFocus by remember { mutableStateOf(false) }
    // Umbrochener Absatz: ↑/↓ wechseln erst aus der ersten/letzten Sichtzeile den Block (caretOnEdgeLine).
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }

    // Verlauf (Rückgängig) oder Sync ändern den Text von außen.
    LaunchedEffect(text) {
        if (value.text != text) value = TextFieldValue(text, TextRange(value.selection.start.coerceAtMost(text.length)))
    }
    LaunchedEffect(a.nonce) {
        focus.requestFocus()
        keyboard?.show()
    }
    val language = (block.kind as? MdBlockKind.Code)?.language
    val transformation = remember(c, language) {
        if (language != null) CodeTransformation(language, c.isDark) else InlineTransformation(InlineStyler(c, keepMarkers = true))
    }
    val placeholder = placeholderFor(block)
    Box(modifier.fillMaxWidth()) {
        BasicTextField(
            value = value,
            onValueChange = { v ->
                LearningInput.typed()
                val upto = v.text.substring(0, v.selection.start.coerceIn(0, v.text.length))
                // Markdown-Kürzel nur direkt nach dem Leerzeichen-Tippen am Absatzanfang (TRANSFORMS in editor.js).
                val typedSpace = v.selection.collapsed && v.text.length > text.length && upto.endsWith(' ')
                val shortcut = if (typedSpace && block.kind is MdBlockKind.Paragraph) shortcutType(upto) else null
                // Nur neu getippte Zeilenumbrüche teilen den Block; weiche Umbrüche (Shift+Enter) bleiben stehen.
                val newBreaks = v.text.count { it == '\n' } > value.text.count { it == '\n' }
                when {
                    !isCode && newBreaks -> {
                        menus.close()
                        val at = v.selection.start - 1
                        val single = v.text.count { it == '\n' } == value.text.count { it == '\n' } + 1 && v.text.getOrNull(at) == '\n'
                        val lines = if (single) listOf(v.text.substring(0, at), v.text.substring(at + 1)) else v.text.split('\n')
                        vm.split(block.id, lines, v.text.length - v.selection.end)
                    }
                    shortcut != null -> {
                        menus.close()
                        vm.retype(block.id, shortcut.type, v.text.substring(upto.length), 0, shortcut.checked)
                    }
                    !isCode && v.selection.collapsed && v.text.length > text.length && isLiveShortcut(v.text, upto) -> {
                        menus.close()
                        vm.applyLiveShortcut(block.id, v.text)
                    }
                    else -> {
                        val typing = !isCode && v.selection.collapsed
                        val found = if (typing) uniffi.impala_ffi.editorTrigger(upto) else null
                        val trigger = when (found) {
                            is EditorTrigger.Slash -> found.takeIf { menus.allowed(block.id, "/", upto.length - it.query.length) }
                            is EditorTrigger.Link -> found.takeIf { menus.allowed(block.id, "[[", upto.length - it.query.length) }
                            else -> found.also { menus.allowed(block.id, "", 0) }
                        }
                        if (trigger is EditorTrigger.Slash) menus.slash.open(block.id, trigger.query, upto.length) else menus.slash.close()
                        if (trigger is EditorTrigger.Link) menus.links.open(block.id, trigger.query, upto.length) else menus.links.close()
                        value = v
                        vm.onCursor(v.selection.min, v.selection.max)
                        if (v.text != text) vm.setText(block.id, v.text)
                    }
                }
            },
            modifier = Modifier.fillMaxWidth().focusRequester(focus)
                .onFocusChanged { if (it.isFocused) hadFocus = true else if (hadFocus) { menus.close(); vm.blur(a) } }
                .onPreviewKeyEvent { e ->
                    if (e.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                    val l = layout
                    if (l != null && (e.key == Key.DirectionUp || e.key == Key.DirectionDown) && !menus.isOpenFor(block.id)) {
                        // Formatzeichen bleiben stehen (keepMarkers): Text- und Layout-Positionen sind gleich.
                        val line = l.getLineForOffset(value.selection.start.coerceIn(0, l.layoutInput.text.length))
                        if (e.key == Key.DirectionUp && line > 0) return@onPreviewKeyEvent false
                        if (e.key == Key.DirectionDown && line < l.lineCount - 1) return@onPreviewKeyEvent false
                    }
                    when {
                        vm.handleBlockKey(e, block.id, value, menus) { value = it } -> true
                        e.key == Key.Backspace && value.selection.collapsed && value.selection.start == 0 -> { vm.backspaceAtStart(block.id); true }
                        e.key == Key.Tab && block.kind is MdBlockKind.ListItem -> { vm.indent(block.id, if (e.isShiftPressed) -1 else 1); true }
                        // Wie die PWA: Tab rückt nur Listen ein; sonst kein Tabzeichen im Text.
                        e.key == Key.Tab && !isCode -> true
                        else -> vm.handleFormatKey(e)
                    }
                },
            onTextLayout = { layout = it },
            textStyle = style,
            cursorBrush = SolidColor(c.accent),
            visualTransformation = transformation,
            keyboardOptions = KeyboardOptions(
                capitalization = if (isCode) KeyboardCapitalization.None else KeyboardCapitalization.Sentences,
                autoCorrectEnabled = !isCode,
            ),
            decorationBox = { inner ->
                Box {
                    if (value.text.isEmpty() && placeholder.isNotEmpty()) Text(placeholder, style = style.copy(color = c.text2.copy(alpha = 0.45f)))
                    inner()
                }
            },
        )
        SlashDropdown(menus, vm, block.id)
        LinkDropdown(menus, vm, block.id)
    }
}

/** Komplexe Blöcke (Tabelle, Callout, Toggle, Spalten, Formel …) als Markdown-Rohtext bearbeiten. */
@Composable
internal fun RawBlockEditor(block: MdBlock, a: Active, vm: EditorViewModel, modifier: Modifier = Modifier) {
    val c = Impala.colors
    // Stand beim Öffnen: Übernommen wird nur, was sich dagegen geändert hat (commitRaw).
    val base = remember(a.nonce) { vm.rawOf(block) }
    var value by remember(a.nonce) { mutableStateOf(TextFieldValue(base)) }
    val latest by rememberUpdatedState(value.text)
    val focus = remember { FocusRequester() }
    var hadFocus by remember { mutableStateOf(false) }
    val shape = RoundedCornerShape(Radius.sm)
    LaunchedEffect(a.nonce) { focus.requestFocus() }
    DisposableEffect(a.nonce) { onDispose { vm.commitRaw(block.id, base, latest) } }
    BasicTextField(
        value = value,
        onValueChange = { LearningInput.typed(); value = it; vm.draftRaw(block.id, base, it.text) },
        modifier = modifier.fillMaxWidth().padding(vertical = 4.dp).clip(shape).background(c.surfaceSubtle)
            .border(1.dp, c.accentBorder, shape).padding(12.dp)
            .focusRequester(focus)
            .onFocusChanged { if (it.isFocused) hadFocus = true else if (hadFocus) { vm.commitRaw(block.id, base, latest); vm.blur(a) } },
        textStyle = TextStyle(color = c.text, fontFamily = FontFamily.Monospace, fontSize = 13.6.sp, lineHeight = 21.sp),
        cursorBrush = SolidColor(c.accent),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
    )
}
