package org.impala67.app.settings

import android.content.ClipData
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.impala67.app.R
import org.impala67.app.core.ImpalaStore
import org.impala67.app.core.rememberQuery
import org.impala67.app.ui.desk.appSafeInsets
import org.impala67.app.ui.desk.isNarrowWindow
import org.impala67.app.ui.theme.Impala
import org.impala67.app.ui.theme.ImpalaColors
import org.impala67.app.ui.theme.Radius
import org.impala67.app.ui.theme.Space
import org.impala67.app.ui.theme.TextSize
import uniffi.impala_ffi.CoreException
import uniffi.impala_ffi.GradeInfo
import uniffi.impala_ffi.SubjectGrades
import uniffi.impala_ffi.gradeTier
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs

/** Formatierung, Farben und Rechenhelfer für die Schulnoten-Ansicht (`web/schulnoten.js`, `kleinteile.rs`). */
// funktion: lernen.schulnoten
internal object GradeFormat {
    private val ISO_DATE_RE = Regex("^\\d{4}-\\d{2}-\\d{2}$")

    /** Gewichteter Notenschnitt wie `kleinteile::weighted_average` (`null` bei leerer Liste). */
    fun weightedAverage(grades: List<GradeInfo>): Double? {
        if (grades.isEmpty()) return null
        var sum = 0.0
        var totalWeight = 0.0
        for (g in grades) {
            val w = if (g.weight.isFinite() && g.weight > 0.0) g.weight else 1.0
            if (g.grade.isFinite()) {
                sum += g.grade * w
                totalWeight += w
            }
        }
        return if (totalWeight > 0.0) sum / totalWeight else null
    }

    /** Durchschnitt mit deutschem Komma (z. B. `1,75`). */
    fun average(value: Double): String = String.format(Locale.GERMANY, "%.2f", value)

    /** Einzelnote mit deutschem Komma (z. B. `1,7`). */
    fun grade(value: Double): String = String.format(Locale.GERMANY, "%.1f", value)

    /** Gewichtung als `1×`, `2×`, `1,5×`, `0,25×` (wie `weight_label` in `kleinteile.rs`). */
    fun weight(value: Double): String {
        if (!value.isFinite() || value <= 0.0 || abs(value - 1.0) < 1e-9) return "1×"
        if (abs(value % 1.0) < 1e-9) return "${value.toInt()}×"
        var text = String.format(Locale.GERMANY, "%.2f", value)
        while (text.endsWith("0")) text = text.dropLast(1)
        if (text.endsWith(",")) text = text.dropLast(1)
        return "$text×"
    }

    /** Akzeptiert Komma und Punkt als Dezimaltrennzeichen. */
    fun parseNumber(text: String): Double? {
        val normalized = text.trim().replace(',', '.')
        if (normalized.isEmpty()) return null
        return normalized.toDoubleOrNull()?.takeIf { it.isFinite() }
    }

    /** Ortsdatum als `JJJJ-MM-TT` für `addGrade(date = …)`. */
    fun isoDay(date: Date = Date()): String = SimpleDateFormat("yyyy-MM-dd", Locale.ROOT).format(date)

    /** Heutiges Datum als `TT.MM.JJJJ` für `exportGradesMarkdown(todayLabel = …)`. */
    fun todayLabel(date: Date = Date()): String = SimpleDateFormat("dd.MM.yyyy", Locale.GERMANY).format(date)

    fun isIsoDate(text: String): Boolean {
        if (!ISO_DATE_RE.matches(text)) return false
        val fmt = SimpleDateFormat("yyyy-MM-dd", Locale.ROOT).apply { isLenient = false }
        return runCatching { fmt.parse(text) != null }.getOrDefault(false)
    }

    fun countLabel(count: Int): String = when (count) {
        0 -> "Noch keine Noten"
        1 -> "1 Note"
        else -> "$count Noten"
    }

