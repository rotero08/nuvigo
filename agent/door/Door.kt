/**
 * The way from Nuvio's settings into the study tools. SettingsTransformer.java makes Nuvio's settings screen
 * call these functions where it called its own ones, and each of them passes on what it was given.
 */
package study.door

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import com.nuvio.app.controller.ControllerFocusEngine
import com.nuvio.app.controller.ControllerManager
import com.nuvio.app.core.ui.ContentEntry
import com.nuvio.app.core.ui.LocalNuvioBottomNavigationOverlayPadding
import com.nuvio.app.core.ui.LocalScreenActive
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.core.ui.nuvioContentEntry
import com.nuvio.app.core.ui.nuvioPlatformExtraTopPadding
import com.nuvio.app.core.ui.nuvioSafeBottomPadding
import com.nuvio.app.features.settings.SettingsCategory
import com.nuvio.app.features.settings.SettingsGroup
import com.nuvio.app.features.settings.SettingsNavigationRow
import com.nuvio.app.features.settings.SettingsPage
import com.nuvio.app.features.settings.SettingsSearchEntry
import com.nuvio.app.features.settings.SettingsSearchTarget
import com.nuvio.app.features.settings.SettingsSidebarItem
import com.nuvio.app.features.settings.settingsSearchRootContent
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import study.page.AniListCard
import study.page.StudyTools
import study.page.StudyToolsPane
import study.page.StudyTrackers

private const val NOTE = "Looking words up, subtitles, cards and sound"

/** Whether the study tools are open in a settings screen. It lives as long as Nuvio's own choice of a page. */
private class Door(open: Boolean) {
    var open by mutableStateOf(open)
        private set

    /** Nuvio's search has the results it was opened from, and back returns to them. */
    var fromSearch by mutableStateOf(false)
        private set

    /** Every visit starts at the first page. */
    var visit by mutableIntStateOf(0)
        private set

    /** What a click on the selected category does: it leaves Nuvio's page and search. */
    var home: () -> Unit = {}
    val entry = FocusRequester()

    fun enter(fromSearch: Boolean = false) {
        this.fromSearch = fromSearch
        visit++
        open = true
    }

    fun leave() {
        open = false
    }
}

private val LocalDoor = staticCompositionLocalOf { Door(false) }

/** Around both layouts of the settings screen. */
@Composable
fun screen(holder: SaveableStateHolder, key: Any, content: @Composable () -> Unit) {
    val door = rememberSaveable(saver = Saver({ it.open }, { Door(it) })) { Door(false) }
    CompositionLocalProvider(LocalDoor provides door) { holder.SaveableStateProvider(key, content) }
}

/** A category in the sidebar. The last one is followed by the study tools. */
@Composable
fun sidebarItem(label: String, icon: ImageVector, selected: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val door = LocalDoor.current
    val last = icon == SettingsCategory.entries.last().icon
    if (selected) SideEffect { door.home = onClick }
    SettingsSidebarItem(
        label = label,
        icon = icon,
        selected = selected && !door.open,
        onClick = {
            door.leave()
            onClick()
        },
        modifier = if (last && !Net.torn) Modifier.focusProperties { down = door.entry }.then(modifier) else modifier,
    )
    if (last && !Net.torn) {
        SettingsSidebarItem(
            label = StudyTools.title,
            icon = StudyTools.icon,
            selected = door.open,
            onClick = {
                door.home()
                door.enter()
            },
            modifier = Modifier
                .focusProperties {
                    down = FocusRequester.Cancel
                    right = ContentEntry.requester
                }
                .focusRequester(door.entry),
        )
    }
}

/**
 * The part of the settings screen that shows a page, in the wide and in the narrow layout. `chrome` is the
 * space that Nuvio's bar at the top takes, and `toTop` asks for the start of the page.
 */
@Composable
fun content(holder: SaveableStateHolder, key: Any, content: @Composable () -> Unit, chrome: Any?, toTop: Any?, narrow: Boolean) {
    val door = LocalDoor.current
    val root = key == SettingsPage.Root.name
    if (door.open && root && !Net.torn) {
        Open(door, chrome as Dp?, toTop as Flow<*>?, narrow)
    } else {
        // Something asked for one of Nuvio's own pages.
        if (door.open) SideEffect { door.leave() }
        holder.SaveableStateProvider(key, content)
    }
}

