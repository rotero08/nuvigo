package nuviomemento.door

import androidx.compose.runtime.Recomposer
import androidx.compose.runtime.RememberObserver
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.awt.ComposeWindow
import androidx.compose.ui.window.WindowExceptionHandler
import java.awt.EventQueue
import java.awt.Window
import java.awt.event.MouseEvent
import javax.swing.Timer
import kotlinx.coroutines.CancellationException
import nuviomemento.agent.Settings

/**
 * Keeps Nuvio's window open when something in our pages throws, by closing our pages. Without this, Compose shows
 * the exception in a dialog and closes the window.
 *
 * Compose has a mode for tools that change a running program, in which it holds back what was thrown while composing.
 * It is internal, so it is called by name, and without it only clicks and keys are covered. After an exception while
 * measuring or drawing, or in a coroutine without [guard], the window cannot be used any more, so that stays with
 * Compose, and the next start is without our pages.
 */
@OptIn(ExperimentalComposeUiApi::class)
internal object Net {
    /** Our pages could not be drawn, so they are not offered again. */
    var torn by mutableStateOf(false)
        private set

    private val pages = mutableListOf<Page>()
    private var handlers = emptyMap<ComposeWindow, WindowExceptionHandler?>()
    private val timer = Timer(100) { look() }
    private var held: Throwable? = null
    private var tries = 0
    private var quiet = 0
    private var lettingGo = false

    /**
     * Has to be remembered before anything of the page is composed. When that fails the first time, Compose abandons
     * this before it deals with the exception, so the net is only folded at its next look.
     */
    class Page(val close: () -> Unit) : RememberObserver {
        init { if (!timer.isRunning) spread(); pages += this }
        override fun onRemembered() = Unit
        override fun onForgotten() { pages -= this }
        override fun onAbandoned() { pages -= this }
    }

    /** What a coroutine of our pages does, like the one of a LaunchedEffect. An exception in it closes them. */
    suspend fun guard(work: suspend () -> Unit) {
        try {
            work()
        } catch (t: Throwable) {
            if (t is CancellationException) throw t
            Settings.failed(t)
            torn = true
        }
    }

    private fun spread() {
        Settings.shown = true
        handlers = Window.getWindows().filterIsInstance<ComposeWindow>().associateWith { it.exceptionHandler }
        for ((window, handler) in handlers) window.exceptionHandler = WindowExceptionHandler { t ->
            if (Settings.ours(t) && byHand(t)) {
                Settings.log(t)
                letGo()
                pages.toList().forEach { it.close() }
            } else {
                handler?.onException(t) ?: throw t
            }
        }
        live("setHotReloadEnabled", true)
        timer.start()
    }

    private fun fold() {
        timer.stop()
        live("setHotReloadEnabled", false)
        for ((window, handler) in handlers) window.exceptionHandler = handler
        handlers = emptyMap()
        Settings.shown = false
        held = null
    }

    private fun look() {
        val error = errors().firstOrNull()
        if (error == null) {
            if (held == null) {
                if (pages.isEmpty()) fold()
                return
            }
            // It goes well without our pages. Compose has put aside what it was drawing, and has to begin it again.
            if (quiet++ == 0) live("invalidateGroupsWithKey", 0) else if (quiet > 3) fold()
            return
        }
        quiet = 0
        if (held == null) {
            held = error
            tries = 0
            Settings.failed(error)
        }
        val handler = handlers.values.firstOrNull()
        if (tries++ == 10) {
            // Something else is broken, and that ends in Nuvio's own way.
            fold()
            handler?.onException(error)
            return
        }
        live("clearErrors")
        torn = true
        Snapshot.sendApplyNotifications()
    }

    /**
     * A click runs while the button goes up, and an exception keeps Compose from noticing that. It would hold the
     * button down on whatever appears under the pointer next, which is a click that nobody made. So it hears it again.
     */
    private fun letGo() {
        val event = EventQueue.getCurrentEvent() as? MouseEvent ?: return
        if (lettingGo || event.id != MouseEvent.MOUSE_RELEASED) return
        lettingGo = true
        try {
            event.component.dispatchEvent(MouseEvent(event.component, event.id, event.`when`, event.modifiersEx, event.x, event.y, event.clickCount, event.isPopupTrigger, event.button))
        } finally {
            lettingGo = false
        }
    }

    /** Whether it happened in a click or a key, and not while Compose was working on what followed. */
    private fun byHand(t: Throwable): Boolean {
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
