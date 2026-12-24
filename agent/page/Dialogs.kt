package nuviomemento.page

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.isShiftPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.ComposePopupFocus
import com.nuvio.app.core.ui.DialogButton
import com.nuvio.app.core.ui.DialogButtonStyle
import com.nuvio.app.core.ui.DialogButtons
import com.nuvio.app.core.ui.DialogOption
import com.nuvio.app.core.ui.DialogSurface
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.core.ui.Slider
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.core.ui.nuvioFocusBorder
import com.nuvio.app.features.settings.ThemeColorPicker
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

// The dialogs of the page: Nuvio's own, with a list, a field, keys or a colour in them.

/** Nuvio's dialog. While it is open, the arrows and Escape belong to it. */
@Composable
private fun Dialog(title: String, note: String?, close: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    PlatformBackHandler(enabled = true, onBack = close)
    DialogSurface(onDismissRequest = close, title = title, message = note) {
        LeadArrows()
        content()
    }
}

/** Nuvio moves the focus itself when an arrow is pressed, in the last window that asked for it. */
@Composable
private fun LeadArrows() {
    val focus = LocalFocusManager.current
    DisposableEffect(focus) {
        ComposePopupFocus.push(focus)
        onDispose { ComposePopupFocus.pop(focus) }
    }
}

// Nuvio's dialogs do not show which of their parts has the focus. Its rows do, and here it looks the same.

@Composable
private fun Option(
    text: String, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier, description: String? = null, leading: (@Composable () -> Unit)? = null,
) = DialogOption(text, selected, onClick, modifier.nuvioFocusBorder(MaterialTheme.nuvio.shapes.compactCard), description, leading = leading)

@Composable
private fun Button(
    text: String, onClick: () -> Unit, modifier: Modifier = Modifier, style: DialogButtonStyle = DialogButtonStyle.Secondary, enabled: Boolean = true, loading: Boolean = false,
) = DialogButton(text, onClick, modifier.nuvioFocusBorder(MaterialTheme.nuvio.shapes.button), style, enabled, loading)

@Composable
internal fun Round(onClick: () -> Unit, icon: ImageVector, name: String) = IconButton(onClick, Modifier.nuvioFocusBorder(CircleShape)) {
    Icon(icon, name, tint = MaterialTheme.nuvio.colors.textMuted)
}

/** What has this gets the focus as soon as it is on the screen. */
@Composable
private fun rememberFirst(): FocusRequester {
    val first = remember { FocusRequester() }
    LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { first.requestFocus() }
    }
    return first
}

/** A change on its way from a dialog, which closes when it is saved and otherwise says why it is not. */
private class Saving(private val close: () -> Unit) {
    var busy by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)

    fun start(send: ((String?) -> Unit) -> Unit) {
        if (busy) return
        busy = true
        problem = null
        send {
            busy = false
            problem = it
            if (it == null) close()
        }
    }
}

@Composable
private fun SaveButtons(saving: Saving, close: () -> Unit, item: Item? = null, button: String = "Save", save: () -> Unit) {
    saving.problem?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.nuvio.colors.danger) }
    DialogButtons {
        if (item?.changed == true) Button(text = "Use default", onClick = { saving.start { Settings.reset(item, it) } }, enabled = !saving.busy)
        Button(text = "Cancel", onClick = close)
        Button(text = button, onClick = save, style = DialogButtonStyle.Primary, loading = saving.busy)
    }
}

@Composable
internal fun ConfirmDialog(title: String, question: String, button: String, destructive: Boolean, close: () -> Unit, act: () -> Unit) =
    Dialog(title, question, close) {
        val first = Modifier.focusRequester(rememberFirst())
        DialogButtons {
            Button("Cancel", close, if (destructive) first else Modifier)
            Button(button, { close(); act() }, if (destructive) Modifier else first, if (destructive) DialogButtonStyle.Destructive else DialogButtonStyle.Primary)
        }
    }

