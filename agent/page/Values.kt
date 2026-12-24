package nuviomemento.page

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.platform.Typeface
import java.awt.AWTEvent
import java.awt.EventQueue
import java.awt.Toolkit
import java.awt.event.KeyEvent
import java.math.BigDecimal
import java.math.RoundingMode
import javax.swing.Timer
import kotlin.math.roundToLong
import kotlinx.serialization.json.JsonPrimitive
import org.jetbrains.skia.FontMgr
import org.jetbrains.skia.FontStyle

// How values look to people, and back: numbers with units, colours, fonts and keys.

/** A number is saved as it is and shown times `scale`, for example 0.055 as 5.5 %. */
internal class Scale(item: Item) {
    private val factor = BigDecimal.valueOf(item.json["scale"].number?.takeIf { it > 1e-6 } ?: 1.0)
    private val unit = item.json["unit"].text
    val min = item.json["min"].number
    val max = item.json["max"].number
    val step = item.json["step"].number?.takeIf { it > 1e-6 } ?: 1.0
    val slides = item.json["slider"].flag == true && min != null && max != null && min < max
    private val decimals = item.json["decimals"].number?.toInt()?.coerceIn(0, 6)
        ?: (BigDecimal.valueOf(step) * factor).stripTrailingZeros().scale().coerceIn(0, 6)

    fun plain(value: Double): String = (BigDecimal.valueOf(value) * factor).setScale(decimals, RoundingMode.HALF_UP).toPlainString()
    fun shown(value: Double): String = plain(value) + if (unit.isEmpty() || unit in TIGHT) unit else " $unit"
    fun read(text: String): Double? = text.trim().removeSuffix(unit).trim().replace(',', '.').toBigDecimalOrNull()?.divide(factor, 9, RoundingMode.HALF_UP)?.toDouble()
    fun snap(value: Double): Double = ((min ?: 0.0) + ((value - (min ?: 0.0)) / step).roundToLong() * step).let { if (max != null && it > max) max else it }

    val range: String?
        get() = when {
            min != null && max != null -> "From ${shown(min)} to ${shown(max)}"
            min != null -> "${shown(min)} or more"
            max != null -> "${shown(max)} or less"
            else -> null
        }

    companion object {
        private val TIGHT = setOf("%", "°", "×")

        fun json(value: Double): JsonPrimitive {
            val exact = BigDecimal.valueOf(value).setScale(9, RoundingMode.HALF_UP).stripTrailingZeros()
            return if (exact.scale() <= 0) JsonPrimitive(exact.toLong()) else JsonPrimitive(exact.toDouble())
        }
    }
}

internal fun readColor(text: String): Color? {
    val digits = text.trim().removePrefix("#")
    val full = when (digits.length) {
        3 -> digits.map { "$it$it" }.joinToString("") + "ff"
        6 -> digits + "ff"
        8 -> digits
        else -> return null
    }
    val rgba = full.toLongOrNull(16) ?: return null
    return Color((rgba shr 8 or (rgba and 0xff shl 24)).toInt())
}

internal fun Color.hex(): String {
    val argb = toArgb()
    val opacity = argb ushr 24
    return "#%06X".format(argb and 0xffffff) + if (opacity == 255) "" else "%02X".format(opacity)
}

/** A font of this computer by its name, or null when it has none of that name. */
internal fun fontNamed(name: String): FontFamily? = runCatching {
    if (name.isBlank()) null else FontMgr.default.matchFamilyStyle(name, FontStyle.NORMAL)?.let { FontFamily(Typeface(it)) }
}.getOrNull()

// ---- Keys, with the names that `readKeys` in assets/web/memento.js understands ----