    fun summary(grades: List<GradeInfo>): String {
        if (grades.isEmpty()) return "Noch keine Noten"
        val count = countLabel(grades.size)
        val avg = weightedAverage(grades)
        return if (avg != null) "$count · Ø ${average(avg)}" else count
    }

    /** Farb-Stufe 1..5 passend zu `.grade-t1` … `.grade-t5` in `web/css/lernen.css` und `GradesSheet.swift`. */
    fun tierColor(value: Double, c: ImpalaColors): Color = when (gradeTier(value).toInt()) {
        1 -> c.success
        2 -> if (c.isDark) Color(0xFF4FBEA3) else Color(0xFF30736B)
        3 -> c.warn
        4 -> if (c.isDark) Color(0xFFEC9261) else Color(0xFFBD5523)
        else -> c.danger
    }

    fun userMessage(error: Throwable): String = when (error) {
        is CoreException.Storage -> error.reason
        is CoreException.Invalid -> error.reason
        is CoreException.NotFound -> error.reason
        is CoreException.Rule -> error.reason
        else -> error.localizedMessage ?: "Aktion fehlgeschlagen."
    }
}

/** Schulnoten-Übersicht mit gewichtetem Schnitt, Eingabeformular, Löschen und Markdown-Export. */
// funktion: lernen.schulnoten
@Composable
internal fun GradesDialog(store: ImpalaStore, onDismiss: () -> Unit) {
    val c = Impala.colors
    val narrow = isNarrowWindow()
    val short = LocalConfiguration.current.screenHeightDp < 480
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()

    val gradesData by rememberQuery(store, { it.grades }) { core ->
        core.grades() to core.gradesBySubject()
    }
    val allGrades = gradesData?.first.orEmpty()
    val groups = gradesData?.second.orEmpty()
    val overallAverage = remember(allGrades) { GradeFormat.weightedAverage(allGrades) }

    var subject by remember { mutableStateOf("") }
    var gradeText by remember { mutableStateOf("") }
    var weightText by remember { mutableStateOf("1") }
    var dateText by remember { mutableStateOf(GradeFormat.isoDay()) }
    var comment by remember { mutableStateOf("") }
    var formError by remember { mutableStateOf<String?>(null) }
    var formStatus by remember { mutableStateOf<String?>(null) }
    var listError by remember { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }

    var copied by remember { mutableStateOf(false) }
    var copyResetJob by remember { mutableStateOf<Job?>(null) }
    DisposableEffect(Unit) { onDispose { copyResetJob?.cancel() } }

    fun copyMarkdown() {
        listError = null
        scope.launch {
            runCatching {
                val markdown = store.write { it.exportGradesMarkdown(GradeFormat.todayLabel()) }
                clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Schulnoten (Markdown)", markdown)))
            }.onSuccess {
                copyResetJob?.cancel()
                copied = true
                copyResetJob = launch {
                    delay(2_000)
                    copied = false
                }
            }.onFailure { error ->
                listError = GradeFormat.userMessage(error)
            }
        }
    }

    fun submitGrade() {
        if (saving) return
        val trimmedSubject = subject.trim()
        if (trimmedSubject.isEmpty()) {
            formStatus = null
            formError = "Bitte Fach und eine Note von 1 bis 6 angeben."
            return
        }
        val parsedGrade = GradeFormat.parseNumber(gradeText)
        if (parsedGrade == null || parsedGrade < 1.0 || parsedGrade > 6.0) {
            formStatus = null
            formError = "Bitte eine Note zwischen 1,0 und 6,0 angeben."
            return
        }
        val trimmedWeight = weightText.trim()
        val weightValue = if (trimmedWeight.isEmpty()) {
            1.0
        } else {
            val parsed = GradeFormat.parseNumber(trimmedWeight)
            if (parsed == null || parsed <= 0.0) {
                formStatus = null
                formError = "Bitte ein gültiges Gewicht größer als 0 angeben."
                return
            }
            parsed.coerceAtLeast(0.25)
        }
        val trimmedDate = dateText.trim().ifEmpty { GradeFormat.isoDay() }
        if (!GradeFormat.isIsoDate(trimmedDate)) {
            formStatus = null
            formError = "Bitte ein Datum als JJJJ-MM-TT angeben."
            return
        }
        val commentOrNull = comment.trim().ifEmpty { null }

        saving = true
        formError = null
        formStatus = null
        listError = null
        scope.launch {
            val result = runCatching {
                store.write { core ->
                    core.addGrade(
                        subject = trimmedSubject,
                        grade = parsedGrade,
                        weight = weightValue,
                        date = trimmedDate,
                        comment = commentOrNull,
                    )
                }
            }
            saving = false
            result.onSuccess {
                subject = ""
                gradeText = ""
                weightText = "1"
                dateText = GradeFormat.isoDay()
                comment = ""
                formStatus = "Note eingetragen."
            }.onFailure { error ->
                formError = GradeFormat.userMessage(error)
            }
        }
    }

    fun deleteGrade(id: String) {
        formError = null
        formStatus = null
        listError = null
        scope.launch {
            runCatching { store.write { it.deleteGrade(id) } }
                .onFailure { error -> listError = GradeFormat.userMessage(error) }
        }
    }

    val surfaceModifier = if (narrow) {
        Modifier.fillMaxSize().background(c.panel).windowInsetsPadding(appSafeInsets())
    } else {
        Modifier
            .windowInsetsPadding(appSafeInsets())
            .padding(if (short) 8.dp else 24.dp)
            .widthIn(max = 760.dp)
            .heightIn(max = 760.dp)
            .fillMaxSize()
            .clip(RoundedCornerShape(Radius.xl))
            .background(c.panel)
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false),
    ) {
        CompositionLocalProvider(LocalContentColor provides c.text) {
            Column(surfaceModifier) {
                GradesHeader(
                    copied = copied,
                    onCopy = ::copyMarkdown,
                    onDismiss = onDismiss,
                )
                HorizontalDivider(color = c.edgeSoft)

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = if (narrow) Space.s4 else Space.s6, vertical = Space.s5),
                ) {
                    SummaryCard(
                        overallAverage = overallAverage,
                        totalCount = allGrades.size,
                        groups = groups,
                    )

                    NewGradeCard(
                        subject = subject,
                        onSubjectChange = { subject = it },
                        gradeText = gradeText,
                        onGradeChange = { gradeText = it },
                        weightText = weightText,
                        onWeightChange = { weightText = it },
                        dateText = dateText,
                        onDateChange = { dateText = it },
                        comment = comment,
                        onCommentChange = { comment = it },
                        formError = formError,
                        formStatus = formStatus,
                        saving = saving,
                        onSubmit = ::submitGrade,
                    )

                    if (listError != null) {
                        Text(
                            text = listError.orEmpty(),
                            fontSize = TextSize.xs,
                            color = c.danger,
                            modifier = Modifier.padding(horizontal = Space.s4, vertical = Space.s2),
                        )
                    }

                    if (groups.isEmpty()) {
                        SettingsCard {
                            Text(
                                text = "Trag die erste Note ein — der gewichtete Schnitt erscheint sofort.",
                                fontSize = TextSize.sm,
                                color = c.text2,
                                modifier = Modifier.fillMaxWidth().padding(Space.s4),
                            )
                        }
                    } else {
                        groups.forEach { group ->
                            SubjectGradesCard(group = group, onDelete = ::deleteGrade)
                        }
                    }
                    Spacer(Modifier.size(Space.s4))
                }
            }
        }
    }
}

