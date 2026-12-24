package nuviomemento.page

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.NuvioLoadingIndicator
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.Slider
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.core.ui.nuvioFocusBorder
import com.nuvio.app.features.settings.SettingsNavigationRow
import com.nuvio.app.features.settings.SettingsSwitchRow
import kotlin.math.roundToInt
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

// Every kind of item as a row: Nuvio's own, with the value at the end. What needs more room opens a dialog.

/** The distance from the edge of a card that Nuvio's rows keep. */
internal fun edge(wide: Boolean): Dp = if (wide) 20.dp else 16.dp

@Composable
internal fun ItemRow(item: Item, wide: Boolean, markers: Map<String, List<Choice>>) = Column {
    var open by remember(item.id) { mutableStateOf(false) }
    val close = { open = false }
    val value = Settings.value(item)
    when (item.kind) {
        "switch" -> SettingsSwitchRow(
            title = item.title, description = item.note, checked = value.flag == true, enabled = item.enabled, isTablet = wide,
            onCheckedChange = { Settings.set(item, JsonPrimitive(it)) },
        )
        "choice" -> {
            ValueRow(item, wide, { open = true }) { Value(remember(item, value) { item.choices.find { it.value == value.text }?.title ?: value.text }.ifEmpty { "Not set" }) }
            if (open) ChoiceDialog(item, close)
        }
        "number" -> NumberRow(item, wide)
        "text", "lines", "template" -> {
            TextRow(item, wide) { open = true }
            if (open) TextItemDialog(item, markers, close)
        }
        "color" -> {
            ValueRow(item, wide, { open = true }) {
                Value(value.text)
                readColor(value.text)?.let { Swatch(it, 20.dp) }
            }
            if (open) ColorDialog(item, close)
        }
        "key" -> {
            ValueRow(item, wide, { open = true }) { Keys(value.keys) }
            if (open) KeyDialog(item, close)
        }
        "action" -> ActionRow(item, wide)
        else -> InfoRow(item, wide)
    }
    Remarks(item.warning, Settings.problems[item.id], wide)
}

@Composable
private fun ValueRow(item: Item, wide: Boolean, onClick: () -> Unit, icon: ImageVector? = null, value: @Composable () -> Unit) = SettingsNavigationRow(
    title = item.title, description = item.note, icon = icon, enabled = item.enabled, isTablet = wide,
    trailingContent = { Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) { value() } },
    onClick = onClick,
)

@Composable
private fun Value(text: String, color: Color = MaterialTheme.nuvio.colors.textSecondary, weight: FontWeight? = null) = Text(
    text, Modifier.half(), color, fontWeight = weight, style = MaterialTheme.typography.bodyMedium,
    textAlign = TextAlign.End, overflow = TextOverflow.Ellipsis, maxLines = 1,
)

/** What can be pressed or moved, as Nuvio writes it. */
@Composable
internal fun Strong(text: String) = Value(text, MaterialTheme.nuvio.colors.accent, FontWeight.SemiBold)

/** Leaves the other half of the row to the title. */
private fun Modifier.half() = layout { measurable, constraints ->
    val placeable = measurable.measure(if (constraints.hasBoundedWidth) constraints.copy(maxWidth = constraints.maxWidth / 2, minWidth = 0) else constraints)
    layout(placeable.width, placeable.height) { placeable.place(0, 0) }
}