@Composable
private fun Open(door: Door, chrome: Dp?, toTop: Flow<*>?, narrow: Boolean) {
    val insets = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val spacing = MaterialTheme.nuvio.spacing
    val leave: (() -> Unit)? = if (narrow || door.fromSearch) door::leave else null
    remember { Net.Page(door::leave) }
    // Before the ones of the page itself, which are asked first then.
    PlatformBackHandler(enabled = leave != null && LocalScreenActive.current, onBack = door::leave)
    // Like Nuvio does it for a page of its own that opens.
    val focus = LocalFocusManager.current
    LaunchedEffect(Unit) {
        if (leave != null) Net.guard {
            if (ControllerFocusEngine.hasInteractiveContent || !ControllerManager.isNavigationActive.value) return@guard
            delay(200)
            focus.clearFocus(force = true)
            if (!ContentEntry.request()) focus.moveFocus(FocusDirection.Next)
        }
    }
    LaunchedEffect(toTop) {
        Net.guard { toTop?.collect { if (narrow) door.leave() else door.enter() } }
    }
    val top = chrome ?: if (narrow) spacing.screenTop + insets + nuvioPlatformExtraTopPadding else max(insets + 24.dp, 48.dp) + 64.dp
    val bottom = if (narrow) nuvioSafeBottomPadding() else LocalNuvioBottomNavigationOverlayPadding.current
    Box(Modifier.fillMaxSize().nuvioContentEntry()) {
        key(door.visit) { StudyToolsPane(top, bottom, narrow, leave, Net::guard) }
    }
}

/** The narrow layout lists all categories below each other. The study tools come after the last one, as in the sidebar. */
fun list(list: LazyListScope): LazyListScope = object : LazyListScope by list {
    override fun item(key: Any?, contentType: Any?, content: @Composable LazyItemScope.() -> Unit) {
        list.item(key, contentType, content)
        if (key == SettingsCategory.entries.last().name) list.item(key = "study-tools") {
            val door = LocalDoor.current
            if (!Net.torn) SettingsGroup(isTablet = false) {
                SettingsNavigationRow(title = StudyTools.title, description = NOTE, icon = StudyTools.icon, isTablet = false, onClick = { door.enter() })
            }
        }
    }
}

/** Nuvio's page "Tracking" begins with its services. AniList is the last of them, and the trackers of the study tools come next. */
fun tracking(list: LazyListScope, wide: Boolean): LazyListScope = object : LazyListScope by list {
    private var first = true

    override fun item(key: Any?, contentType: Any?, content: @Composable LazyItemScope.() -> Unit) {
        if (!first) return list.item(key, contentType, content)
        first = false
        list.item(key, contentType) {
            Column(verticalArrangement = Arrangement.spacedBy(if (wide) 16.dp else 12.dp)) {
                content()
                Ours { AniListCard(Net::guard) }
            }
        }
        list.item(key = "study-trackers") { Ours { StudyTrackers(wide, Net::guard) } }
    }
}

/**
 * A part of ours on one of Nuvio's pages. After a mistake in it, the page goes on without.
 *
 * Compose takes up rows again that have left the screen, and it cannot hold back a mistake in the middle of that. So our
 * part has a box around it that is a new one each time, and comes into it when the row is measured.
 */
@Composable
private fun Ours(content: @Composable () -> Unit) {
    if (Net.torn) return
    remember { Net.Page {} }
    key(remember { Anew() }) { BoxWithConstraints { content() } }
}

/** Not equal to any other. They all have the same number, because that is how rememberSaveable finds what it has kept. */
private class Anew {
    override fun hashCode() = 0
}

/** Nuvio's search finds the study tools too. */
internal fun LazyListScope.search(
    query: String,
    entries: @Composable () -> List<SettingsSearchEntry>,
    isTablet: Boolean,
    showSearchField: Boolean,
    animateSearchField: Boolean,
    onQueryChange: (String) -> Unit,
    onTargetClick: (SettingsSearchTarget) -> Unit,
) {
    // Nuvio's list of targets is closed, so ours are known by being the same object.
    val ours = SettingsSearchTarget.Page(SettingsPage.Root)
    var door: Door? = null
    settingsSearchRootContent(
        query = query,
        entries = {
            door = LocalDoor.current
            if (Net.torn) entries() else entries().let { theirs ->
                // The trackers are on a page of Nuvio's, so they are named like its own ones there.
                val services = theirs.find { it.key == "simkl-authentication" }
                theirs + SettingsSearchEntry("study-tools", StudyTools.title, NOTE, StudyTools.title, "", StudyTools.title, StudyTools.icon, ours) + listOfNotNull(
                    services?.copy(key = "study-anilist", title = "AniList", description = "Add the anime episodes that you finish to your list"),
                    services?.copy(key = "study-nihongotracker", title = "NihongoTracker", description = "Log what you have watched", section = "Study tool trackers"),
                )
            }
        },
        isTablet = isTablet,
        showSearchField = showSearchField,
        animateSearchField = animateSearchField,
        onQueryChange = onQueryChange,
        onTargetClick = { target -> if (target === ours) door?.enter(fromSearch = true) else onTargetClick(target) },
    )
}