@Composable
private fun GradesHeader(copied: Boolean, onCopy: () -> Unit, onDismiss: () -> Unit) {
    val c = Impala.colors
    val buttonPadding = PaddingValues(horizontal = Space.s3, vertical = Space.s1_5)
    BoxWithConstraints(
        modifier = Modifier
            .fillMaxWidth()
            .background(c.panel)
            .padding(horizontal = Space.s4, vertical = Space.s3),
    ) {
        val wide = maxWidth >= 520.dp
        val title: @Composable () -> Unit = {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s2),
            ) {
                Icon(
                    painterResource(R.drawable.ic_i_graduation),
                    contentDescription = null,
                    modifier = Modifier.size(20.dp),
                    tint = c.accent,
                )
                Text(
                    text = "Schulnoten",
                    fontSize = TextSize.lg,
                    fontWeight = FontWeight.SemiBold,
                    color = c.text,
                )
            }
        }
        val actions: @Composable () -> Unit = {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(Space.s2),
                verticalArrangement = Arrangement.spacedBy(Space.s2),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                if (copied) {
                    Button(onClick = onCopy, contentPadding = buttonPadding) {
                        Icon(
                            painterResource(R.drawable.ic_i_check),
                            contentDescription = null,
                            modifier = Modifier.size(14.dp),
                        )
                        Spacer(Modifier.width(Space.s1_5))
                        Text("Kopiert", fontSize = TextSize.sm)
                    }
                } else {
                    OutlinedButton(onClick = onCopy, contentPadding = buttonPadding) {
                        Icon(
                            painterResource(R.drawable.ic_i_copy),
                            contentDescription = null,
                            modifier = Modifier.size(14.dp),
                        )
                        Spacer(Modifier.width(Space.s1_5))
                        Text("Als Markdown kopieren", fontSize = TextSize.sm)
                    }
                }
                OutlinedButton(onClick = onDismiss, contentPadding = buttonPadding) {
                    Text("Schließen", fontSize = TextSize.sm)
                }
            }
        }
        if (wide) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                title()
                actions()
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(Space.s2)) {
                title()
                actions()
            }
        }
    }
}

