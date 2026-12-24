package nuviomemento.page.preview

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.LocalBringIntoViewSpec
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.tooling.ComposeToolingApi
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Window
import androidx.compose.ui.window.application
import androidx.compose.ui.window.rememberWindowState
import com.nuvio.app.controller.ControllerManager
import com.nuvio.app.controller.LocalIsControllerNavigationActive
import com.nuvio.app.core.ui.AppTheme
import com.nuvio.app.core.ui.NuvioTheme
import com.nuvio.app.core.ui.NuvioToastHost
import com.nuvio.app.core.ui.PlatformKeyboardNavigationHost
import com.nuvio.app.core.ui.nuvioTrackFocusPresence
import com.nuvio.app.core.ui.rememberFocusBringIntoViewSpec
import com.nuvio.app.features.settings.SettingsScreen
import com.nuvio.app.features.settings.SettingsSidebarItem
import javax.swing.SwingUtilities
import kotlin.concurrent.thread
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import nuviomemento.page.StudyTools
import nuviomemento.page.StudyToolsPane

/**
 * The page in a window of its own, with Nuvio's theme and key handling as in Nuvio's App.kt. Not a part of the agent.
 * Arguments: a name of Nuvio's themes, `black`, `narrow`, and `nuvio` for Nuvio's own settings to compare with.
 * A line on the standard input is answered with what is on the screen, as JSON, so that tests can find and check it.
 */
@OptIn(ExperimentalFoundationApi::class, ComposeToolingApi::class)
fun main(args: Array<String>) = application {
    val narrow = "narrow" in args
    Window(onCloseRequest = ::exitApplication, state = rememberWindowState(width = 1280.dp, height = 720.dp), title = "Study tools") {
        LaunchedEffect(Unit) {
            thread(isDaemon = true) {
                while (readlnOrNull() != null) SwingUtilities.invokeAndWait {
                    val size = buildJsonObject { put("width", window.width); put("height", window.height); put("active", window.isFocused) }
                    println("tree " + JsonArray(listOf(size) + window.semanticsOwners.flatMap { nodes(it.unmergedRootSemanticsNode) + focused(it.rootSemanticsNode) }))
                }
            }
        }
        val navigating by ControllerManager.isNavigationActive.collectAsState()
        Box(Modifier.fillMaxSize().nuvioTrackFocusPresence()) {
            NuvioTheme(darkTheme = true, appTheme = AppTheme.entries.find { it.name in args } ?: AppTheme.WHITE, amoled = "black" in args) {
                CompositionLocalProvider(LocalIsControllerNavigationActive provides navigating, LocalBringIntoViewSpec provides rememberFocusBringIntoViewSpec()) {
                    PlatformKeyboardNavigationHost()
                    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
                        when {
                            "nuvio" in args -> SettingsScreen(modifier = Modifier.fillMaxSize())
                            narrow -> StudyToolsPane(top = 10.dp, bottom = 0.dp, narrow = true, onLeave = {})
                            else -> Row {
                                Surface(Modifier.width(280.dp).fillMaxSize(), color = MaterialTheme.colorScheme.surface) {
                                    Column(Modifier.padding(top = 112.dp)) { SettingsSidebarItem(label = StudyTools.title, icon = StudyTools.icon, selected = true, onClick = {}) }
                                }
                                StudyToolsPane(top = 112.dp, bottom = 0.dp, narrow = false, onLeave = null)
                            }
                        }
                        NuvioToastHost(Modifier.align(Alignment.TopCenter))
                    }
                }
            }
        }
    }
}

private fun SemanticsNode.words() = config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } +
    listOfNotNull(config.getOrNull(SemanticsProperties.EditableText)?.text) + config.getOrNull(SemanticsProperties.ContentDescription).orEmpty()

private fun nodes(node: SemanticsNode): List<kotlinx.serialization.json.JsonObject> {
    val area = node.boundsInWindow
    val shown = listOf(SemanticsProperties.ToggleableState, SemanticsProperties.EditableText, SemanticsProperties.ProgressBarRangeInfo).any { it in node.config }
    val own = if (node.words().isEmpty() && !shown || area.width <= 0 || area.height <= 0) emptyList() else listOf(
        buildJsonObject {
            put("text", node.words().joinToString("\n"))
            put("x", area.center.x.toInt()); put("y", area.center.y.toInt()); put("left", area.left.toInt()); put("right", area.right.toInt())
            put("top", area.top.toInt()); put("bottom", area.bottom.toInt())
            node.config.getOrNull(SemanticsProperties.ToggleableState)?.let { put("on", it.name) }
            node.config.getOrNull(SemanticsProperties.EditableText)?.let { put("field", true) }
            node.config.getOrNull(SemanticsProperties.ProgressBarRangeInfo)?.let { put("range", it.current) }
        },
    )
    return own + node.children.flatMap(::nodes)
}

private fun focused(node: SemanticsNode): List<kotlinx.serialization.json.JsonObject> =
    (if (node.config.getOrNull(SemanticsProperties.Focused) == true) listOf(buildJsonObject {
        put("focused", JsonPrimitive(node.words().joinToString("\n")))
        if (SemanticsProperties.EditableText in node.config) put("typing", true)
    }) else emptyList()) +
        node.children.flatMap(::focused)