@Composable
private fun NumberRow(item: Item, wide: Boolean) {
    val scale = remember(item) { Scale(item) }
    val saved = Settings.value(item).number ?: scale.min ?: 0.0
    var moved by remember(item.id) { mutableStateOf<Double?>(null) }
    var open by remember(item.id) { mutableStateOf(false) }
    if (!scale.slides) ValueRow(item, wide, { open = true }) { Value(scale.shown(saved)) }
    else Column(
        // Like Nuvio's rows with a slider, and like its other rows a button for the keyboard.
        Modifier.fillMaxWidth().nuvioFocusBorder(RoundedCornerShape(NuvioTokens.Radius.card)).clickable(enabled = item.enabled) { open = true }
            .padding(edge(wide), 14.dp, edge(wide), 6.dp).alpha(if (item.enabled) 1f else MaterialTheme.nuvio.opacity.medium),
        Arrangement.spacedBy(8.dp),
    ) {
        val (min, max) = scale.min!!.toFloat() to scale.max!!.toFloat()
        val steps = ((max - min) / scale.step).roundToInt() - 1
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
                Text(item.title, color = MaterialTheme.nuvio.colors.textPrimary, fontWeight = FontWeight.Medium, style = MaterialTheme.typography.bodyLarge)
                item.note?.let { Text(it, color = MaterialTheme.nuvio.colors.textMuted, style = MaterialTheme.typography.bodyMedium) }
            }
            Strong(scale.shown(moved ?: saved))
        }
        Slider(
            value = (moved ?: saved).toFloat().coerceIn(min, max),
            onValueChange = { moved = scale.snap(it.toDouble()) },
            onValueChangeFinished = {
                moved?.let { if (it != saved) Settings.set(item, Scale.json(it)) }
                moved = null
            },
            enabled = item.enabled,
            valueRange = min..max,
            steps = if (steps in 1..500) steps else 0,
            // Nuvio keeps the arrows for moving between rows, so the keyboard opens the row and types the number.
            modifier = Modifier.fillMaxWidth().focusProperties { canFocus = false }.semantics { contentDescription = item.title },
        )
    }
    if (open) TextDialog(
        item.title, item.note, start = scale.plain(saved), close = { open = false }, item = item, unit = item.json["unit"].text,
        hint = listOfNotNull(scale.range, item.json["default"].number?.let { "Default ${scale.shown(it)}" }).joinToString(". ").ifEmpty { null },
    ) { text, done ->
        val read = scale.read(text)
        when {
            read == null -> done("Write a number.")
            scale.min != null && read < scale.min || scale.max != null && read > scale.max -> done("${scale.range}.")
            else -> Settings.set(item, Scale.json(read), done)
        }
    }
}

@Composable
private fun TextRow(item: Item, wide: Boolean, onClick: () -> Unit) {
    val value = Settings.value(item)
    val text = if (item.kind == "lines") value.keys.joinToString(", ") else value.text.trim()
    val lines = text.count { it == '\n' } + 1
    ValueRow(item, wide, onClick) {
        when {
            text.isEmpty() -> Value(if (item.kind == "text") "Not set" else "Empty", MaterialTheme.nuvio.colors.textMuted)
            item.json["secret"].flag == true -> Value("•".repeat(8))
            lines > 1 -> Value("$lines lines")
            else -> Value(text)
        }
    }
}

