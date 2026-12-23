package nuviomemento.door

import androidx.compose.runtime.Recomposer
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.awt.ComposeWindow
import androidx.compose.ui.window.WindowExceptionHandler
import java.awt.Window
import javax.swing.Timer
import nuviomemento.agent.Settings

/**
 * Keeps Nuvio's window open when something in our pages throws, by closing our pages instead. Without this, Compose
 * shows the exception in a dialog and closes the window.
 *
 * Exceptions while composing are held back in a mode that Compose has for tools that change a running program. It is
 * internal, so it is called by name, and without it only the exceptions of clicks and keys are caught. Exceptions
 * while measuring and drawing leave a window that cannot be used, so they stay with Compose.
 */
@OptIn(ExperimentalComposeUiApi::class)
internal class Net(private val close: () -> Unit) {
    private val before = Window.getWindows().filterIsInstance<ComposeWindow>().associateWith { it.exceptionHandler }
    private val timer = Timer(100) { errors().firstOrNull()?.let(::caught) }

    init {
        live("setHotReloadEnabled", true)
        timer.start()
        for ((window, handler) in before) {
            window.exceptionHandler = WindowExceptionHandler { t ->
                if (Settings.ours(t) && fromInput(t)) caught(t) else handler?.onException(t) ?: throw t
            }
        }
    }

    fun remove() {
        timer.stop()
        for ((window, handler) in before) window.exceptionHandler = handler
        live("setHotReloadEnabled", false)
    }

    private fun caught(t: Throwable) {
        timer.stop()
        Settings.failed(t)
        // Compose goes on where it was, now without our pages, and draws again what it had put aside.
        live("clearErrors")
        close()
        Snapshot.sendApplyNotifications()
        live("invalidateGroupsWithKey", 0)
        remove()
        // Something else is broken. That is for Nuvio's own way to end.
        errors().firstOrNull()?.let { before.values.firstOrNull()?.onException(it) }
    }

    private fun fromInput(t: Throwable): Boolean {
        val where = t.stackTrace.map { it.methodName }
        return where.any { it in setOf("onMouseEvent", "onMouseWheelEvent", "onKeyEvent") } && where.none { "measure" in it.lowercase() || "compose" in it.lowercase() }
    }

    private fun errors(): List<Throwable> = (live("getRecomposerErrors") as? List<*>).orEmpty().mapNotNull { error ->
        runCatching { error!!.javaClass.getMethod("getCause").apply { isAccessible = true }.invoke(error) as? Throwable }.getOrNull()
    }

    private fun live(name: String, vararg arguments: Any): Any? = runCatching {
        Recomposer.Companion.javaClass.methods.first { it.name.substringBefore('$') == name }.invoke(Recomposer, *arguments)
    }.getOrNull()
}