/** A text field with Nuvio's colours. Enter saves, and with several lines Ctrl+Enter does. Tab always leads on. */
@Composable
internal fun Field(
    value: TextFieldValue,
    onChange: (TextFieldValue) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    unit: String = "",
    long: Boolean = false,
    code: Boolean = false,
    secret: Boolean = false,
    wrong: Boolean = false,
    shape: Shape = MaterialTheme.nuvio.shapes.compactCard,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable () -> Unit)? = null,
    onEnter: () -> Unit = {},
) {
    val tokens = MaterialTheme.nuvio
    var hidden by remember { mutableStateOf(secret) }
    val focus = LocalFocusManager.current
    val style = MaterialTheme.typography.bodyLarge.let { if (code) it.copy(fontFamily = FontFamily.Monospace) else it }
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        modifier = modifier.fillMaxWidth().onPreviewKeyEvent {
            val enter = (it.key == Key.Enter || it.key == Key.NumPadEnter) && (!long || it.isCtrlPressed)
            val tab = it.key == Key.Tab
            if (it.type == KeyEventType.KeyDown) {
                if (enter) onEnter()
                if (tab) focus.moveFocus(if (it.isShiftPressed) FocusDirection.Previous else FocusDirection.Next)
            }
            enter || tab
        },
        singleLine = !long,
        minLines = if (long) 4 else 1,
        maxLines = if (long) 10 else 1,
        isError = wrong,
        shape = shape,
        placeholder = { Text(placeholder, style = style, color = tokens.colors.textMuted) },
        suffix = if (unit.isEmpty()) null else ({ Text(unit, style = style, color = tokens.colors.textMuted) }),
        leadingIcon = leading,
        trailingIcon = if (!secret) trailing else ({
            Round({ hidden = !hidden }, if (hidden) Icons.Rounded.Visibility else Icons.Rounded.VisibilityOff, if (hidden) "Show" else "Hide")
        }),
        visualTransformation = if (hidden) PasswordVisualTransformation() else VisualTransformation.None,
        textStyle = style.copy(color = tokens.colors.textPrimary),
        colors = OutlinedTextFieldDefaults.colors(
            focusedBorderColor = tokens.colors.borderFocus,
            unfocusedBorderColor = tokens.colors.borderDefault,
            focusedContainerColor = tokens.colors.surfaceCard,
            unfocusedContainerColor = tokens.colors.surfaceCard,
            errorContainerColor = tokens.colors.surfaceCard,
            cursorColor = tokens.colors.accent,
        ),
    )
}

/** Nuvio's search field, which it keeps to itself. */
@Composable
internal fun SearchField(value: TextFieldValue, onChange: (TextFieldValue) -> Unit, placeholder: String, modifier: Modifier = Modifier, onEnter: () -> Unit = {}) {
    val muted = MaterialTheme.nuvio.colors.textMuted
    Field(
        value, onChange, modifier, placeholder, shape = RoundedCornerShape(NuvioTokens.Radius.xl),
        leading = { Icon(Icons.Rounded.Search, null, tint = muted) },
        trailing = if (value.text.isEmpty()) null else ({
            Round({ onChange(TextFieldValue()) }, Icons.Rounded.Close, "Clear")
        }),
        onEnter = onEnter,
    )
}

/** Asks for a text. [save] is given the text and what hears the outcome. */
@Composable
internal fun TextDialog(
    title: String,
    note: String?,
    start: String,
    close: () -> Unit,
    item: Item? = null,
    button: String = "Save",
    placeholder: String = "",
    unit: String = "",
    hint: String? = null,
    long: Boolean = false,
    code: Boolean = false,
    secret: Boolean = false,
    markers: List<Choice> = emptyList(),
    file: Wanted? = null,
    save: (String, (String?) -> Unit) -> Unit,
) = Dialog(title, note, close) {
    val saving = remember { Saving(close) }
    var text by remember { mutableStateOf(TextFieldValue(start, if (long) TextRange(start.length) else TextRange(0, start.length))) }
    val field = remember { FocusRequester() }
    var choosing by remember { mutableStateOf(false) }
    // The field has the focus at first, and again after every choice from the list of markers or in the dialog of the
    // system. That one is a window of its own, so ours has to be the active one again before.
    var chosen by remember { mutableStateOf(0) }
    val window = LocalWindowInfo.current
    LaunchedEffect(chosen) {
        snapshotFlow { window.isWindowFocused }.first { it }
        repeat(2) { withFrameNanos { } }
        runCatching { field.requestFocus() }
    }
    val finish = { saving.start { done -> save(text.text, done) } }
    Field(
        text, { text = it; saving.problem = null }, Modifier.focusRequester(field), placeholder, unit, long, code, secret,
        wrong = saving.problem != null, onEnter = finish,
    )
    if (hint != null && saving.problem == null) Text(hint, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.nuvio.colors.textMuted)
    if (markers.isNotEmpty()) {
        Option(
            text = "Insert a marker", selected = false, onClick = { choosing = true },
            leading = { Icon(Icons.Rounded.Add, null, Modifier.size(MaterialTheme.nuvio.icons.md), tint = MaterialTheme.nuvio.colors.accent) },
        )
        if (choosing) MarkerDialog(markers, { choosing = false; chosen++ }) { marker ->
            val (from, to) = text.selection.min to text.selection.max
            text = TextFieldValue(text.text.replaceRange(from, to, marker), TextRange(from + marker.length))
        }
    }
    if (file != null) {
        val scope = rememberCoroutineScope()
        Option(
            text = "Browse", selected = false,
            onClick = {
                if (!choosing) scope.launch {
                    choosing = true
                    val lines = text.text.lines().filter { it.isNotBlank() }
                    runCatching { file.choose(near = lines.lastOrNull().orEmpty()) }
                        .onSuccess { path ->
                            // Where every line is a path, it is one more.
                            if (path != null) text = (if (long) (lines + path).joinToString("\n") else path).let { TextFieldValue(it, TextRange(it.length)) }
                            saving.problem = null
                        }
                        .onFailure { saving.problem = "No dialog for files could be opened. Write the path into the field." }
                    choosing = false
                    chosen++
                }
            },
            leading = { Icon(Icons.Rounded.FolderOpen, null, Modifier.size(MaterialTheme.nuvio.icons.md), tint = MaterialTheme.nuvio.colors.accent) },
        )
    }
    SaveButtons(saving, close, item, button, finish)
}