@Composable
private fun TextItemDialog(item: Item, markers: Map<String, List<Choice>>, close: () -> Unit) {
    val lines = item.kind == "lines"
    val value = Settings.value(item)
    TextDialog(
        item.title, item.note, start = if (lines) value.keys.joinToString("\n") else value.text, close = close, item = item,
        placeholder = item.json["placeholder"].text,
        hint = if (lines) "One on each line" else null,
        long = lines || item.kind == "template" || item.json["long"].flag == true,
        code = item.kind == "template" || item.json["code"].flag == true,
        secret = item.json["secret"].flag == true,
        markers = markers[item.json["markers"].text].orEmpty(),
        file = item.wanted,
    ) { text, done ->
        Settings.set(item, if (lines) JsonArray(text.lines().map { it.trim() }.filter { it.isNotEmpty() }.map(::JsonPrimitive)) else JsonPrimitive(text), done)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Keys(keys: List<String>) {
    val tokens = MaterialTheme.nuvio
    if (keys.isEmpty()) return Box(Modifier.heightIn(min = 30.dp), Alignment.CenterEnd) { Value("Off", tokens.colors.textMuted) }
    FlowRow(Modifier.half(), Arrangement.spacedBy(6.dp, Alignment.End), Arrangement.spacedBy(6.dp)) {
        for (key in keys) Text(
            keyText(key),
            Modifier.background(tokens.colors.textPrimary.copy(alpha = tokens.opacity.hover), tokens.shapes.compactCard).padding(horizontal = 10.dp, vertical = 5.dp),
            tokens.colors.textPrimary, style = MaterialTheme.typography.labelLarge,
        )
    }
}

/** Something to do. It may ask for a confirmation or for a text first. [icon] is for the row that adds a record. */
@Composable
internal fun ActionRow(item: Item, wide: Boolean, icon: ImageVector? = null, done: (() -> Unit)? = null) {
    val tokens = MaterialTheme.nuvio
    val ask = item.json["ask"] as? JsonObject
    val question = item.json["confirm"].text
    val button = item.json["button"].text.ifEmpty { "Start" }
    val busy = Settings.busy(item.id)
    var step by remember(item.id) { mutableStateOf("") }
    val finish = { problem: String? -> Settings.note(item.id, problem); if (problem == null) done?.invoke(); Unit }
    val act = { if (ask != null) step = "ask" else Settings.act(item, null, finish) }
    ValueRow(item, wide, { if (!busy) if (question.isNotEmpty()) step = "confirm" else act() }, icon) {
        if (busy) NuvioLoadingIndicator(Modifier.size(tokens.icons.sm))
        if (icon == null) Strong(button)
    }
    if (step == "confirm") ConfirmDialog(item.title, question, button, destructive = false, close = { step = "" }, act = act)
    if (step == "ask" && ask != null) TextDialog(
        ask["title"].text.ifEmpty { item.title }, null, start = ask["value"].text, close = { step = "" }, button = button, placeholder = ask["placeholder"].text, file = item.wanted,
    ) { text, answered -> Settings.act(item, text) { if (it == null) done?.invoke(); answered(it) } }
}

/** Nothing to press. A long text gets the whole width. */
@Composable
private fun InfoRow(item: Item, wide: Boolean) {
    val tokens = MaterialTheme.nuvio
    val color = when (item.json["state"].text) {
        "ok" -> tokens.colors.success
        "warning" -> tokens.colors.warning
        "error" -> tokens.colors.danger
        else -> tokens.colors.textSecondary
    }
    val text = Settings.value(item).text
    val beside = text.length <= if (wide) 40 else 18
    Row(
        Modifier.fillMaxWidth().padding(horizontal = edge(wide), vertical = if (wide) 16.dp else 14.dp).alpha(if (item.enabled) 1f else tokens.opacity.medium),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(2.dp)) {
            Text(item.title, color = tokens.colors.textPrimary, fontWeight = FontWeight.Medium, style = MaterialTheme.typography.bodyLarge)
            if (!beside) Text(text, color = color, style = MaterialTheme.typography.bodyMedium)
            item.note?.let { Text(it, color = tokens.colors.textMuted, style = MaterialTheme.typography.bodyMedium) }
        }
        if (beside) Text(text, color = color, style = MaterialTheme.typography.bodyMedium)
    }
}

/** What is wrong with the row above. */
@Composable
internal fun Remarks(warning: String?, problem: String?, wide: Boolean) {
    val tokens = MaterialTheme.nuvio
    if (warning != null) Remark(warning, Icons.Rounded.WarningAmber, tokens.colors.warning, wide)
    if (problem != null) Remark(problem, Icons.Rounded.ErrorOutline, tokens.colors.danger, wide)
}

@Composable
private fun Remark(text: String, icon: ImageVector, color: Color, wide: Boolean) = Row(
    Modifier.fillMaxWidth().pullUp(6.dp).padding(start = edge(wide), end = edge(wide), bottom = 14.dp), Arrangement.spacedBy(8.dp),
) {
    Icon(icon, null, Modifier.size(MaterialTheme.nuvio.icons.sm), tint = color)
    Text(text, color = color, style = MaterialTheme.typography.bodySmall)
}

/** Closes a part of the gap that the row above leaves. */
private fun Modifier.pullUp(by: Dp) = shorter(by, up = true)

/** Closes a part of the gap to what comes next, or with [up] to what is above. */
internal fun Modifier.shorter(by: Dp, up: Boolean = false) = layout { measurable, constraints ->
    val placeable = measurable.measure(constraints)
    val less = by.roundToPx().coerceAtLeast(0)
    layout(placeable.width, (placeable.height - less).coerceAtLeast(0)) { placeable.place(0, if (up) -less else 0) }
}
