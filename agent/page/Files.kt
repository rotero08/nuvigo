package nuviomemento.page

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import java.awt.EventQueue
import java.awt.FileDialog
import java.awt.Frame
import java.awt.KeyboardFocusManager
import java.io.File

// Choosing a file with the dialog of the system, the one that Nuvio opens for fonts and players.

/** A file to choose: the title of the dialog, and the endings that the file may have. None means any file. */
internal class Wanted(private val title: String, private val endings: List<String>) {
    /**
     * The path that was chosen, or null. The dialog starts in the folder of [near] if there is one.
     * It is an event of its own, so the click that asked for it is over and the page goes on drawing behind it.
     */
    suspend fun choose(near: String): String? = withContext(Dispatchers.IO) {
        var chosen: File? = null
        EventQueue.invokeAndWait {
            val window = KeyboardFocusManager.getCurrentKeyboardFocusManager().activeWindow
            val dialog = FileDialog(window as? Frame, title, FileDialog.LOAD)
            // On a Mac a program is a folder. This lets it be chosen like a file, and means nothing elsewhere.
            val before = if (endings.isEmpty()) System.setProperty(PACKAGES, "true") else null
            try {
                if (endings.isNotEmpty()) dialog.setFilenameFilter { _, name -> endings.any { name.endsWith(".$it", ignoreCase = true) } }
                File(near.trim()).parentFile?.takeIf { it.isAbsolute && it.isDirectory }?.let { dialog.directory = it.path }
                dialog.isVisible = true
                chosen = dialog.files.firstOrNull()
            } finally {
                dialog.dispose()
                // Linux desktops offer the keyboard back while Java still waits for the dialog and declines it.
                window?.mostRecentFocusOwner?.requestFocus()
                if (endings.isEmpty()) if (before == null) System.clearProperty(PACKAGES) else System.setProperty(PACKAGES, before)
            }
        }
        chosen?.absolutePath
    }

    private companion object {
        const val PACKAGES = "apple.awt.use-file-dialog-packages"
    }
}

/** Set when the text of an item, or the one that an action asks for, is the path of a file. */
internal val Item.wanted: Wanted? get() = (json["files"] as? JsonArray)?.let { Wanted(title, it.keys) }