@Composable
private fun SummaryCard(overallAverage: Double?, totalCount: Int, groups: List<SubjectGrades>) {
    val c = Impala.colors
    SettingsGroup("Übersicht") {
        Column(
            modifier = Modifier.fillMaxWidth().padding(Space.s4),
            verticalArrangement = Arrangement.spacedBy(Space.s3),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s4),
            ) {
                if (overallAverage != null) {
                    AverageBadge(
                        value = overallAverage,
                        fontSize = 24.sp,
                        horizontalPadding = 14.dp,
                        verticalPadding = 8.dp,
                    )
                } else {
                    Text(
                        text = "–",
                        fontSize = 24.sp,
                        fontWeight = FontWeight.Bold,
                        color = c.text2,
                        modifier = Modifier
                            .clip(RoundedCornerShape(Radius.sm))
                            .background(c.panel)
                            .border(1.dp, c.edgeSoft, RoundedCornerShape(Radius.sm))
                            .padding(horizontal = 14.dp, vertical = 8.dp),
                    )
                }
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(
                        text = "Gesamtschnitt",
                        fontSize = TextSize.base,
                        fontWeight = FontWeight.SemiBold,
                        color = c.text,
                    )
                    Text(
                        text = GradeFormat.countLabel(totalCount),
                        fontSize = TextSize.sm,
                        color = c.text2,
                    )
                }
            }

            if (groups.isNotEmpty()) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(Space.s2),
                    verticalArrangement = Arrangement.spacedBy(Space.s2),
                ) {
                    groups.forEach { group ->
                        val avg = group.average
                        Row(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(c.panel)
                                .border(1.dp, c.edgeSoft, CircleShape)
                                .padding(horizontal = 10.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Text(
                                text = group.subject,
                                fontSize = TextSize.xs,
                                fontWeight = FontWeight.Medium,
                                color = c.text,
                            )
                            if (avg != null) {
                                Text(
                                    text = "Ø ${GradeFormat.average(avg)}",
                                    fontSize = TextSize.xs,
                                    fontWeight = FontWeight.SemiBold,
                                    color = GradeFormat.tierColor(avg, c),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun NewGradeCard(
    subject: String,
    onSubjectChange: (String) -> Unit,
    gradeText: String,
    onGradeChange: (String) -> Unit,
    weightText: String,
    onWeightChange: (String) -> Unit,
    dateText: String,
    onDateChange: (String) -> Unit,
    comment: String,
    onCommentChange: (String) -> Unit,
    formError: String?,
    formStatus: String?,
    saving: Boolean,
    onSubmit: () -> Unit,
) {
    val c = Impala.colors
    SettingsGroup("Neue Note") {
        BoxWithConstraints(Modifier.fillMaxWidth().padding(Space.s4)) {
            val wide = maxWidth >= 480.dp
            Column(verticalArrangement = Arrangement.spacedBy(Space.s3)) {
                if (wide) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(Space.s2),
                        verticalAlignment = Alignment.Bottom,
                    ) {
                        LabeledInput("Fach", Modifier.weight(1f)) {
                            SettingsInput(
                                value = subject,
                                onChange = onSubjectChange,
                                placeholder = "z. B. Mathe",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Fach" },
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                            )
                        }
                        LabeledInput("Note (1–6)", Modifier.width(96.dp)) {
                            SettingsInput(
                                value = gradeText,
                                onChange = onGradeChange,
                                placeholder = "1,7",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Note (1–6)" },
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Next),
                            )
                        }
                        LabeledInput("Gewicht", Modifier.width(84.dp)) {
                            SettingsInput(
                                value = weightText,
                                onChange = onWeightChange,
                                placeholder = "1",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Gewicht" },
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Next),
                            )
                        }
                    }
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(Space.s2),
                        verticalAlignment = Alignment.Bottom,
                    ) {
                        LabeledInput("Datum", Modifier.width(148.dp)) {
                            SettingsInput(
                                value = dateText,
                                onChange = onDateChange,
                                placeholder = "JJJJ-MM-TT",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Datum" },
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                            )
                        }
                        LabeledInput("Kommentar (optional)", Modifier.weight(1f)) {
                            SettingsInput(
                                value = comment,
                                onChange = onCommentChange,
                                placeholder = "z. B. Klausur",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Kommentar (optional)" },
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                            )
                        }
                    }
                } else {
                    LabeledInput("Fach", Modifier.fillMaxWidth()) {
                        SettingsInput(
                            value = subject,
                            onChange = onSubjectChange,
                            placeholder = "z. B. Mathe",
                            modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Fach" },
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(Space.s2)) {
                        LabeledInput("Note (1–6)", Modifier.weight(1f)) {
                            SettingsInput(
                                value = gradeText,
                                onChange = onGradeChange,
                                placeholder = "1,7",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Note (1–6)" },
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Next),
                            )
                        }
                        LabeledInput("Gewicht", Modifier.weight(1f)) {
                            SettingsInput(
                                value = weightText,
                                onChange = onWeightChange,
                                placeholder = "1",
                                modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Gewicht" },
                                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal, imeAction = ImeAction.Next),
                            )
                        }
                    }
                    LabeledInput("Datum", Modifier.fillMaxWidth()) {
                        SettingsInput(
                            value = dateText,
                            onChange = onDateChange,
                            placeholder = "JJJJ-MM-TT",
                            modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Datum" },
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                        )
                    }
                    LabeledInput("Kommentar (optional)", Modifier.fillMaxWidth()) {
                        SettingsInput(
                            value = comment,
                            onChange = onCommentChange,
                            placeholder = "z. B. Klausur",
                            modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Kommentar (optional)" },
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                        )
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(Space.s3),
                ) {
                    Box(Modifier.weight(1f)) {
                        when {
                            formError != null -> Text(formError, fontSize = TextSize.xs, color = c.danger)
                            formStatus != null -> Text(formStatus, fontSize = TextSize.xs, color = c.success)
                        }
                    }
                    Button(
                        onClick = onSubmit,
                        enabled = !saving,
                        contentPadding = PaddingValues(horizontal = Space.s4, vertical = Space.s2),
                    ) {
                        Icon(
                            painterResource(R.drawable.ic_i_plus),
                            contentDescription = null,
                            modifier = Modifier.size(14.dp),
                        )
                        Spacer(Modifier.width(Space.s1_5))
                        Text("Eintragen", fontSize = TextSize.sm)
                    }
                }
            }
        }
    }
}

@Composable
private fun SubjectGradesCard(group: SubjectGrades, onDelete: (String) -> Unit) {
    val c = Impala.colors
    SettingsCard(Modifier.padding(bottom = Space.s4)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = Space.s4, vertical = Space.s3),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(Space.s3),
        ) {
            Text(
                text = group.subject,
                fontSize = TextSize.md,
                fontWeight = FontWeight.SemiBold,
                color = c.text,
                modifier = Modifier.weight(1f),
            )
            group.average?.let { avg ->
                AverageBadge(
                    value = avg,
                    prefix = "Ø ",
                    fontSize = TextSize.sm,
                    horizontalPadding = 10.dp,
                    verticalPadding = 4.dp,
                )
            }
        }
        group.grades.forEach { entry ->
            GradeRow(entry = entry, onDelete = { onDelete(entry.id) })
        }
    }
}