private val KEYS = mapOf(
    KeyEvent.VK_SPACE to "Space", KeyEvent.VK_ENTER to "Enter", KeyEvent.VK_TAB to "Tab", KeyEvent.VK_BACK_SPACE to "Backspace",
    KeyEvent.VK_DELETE to "Delete", KeyEvent.VK_INSERT to "Insert", KeyEvent.VK_HOME to "Home", KeyEvent.VK_END to "End",
    KeyEvent.VK_PAGE_UP to "PageUp", KeyEvent.VK_PAGE_DOWN to "PageDown", KeyEvent.VK_PAUSE to "Pause",
    KeyEvent.VK_LEFT to "Left", KeyEvent.VK_RIGHT to "Right", KeyEvent.VK_UP to "Up", KeyEvent.VK_DOWN to "Down",
    KeyEvent.VK_KP_LEFT to "Left", KeyEvent.VK_KP_RIGHT to "Right", KeyEvent.VK_KP_UP to "Up", KeyEvent.VK_KP_DOWN to "Down",
)
private val SIGNS = mapOf(
    ',' to "Comma", '.' to "Period", '+' to "Plus", '-' to "Minus", '=' to "Equal", '/' to "Slash", '\\' to "Backslash",
    ';' to "Semicolon", '\'' to "Quote", '`' to "Backquote",
)
private val MODIFIERS = setOf(
    KeyEvent.VK_CONTROL, KeyEvent.VK_ALT, KeyEvent.VK_SHIFT, KeyEvent.VK_META, KeyEvent.VK_ALT_GRAPH, KeyEvent.VK_WINDOWS,
    KeyEvent.VK_CAPS_LOCK, KeyEvent.VK_NUM_LOCK,
)

private fun modifiers(event: KeyEvent): List<String> = buildList {
    if (event.isControlDown) add("Ctrl")
    if (event.isAltDown) add("Alt")
    if (event.isShiftDown) add("Shift")
    if (event.isMetaDown) add("Super")
}

/** The key without its modifiers, or null for one that a page cannot tell apart, like a dead accent. */
private fun keyName(event: KeyEvent): String? {
    val code = event.keyCode
    KEYS[code]?.let { return it }
    return when (code) {
        in KeyEvent.VK_A..KeyEvent.VK_Z, in KeyEvent.VK_0..KeyEvent.VK_9 -> code.toChar().toString()
        in KeyEvent.VK_NUMPAD0..KeyEvent.VK_NUMPAD9 -> (code - KeyEvent.VK_NUMPAD0).toString()
        in KeyEvent.VK_F1..KeyEvent.VK_F12 -> "F${code - KeyEvent.VK_F1 + 1}"
        in KeyEvent.VK_F13..KeyEvent.VK_F24 -> "F${code - KeyEvent.VK_F13 + 13}"
        else -> {
            // With Ctrl some signs arrive as control characters, and the code of the key is the sign itself.
            val far = event.extendedKeyCode - 0x01000000
            val sign = when {
                event.keyChar != KeyEvent.CHAR_UNDEFINED && event.keyChar > ' ' && event.keyChar.code != 127 -> event.keyChar
                far > 32 -> far.toChar()
                code in 33..126 -> code.toChar()
                code == KeyEvent.VK_BACK_QUOTE -> '`'
                code == KeyEvent.VK_QUOTE -> '\''
                code == KeyEvent.VK_PLUS -> '+'
                else -> return null
            }
            SIGNS[sign] ?: sign.uppercase()
        }
    }
}

/**
 * Takes every key until [stop], in front of Nuvio's own shortcuts, which would otherwise keep the arrows, Escape or Ctrl+K.
 * [held] hears which modifiers are down, [taken] the finished combination, or null for Escape.
 */
internal class KeyCatcher(private val held: (List<String>) -> Unit, private val taken: (String?) -> Unit) : EventQueue() {
    private var last = 0
    private var done = false
    private val end = Timer(80) { runCatching { pop() } }.apply { isRepeats = false }

    fun start() = Toolkit.getDefaultToolkit().systemEventQueue.push(this)

    /** A key that is still down keeps repeating, and must not press a button of the dialog. */
    fun stop() {
        done = true
        end.initialDelay = if (last == 0) 0 else 2_000
        end.restart()
    }

    override fun dispatchEvent(event: AWTEvent) {
        if (event !is KeyEvent) return super.dispatchEvent(event)
        runCatching { hear(event) }
        event.consume()
    }

    private fun hear(event: KeyEvent) {
        if (event.id == KeyEvent.KEY_PRESSED) {
            if (done) return end.stop()
            if (event.keyCode in MODIFIERS) return held(modifiers(event))
            last = event.keyCode
            val name = keyName(event)
            if (event.keyCode == KeyEvent.VK_ESCAPE && modifiers(event).isEmpty()) taken(null)
            else if (name != null) taken((modifiers(event) + name).joinToString("+"))
        } else if (event.id == KeyEvent.KEY_RELEASED) {
            if (!done) return held(modifiers(event))
            if (event.keyCode == last) {
                end.initialDelay = 80
                end.restart()
            }
        }
    }
}