/** Everything that can stand on a card, by what it is. */
@Composable
private fun MarkerDialog(markers: List<Choice>, close: () -> Unit, insert: (String) -> Unit) = Dialog("Insert a marker", "Markers are filled in when the card is made.", close) {
    Picker(markers, null, searchable = true, note = { it.value }) { close(); insert(it) }
    DialogButtons { Button("Cancel", close) }
}

/** A list to pick from. A long one can be searched, and where any text is allowed, what was searched for can be used. */
@Composable
internal fun ChoiceDialog(item: Item, close: () -> Unit) = Dialog(item.title, item.note, close) {
    val choices = remember(item) { item.choices }
    val free = item.json["free"].flag == true
    val default = item.json["default"].text
    Picker(
        choices, Settings.value(item).text, searchable = free || choices.size > 10, free = free, fonts = item.json["fonts"].flag == true,
        note = { it.note ?: "Default".takeIf { _ -> it.value == default } },
    ) { Settings.set(item, JsonPrimitive(it)); close() }
    DialogButtons { Button("Done", close) }
}

@Composable
private fun ColumnScope.Picker(
    choices: List<Choice>, current: String?, searchable: Boolean, free: Boolean = false, fonts: Boolean = false, note: (Choice) -> String?, pick: (String) -> Unit,
) {
    var sought by remember { mutableStateOf(TextFieldValue()) }
    val typed = sought.text.trim()
    val found = remember(choices, typed) {
        choices.filter { choice -> typed.isEmpty() || choice.title.contains(typed, ignoreCase = true) || choice.value.contains(typed, ignoreCase = true) }
    }
    val own = when {
        !free -> null
        typed.isNotEmpty() -> typed.takeIf { choices.none { choice -> choice.value == it || choice.title == it } }
        else -> current?.takeIf { it.isNotEmpty() && choices.none { choice -> choice.value == it } }
    }
    if (searchable) SearchField(
        sought, { sought = it }, if (free) "Search, or type something else" else "Search", Modifier.focusRequester(rememberFirst()),
        onEnter = { (own ?: found.firstOrNull()?.value?.takeIf { typed.isNotEmpty() })?.let(pick) },
    )
    LazyColumn(
        state = rememberLazyListState((choices.indexOfFirst { it.value == current } - 2).coerceAtLeast(0)),
        modifier = Modifier.fillMaxWidth().weight(1f, fill = false).heightIn(max = 420.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        if (own != null) item {
            Option(text = own, description = if (typed.isEmpty()) null else "Use this", selected = own == current, onClick = { pick(own) })
        }
        items(found) { choice ->
            val selected = choice.value == current
            Option(
                text = choice.title,
                description = note(choice),
                selected = selected,
                onClick = { pick(choice.value) },
                modifier = if (selected && !searchable) Modifier.focusRequester(rememberFirst()) else Modifier,
                leading = if (fonts) ({ FontSample(choice.value) }) else null,
            )
        }
    }
    if (found.isEmpty() && own == null) Text("Nothing has this name", color = MaterialTheme.nuvio.colors.textMuted, style = MaterialTheme.typography.bodyMedium)
}

/** Shows what kanji, kana and letters look like in a font. */
@Composable
private fun FontSample(name: String) {
    val family = remember(name) { fontNamed(name) }
    Text("永あA", Modifier.widthIn(min = 56.dp), style = MaterialTheme.typography.titleMedium, color = MaterialTheme.nuvio.colors.textPrimary, fontFamily = family)
}

/** Keys are recorded by pressing them. There can be several for one thing, or none, and some things take only one. */
@Composable
internal fun KeyDialog(item: Item, close: () -> Unit) = Dialog(item.title, item.note, close) {
    val tokens = MaterialTheme.nuvio
    val saving = remember { Saving(close) }
    val single = item.json["single"].flag == true
    var keys by remember { mutableStateOf(Settings.value(item).keys) }
    // Which one is being recorded: the place in the list, or null.
    var place by remember { mutableStateOf(0.takeIf { keys.isEmpty() }) }
    var held by remember { mutableStateOf(emptyList<String>()) }
    place?.let { at ->
        DisposableEffect(at) {
            val catcher = KeyCatcher(held = { held = it }, taken = { name ->
                if (name != null) keys = (keys.take(at) + name + keys.drop(at + 1)).distinct()
                place = null
                held = emptyList()
            })
            catcher.start()
            onDispose { catcher.stop() }
        }
    }
    Column(Modifier.focusRequester(rememberFirst()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (index in 0..keys.size) when {
            index == place ->
                Option(text = (held + "…").joinToString(" + ").takeIf { held.isNotEmpty() } ?: "Press the keys", description = "Escape cancels", selected = true, onClick = { place = null })
            index < keys.size ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Option(text = keyText(keys[index]), description = "Choose it to press other keys", selected = false, onClick = { place = index }, modifier = Modifier.weight(1f))
                    Round({ place = null; keys = keys - keys[index] }, Icons.Rounded.Close, "Remove")
                }
            !single || keys.isEmpty() ->
                Option(
                    text = if (keys.isEmpty()) "Off. Choose this to set keys" else "Add keys",
                    selected = false,
                    onClick = { place = index },
                    leading = { Icon(Icons.Rounded.Add, null, Modifier.size(tokens.icons.md), tint = tokens.colors.accent) },
                )
        }
    }
    SaveButtons(saving, close, item) { place = null; saving.start { Settings.set(item, JsonArray(keys.map(::JsonPrimitive)), it) } }
}

internal fun keyText(combination: String): String = combination.split("+").joinToString(" + ")

/** Nuvio's colour picker, with the transparency and the code of the colour below it. */
@Composable
internal fun ColorDialog(item: Item, close: () -> Unit) = Dialog(item.title, item.note, close) {
    val tokens = MaterialTheme.nuvio
    val alpha = item.json["alpha"].flag == true
    val saving = remember { Saving(close) }
    var color by remember { mutableStateOf(readColor(Settings.value(item).text) ?: Color.White) }
    var typed by remember { mutableStateOf(TextFieldValue(color.hex(), TextRange(0, color.hex().length))) }
    val show = { new: Color -> color = new; typed = TextFieldValue(new.hex()); saving.problem = null }
    val save = {
        val read = readColor(typed.text)
        if (read == null) saving.problem = if (alpha) "Write it like #FFCC00, or #FFCC0080 to let the picture through." else "Write it like #FFCC00."
        else saving.start { Settings.set(item, JsonPrimitive((if (alpha) read else read.copy(alpha = 1f)).hex()), it) }
    }
    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // A colour that nobody can see would look as if the picker did nothing.
        ThemeColorPicker(color = color.toArgb() and 0xffffff, colorIndex = 0) { show(Color(it or (0xff shl 24)).copy(alpha = color.alpha.takeIf { it > 0 } ?: 1f)) }
        if (alpha) Column {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text("Opacity", style = MaterialTheme.typography.labelLarge, color = tokens.colors.textPrimary)
                Text("${(color.alpha * 100).roundToInt()}%", style = MaterialTheme.typography.labelLarge, color = tokens.colors.textSecondary)
            }
            Slider(
                value = color.alpha,
                onValueChange = { show(color.copy(alpha = (it * 100).roundToInt() / 100f)) },
                modifier = Modifier.fillMaxWidth().focusProperties { canFocus = false }.semantics { contentDescription = "Opacity" },
                trackBrush = Brush.horizontalGradient(listOf(color.copy(alpha = 0f), color.copy(alpha = 1f))),
            )
        }
        Field(
            typed, { typed = it; saving.problem = null; readColor(it.text)?.let { read -> color = read } }, Modifier.focusRequester(rememberFirst()),
            wrong = saving.problem != null, leading = { Swatch(color, 28.dp) }, onEnter = save,
        )
    }
    SaveButtons(saving, close, item, save = save)
}

/** A colour as a circle, with a pattern behind it that shows how much it lets through. */
@Composable
internal fun Swatch(color: Color, size: Dp) = Box(
    Modifier.size(size).clip(CircleShape).drawBehind {
        val square = Size(this.size.width / 4, this.size.height / 4)
        for (x in 0..3) for (y in 0..3) drawRect(if ((x + y) % 2 == 0) Color(0xFFBDBDBD) else Color(0xFF757575), Offset(x * square.width, y * square.height), square)
        drawRect(color)
    }.border(MaterialTheme.nuvio.borders.thin, MaterialTheme.nuvio.colors.borderStrong, CircleShape),
)