@Composable
private fun GradeRow(entry: GradeInfo, onDelete: () -> Unit) {
    val c = Impala.colors
    val color = GradeFormat.tierColor(entry.grade, c)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = Space.s4, end = Space.s1, top = Space.s2, bottom = Space.s2),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(Space.s3),
    ) {
        Box(
            modifier = Modifier
                .widthIn(min = 46.dp)
                .clip(RoundedCornerShape(Radius.xs))
                .background(color.copy(alpha = 0.14f))
                .padding(horizontal = Space.s2, vertical = 5.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = GradeFormat.grade(entry.grade),
                fontSize = TextSize.base,
                fontWeight = FontWeight.Bold,
                color = color,
            )
        }
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(Space.s2),
            ) {
                Text(
                    text = GradeFormat.weight(entry.weight),
                    fontSize = TextSize.sm,
                    fontWeight = FontWeight.SemiBold,
                    color = c.text,
                )
                if (entry.date.isNotEmpty()) {
                    Text(
                        text = entry.date,
                        fontSize = TextSize.xs,
                        color = c.text2,
                    )
                }
            }
            if (entry.comment.isNotEmpty()) {
                Text(
                    text = entry.comment,
                    fontSize = TextSize.sm,
                    color = c.text2,
                )
            }
        }
        IconButton(onClick = onDelete) {
            Icon(
                painterResource(R.drawable.ic_i_trash),
                contentDescription = "Note löschen",
                modifier = Modifier.size(16.dp),
                tint = c.danger,
            )
        }
    }
}

@Composable
private fun AverageBadge(
    value: Double,
    prefix: String = "",
    fontSize: TextUnit,
    horizontalPadding: Dp,
    verticalPadding: Dp,
) {
    val color = GradeFormat.tierColor(value, Impala.colors)
    Text(
        text = "$prefix${GradeFormat.average(value)}",
        fontSize = fontSize,
        fontWeight = FontWeight.Bold,
        color = color,
        modifier = Modifier
            .clip(RoundedCornerShape(Radius.sm))
            .background(color.copy(alpha = 0.14f))
            .padding(horizontal = horizontalPadding, vertical = verticalPadding),
    )
}

@Composable
private fun LabeledInput(label: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(modifier = modifier, verticalArrangement = Arrangement.spacedBy(Space.s1)) {
        Text(
            text = label,
            fontSize = TextSize.xs,
            fontWeight = FontWeight.Medium,
            color = Impala.colors.text2,
        )
        content()
    }
}
