package study.page

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Article
import androidx.compose.material.icons.automirrored.rounded.FormatListBulleted
import androidx.compose.material.icons.automirrored.rounded.MenuBook
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ClosedCaption
import androidx.compose.material.icons.rounded.CloudOff
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Explore
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SmartDisplay
import androidx.compose.material.icons.rounded.Style
import androidx.compose.material.icons.rounded.Subtitles
import androidx.compose.material.icons.rounded.SystemUpdateAlt
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.LocalNuvioListItemSpacing
import com.nuvio.app.core.ui.LocalScreenActive
import com.nuvio.app.core.ui.NuvioDesktopVerticalScrollbar
import com.nuvio.app.core.ui.NuvioDragHandle
import com.nuvio.app.core.ui.NuvioLoadingIndicator
import com.nuvio.app.core.ui.NuvioProgressBar
import com.nuvio.app.core.ui.NuvioReorderableItem
import com.nuvio.app.core.ui.NuvioReorderableLazyColumn
import com.nuvio.app.core.ui.NuvioScreenHeader
import com.nuvio.app.core.ui.NuvioSectionLabel
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.PlatformBackHandler
import com.nuvio.app.core.ui.ScreenActivityEffect
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.core.ui.nuvioContentEntry
import com.nuvio.app.core.ui.nuvioDesktopDragScroll
import com.nuvio.app.core.ui.nuvioFocusBorder
import com.nuvio.app.features.settings.SettingsGroup
import com.nuvio.app.features.settings.SettingsGroupDivider
import com.nuvio.app.features.settings.SettingsNavigationRow
import com.nuvio.app.features.settings.TabletPageHeader
import com.nuvio.app.features.settings.settingsCardSegment
import kotlinx.coroutines.delay
import kotlinx.serialization.json.JsonPrimitive
import sh.calvin.reorderable.ReorderableCollectionItemScope

// The settings of the study tools inside Nuvio's own settings: a list of pages, the pages, and records opened on them.

/** What Nuvio's settings show in their sidebar. */
object StudyTools {
    val title: String get() = "Study tools"
    val icon: ImageVector get() = Icons.Rounded.Translate
}

private val ICONS: Map<String, ImageVector> by lazy {
    mapOf(
        "search" to Icons.Rounded.Search, "popup" to Icons.AutoMirrored.Rounded.Article, "subtitles" to Icons.Rounded.Subtitles,
        "subtitles-second" to Icons.Rounded.ClosedCaption, "book" to Icons.AutoMirrored.Rounded.MenuBook, "cards" to Icons.Rounded.Style,
        "image" to Icons.Rounded.Image, "speaker" to Icons.AutoMirrored.Rounded.VolumeUp, "keyboard" to Icons.Rounded.Keyboard,
        "list" to Icons.AutoMirrored.Rounded.FormatListBulleted, "player" to Icons.Rounded.SmartDisplay, "update" to Icons.Rounded.SystemUpdateAlt,
        "check" to Icons.Rounded.CheckCircle, "compass" to Icons.Rounded.Explore,
    )
}

/** A page, or a record opened on it. [path] is the page and then, for every record, the list it is in and its id. */
private class Level(val path: List<String>, val title: String, val groups: List<Group>, val list: Item? = null, val record: Record? = null) {
    val name get() = path.joinToString("\n")

    /** The row on the level above that leads here. */
    val row get() = path.last()
}

/** A list of records as the program described it last. */
private fun listAt(path: List<String>, id: String): Item? =
    Settings.described?.let { levelAt(it, path) }?.groups.orEmpty().flatMap { it.items }.find { it.id == id }

/** What is gone, like a removed record, ends the path before it. */
private fun levelAt(described: Described, path: List<String>): Level? {
    val page = described.pages.find { it.id == path.firstOrNull() } ?: return null
    var level = Level(path.take(1), page.title, page.groups)
    for ((id, name) in path.drop(1).chunked(2).filter { it.size == 2 }) {
        val list = level.groups.flatMap { it.items }.find { it.id == id && it.kind == "records" } ?: break
        val record = list.records.find { it.id == name } ?: break
        level = Level(level.path + id + name, record.title, listOf(Group("", "", record.note, record.items)), list, record)
    }
    return level
}

/**
 * The whole area next to Nuvio's sidebar, or the whole screen when [narrow]. The header begins at [top], and [bottom] is
 * covered by Nuvio's navigation. [onLeave] leads back from the first level. [guard] runs what goes on in the background,
 * where a mistake would close Nuvio's window.
 */
@Composable
fun StudyToolsPane(top: Dp, bottom: Dp, narrow: Boolean, onLeave: (() -> Unit)?, guard: suspend (suspend () -> Unit) -> Unit = { it() }) {
    ScreenActivityEffect { visible -> if (visible) guard { Settings.follow() } }
    var path by rememberSaveable(stateSaver = listSaver<List<String>, String>({ it }, { it })) { mutableStateOf(emptyList()) }
    var left by remember { mutableStateOf<String?>(null) }
    var opened by remember { mutableStateOf(false) }
    val level = Settings.described?.let { levelAt(it, path) }
    // Going back finds a list as it was. A page that is opened again starts at its top.
    val levels = rememberSaveableStateHolder()
    val back: (() -> Unit)? = if (level == null) onLeave else ({
        levels.removeState(level.name)
        left = level.row
        path = level.path.dropLast(if (level.record == null) 1 else 2)
    })
    PlatformBackHandler(enabled = back != null && LocalScreenActive.current) { back?.invoke() }
    levels.SaveableStateProvider(level?.name.orEmpty()) {
        LevelList(
            level, top, bottom, wide = !narrow, back,
            open = { left = null; opened = true; path = it }, left, returned = { left = null },
            follow = { to, row -> left = row; path = to }, opened, begun = { opened = false },
        )
    }
}

@Composable
private fun LevelList(
    level: Level?, top: Dp, bottom: Dp, wide: Boolean, back: (() -> Unit)?, open: (List<String>) -> Unit, left: String?, returned: () -> Unit,
    follow: (List<String>, String) -> Unit, opened: Boolean, begun: () -> Unit,
) {
    val tokens = MaterialTheme.nuvio
    val described = Settings.described
    val state = rememberLazyListState()
    val gap = if (wide) 18.dp else tokens.spacing.listGap
    val side = if (wide) 40.dp else tokens.spacing.screenHorizontal
    var sought by rememberSaveable(stateSaver = TextFieldValue.Saver) { mutableStateOf(TextFieldValue()) }
    val order = remember { mutableStateMapOf<String, List<String>>() }
    val cards = Cards(level, wide, described?.markers.orEmpty(), order, open, left, returned)
    val header = remember { FocusRequester() }
    val focus = LocalFocusManager.current
    if (opened) LaunchedEffect(Unit) {
        // The row that led here is gone and the focus with it. The arrows go on from the first row.
        withFrameNanos { }
        if (runCatching { header.requestFocus() }.isSuccess) focus.moveFocus(FocusDirection.Next)
        begun()
    }
    Box(Modifier.fillMaxSize().then(if (wide) Modifier.nuvioContentEntry() else Modifier.background(tokens.colors.background))) {
        // Nuvio only tells the parts of a card how far they are apart where something can be moved.
        CompositionLocalProvider(LocalNuvioListItemSpacing provides gap) {
            NuvioReorderableLazyColumn(
                state = state,
                onReorder = if (level?.groups.orEmpty().any { group -> group.items.any { it.movable } }) cards::reorder else null,
                itemSpacing = gap,
                modifier = Modifier.fillMaxSize().nuvioDesktopDragScroll(state, Orientation.Vertical),
                contentPadding = PaddingValues(side, if (wide) top else 0.dp, side, bottom + if (wide) 40.dp else tokens.spacing.screenBottom),
                scrollThresholdPadding = PaddingValues(top = top, bottom = bottom),
            ) {
                val title = level?.title ?: StudyTools.title
                if (wide) item("title") { Box(Modifier.focusRequester(header)) { TabletPageHeader(title = title, showBack = back != null, onBack = { back?.invoke() }) } }
                else stickyHeader("title") { Box(Modifier.focusRequester(header)) { NuvioScreenHeader(title = title, topPadding = top, onBack = back) } }
                news(described, wide, passed = opened)
                when {
                    described == null -> Unit
                    level != null -> {
                        for ((index, group) in level.groups.withIndex()) cards.card(this, "$index ${group.id}", group)
                        if (level.record != null && level.list != null) item("record") {
                            RecordActions(level.path.dropLast(2), level.list, level.record, wide, left, returned, follow, leave = { back?.invoke() })
                        }
                    }
                    else -> {
                        item("search") { SearchField(sought, { sought = it }, "Search study tools") }
                        if (sought.text.isBlank()) item("pages") { Pages(described.pages, wide, open, left, returned) }
                        else cards.found(this, described.pages, sought.text)
                    }
                }
            }
        }
        NuvioDesktopVerticalScrollbar(
            state = state,
            modifier = Modifier.align(Alignment.CenterEnd).fillMaxHeight().padding(top = if (wide) top else 8.dp, bottom = 8.dp, end = 4.dp),
        )
    }
}

/** What concerns everything: the program is gone, something is wrong in the file, something is being done. */
private fun LazyListScope.news(described: Described?, wide: Boolean, passed: Boolean) {
    // While a page opens, the focus goes past this to the page's first row.
    val reachable = Modifier.focusProperties { canFocus = !passed }
    if (Settings.silent) item("silent") {
        SettingsGroup(isTablet = wide, modifier = reachable) {
            SettingsNavigationRow(
                title = "The study tools do not answer",
                description = "These settings come from Nuvigo, the program that starts Nuvio. If this stays, close Nuvio and open it again.",
                icon = Icons.Rounded.CloudOff,
                isTablet = wide,
                trailingContent = { Strong("Try again") },
                onClick = Settings::tryAgain,
            )
        }
    } else if (described == null) item("loading") {
        // An answer usually takes a moment that nobody should see.
        var late by remember { mutableStateOf(false) }
        LaunchedEffect(Unit) { delay(400); late = true }
        Box(Modifier.fillMaxWidth().height(160.dp), Alignment.Center) { if (late) NuvioLoadingIndicator() }
    }
    val tidings = Settings.notices
    if (tidings.isNotEmpty()) item("notices") {
        SettingsGroup(isTablet = wide, modifier = reachable) {
            for ((index, notice) in tidings.withIndex()) {
                if (index > 0) SettingsGroupDivider(isTablet = wide)
                Row(Modifier.fillMaxWidth().padding(start = edge(wide), end = if (notice.level == null) 8.dp else edge(wide)), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                    val colors = MaterialTheme.nuvio.colors
                    val (icon, color) = when (notice.level) {
                        "error" -> Icons.Rounded.ErrorOutline to colors.danger
                        "warning" -> Icons.Rounded.WarningAmber to colors.warning
                        else -> Icons.Rounded.Info to colors.accent
                    }
                    Icon(icon, null, tint = color)
                    Text(notice.text, Modifier.weight(1f).padding(vertical = 14.dp), colors.textPrimary, style = MaterialTheme.typography.bodyMedium)
                    if (notice.level == null) Round({ Settings.close(notice) }, Icons.Rounded.Close, "Close")
                }
            }
        }
    }
    val jobs = described?.jobs.orEmpty()
    if (jobs.isNotEmpty()) item("jobs") {
        SettingsGroup(isTablet = wide) {
            for ((index, job) in jobs.withIndex()) {
                if (index > 0) SettingsGroupDivider(isTablet = wide)
                Column(Modifier.fillMaxWidth().padding(horizontal = edge(wide), vertical = 14.dp), Arrangement.spacedBy(10.dp)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(job.title, Modifier.weight(1f), MaterialTheme.nuvio.colors.textPrimary, style = MaterialTheme.typography.bodyMedium)
                        if (job.progress == null) NuvioLoadingIndicator(Modifier.size(MaterialTheme.nuvio.icons.sm))
                        else Text("${(job.progress * 100).toInt()}%", color = MaterialTheme.nuvio.colors.textSecondary, style = MaterialTheme.typography.bodyMedium)
                    }
                    job.progress?.let { NuvioProgressBar(it) }
                }
            }
        }
    }
}

@Composable
private fun Pages(pages: List<Page>, wide: Boolean, open: (List<String>) -> Unit, left: String?, returned: () -> Unit) = SettingsGroup(isTablet = wide) {
    for ((index, page) in pages.withIndex()) key(page.id) {
        if (index > 0) SettingsGroupDivider(isTablet = wide)
        Returning(page.id == left, returned) {
            SettingsNavigationRow(
                title = page.title, description = page.note, icon = ICONS[page.icon] ?: Icons.Rounded.Tune, isTablet = wide, onClick = { open(listOf(page.id)) },
            )
        }
    }
}

/** The row that somebody comes back to has the focus again, so that the keyboard goes on from there. */
@Composable
private fun Returning(here: Boolean, returned: () -> Unit, content: @Composable () -> Unit) {
    val focus = remember { FocusRequester() }
    Box(Modifier.focusRequester(focus)) { content() }
    if (here) LaunchedEffect(Unit) {
        withFrameNanos { }
        runCatching { focus.requestFocus() }
        returned()
    }
}

@Composable
private fun Head(title: String, note: String?) = Column(Modifier.fillMaxWidth().padding(horizontal = NuvioTokens.Radius.card), Arrangement.spacedBy(6.dp)) {
    if (title.isNotEmpty()) NuvioSectionLabel(title)
    if (note != null) Text(note, color = MaterialTheme.nuvio.colors.textMuted, style = MaterialTheme.typography.bodySmall)
}

@Composable
internal fun Rows(items: List<Item>, wide: Boolean, markers: Map<String, List<Choice>>) = SettingsGroup(isTablet = wide) {
    for ((index, item) in items.withIndex()) key(item.id) {
        if (index > 0) SettingsGroupDivider(isTablet = wide)
        ItemRow(item, wide, markers)
    }
}

private val Item.movable get() = kind == "records" && json["movable"].flag == true

/** The groups of a level as Nuvio's cards. */
private class Cards(
    private val level: Level?, private val wide: Boolean, private val markers: Map<String, List<Choice>>,
    private val order: MutableMap<String, List<String>>, private val open: (List<String>) -> Unit, private val left: String?, private val returned: () -> Unit,
) {
    private class Part(val key: String, val movable: Boolean = false, val content: @Composable (ReorderableCollectionItemScope?) -> Unit)

    fun card(scope: LazyListScope, key: String, group: Group) {
        if (group.items.none { it.kind == "records" }) return scope.item("card $key") {
            Column {
                if (group.title.isNotEmpty() || group.note != null) {
                    Head(group.title, group.note)
                    Spacer(Modifier.height(if (wide) MaterialTheme.nuvio.spacing.listGap else NuvioTokens.Space.s10))
                }
                if (group.items.isNotEmpty()) Rows(group.items, wide, markers)
            }
        }
        // Records can be dragged, so each of them is an item of the list, drawn as a part of one card.
        val only = group.items.singleOrNull()
        val title = group.title.ifEmpty { only?.title.orEmpty() }
        val note = group.note ?: only?.note
        if (title.isNotEmpty() || note != null) scope.item("head $key") {
            // As far from its card as the heads of the other groups, although it is an item of its own.
            Box(Modifier.shorter((LocalNuvioListItemSpacing.current ?: 0.dp) - if (wide) MaterialTheme.nuvio.spacing.listGap else NuvioTokens.Space.s10)) { Head(title, note) }
        }
        val parts = group.items.flatMap { if (it.kind == "records") records(it, labelled = it != only) else listOf(Part("item ${it.id}") { _ -> ItemRow(it, wide, markers) }) }
        scope.itemsIndexed(unique(parts), key = { _, part -> part.key }) { index, part ->
            NuvioReorderableItem(key = part.key, enabled = part.movable, compactOnDrag = false) { handle, dragged ->
                Column(Modifier.settingsCardSegment(isFirst = index == 0, isLast = index == parts.lastIndex, isLifted = dragged)) {
                    if (index > 0) SettingsGroupDivider(isTablet = wide)
                    part.content(handle.takeIf { part.movable })
                }
                if (part.movable) {
                    var lifted by remember { mutableStateOf(false) }
                    LaunchedEffect(dragged) {
                        if (lifted && !dragged) drop(part.key)
                        lifted = dragged
                    }
                }
            }
        }
    }

    /** Two items with one key would end Nuvio's list with an exception. */
    private fun unique(parts: List<Part>): List<Part> {
        val seen = HashSet<String>()
        return parts.mapIndexed { index, part -> if (seen.add(part.key)) part else Part("$index ${part.key}", content = part.content) }
    }

    private fun records(list: Item, labelled: Boolean): List<Part> = buildList {
        if (labelled) add(Part("label ${list.id}") { _ -> Column(Modifier.padding(edge(wide), 14.dp, edge(wide), 6.dp)) { Label(list.title, list.note) } })
        val records = order[list.id]?.let { ids -> list.records.sortedBy { ids.indexOf(it.id) } } ?: list.records
        for (record in records) add(Part(rowKey(list.id, record.id), list.movable && list.enabled && records.size > 1) { handle ->
            Returning(left == record.id, returned) { RecordRow(list, record, handle) }
        })
        if (records.isEmpty()) add(Part("none ${list.id}") { _ ->
            Text("Nothing here yet", Modifier.fillMaxWidth().padding(horizontal = edge(wide), vertical = 14.dp), MaterialTheme.nuvio.colors.textMuted, style = MaterialTheme.typography.bodyMedium)
        })
        if (list.add != null) add(Part("add ${list.id}") { _ ->
            ActionRow(list.add, wide, Icons.Rounded.Add) { added(list) }
            Remarks(list.warning, Settings.problems[list.add.id] ?: Settings.problems[list.id], wide)
        })
    }

    @Composable
    private fun Label(title: String, note: String?) {
        if (title.isNotEmpty()) NuvioSectionLabel(title)
        if (note != null) Text(note, color = MaterialTheme.nuvio.colors.textMuted, style = MaterialTheme.typography.bodySmall)
    }

    @Composable
    private fun RecordRow(list: Item, record: Record, handle: ReorderableCollectionItemScope?) {
        val colors = MaterialTheme.nuvio.colors
        SettingsNavigationRow(
            title = record.title.ifEmpty { "Without a name" }, description = record.note, enabled = list.enabled, isTablet = wide,
            trailingContent = {
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    record.main?.let { main ->
                        Switch(
                            // The row opens the record, so the switch is a stop of its own and shows the focus around itself.
                            modifier = Modifier.padding(vertical = 4.dp).nuvioFocusBorder(CircleShape).size(60.dp, 40.dp).semantics { contentDescription = record.title },
                            checked = Settings.value(main).flag == true,
                            onCheckedChange = { Settings.set(main, JsonPrimitive(it)) },
                            enabled = list.enabled && main.enabled,
                            colors = SwitchDefaults.colors(
                                checkedThumbColor = colors.onAccent, checkedTrackColor = colors.accent,
                                uncheckedThumbColor = colors.textMuted, uncheckedTrackColor = colors.borderDefault,
                            ),
                        )
                    }
                    // Only the mouse can pull it. The keyboard moves a record on the record's own page.
                    if (handle != null) with(handle) { NuvioDragHandle("Move ${record.title}", colors.textMuted, Modifier.focusProperties { canFocus = false }) }
                }
            },
            onClick = { open(level?.path.orEmpty() + list.id + record.id) },
        )
        Remarks(null, record.main?.let { Settings.problems[it.id] }, wide)
    }

    /** What has just been added is opened, because it usually needs to be filled in. */
    private fun added(list: Item) {
        val path = level?.path ?: return
        val known = list.records.map { it.id }.toSet()
        listAt(path, list.id)?.records.orEmpty().singleOrNull { it.id !in known }?.let { open(path + list.id + it.id) }
    }

    private fun rowKey(list: String, record: String) = "record\n$list\n$record"
    private fun ids(list: String) = level?.groups.orEmpty().flatMap { it.items }.find { it.id == list }?.records.orEmpty().map { it.id }

    fun reorder(from: Any, to: Any): Boolean {
        val (_, list, moved) = from.toString().split("\n", limit = 3).takeIf { it.size == 3 } ?: return false
        val (_, other, target) = to.toString().split("\n", limit = 3).takeIf { it.size == 3 } ?: return false
        val now = order[list] ?: ids(list)
        val (start, end) = now.indexOf(moved) to now.indexOf(target)
        if (list != other || start < 0 || end < 0) return false
        order[list] = now.toMutableList().apply { add(end, removeAt(start)) }
        return true
    }

    private fun drop(key: String) {
        val (_, id, record) = key.split("\n", limit = 3)
        val to = order[id]?.indexOf(record) ?: return
        val list = level?.groups.orEmpty().flatMap { it.items }.find { it.id == id }
        if (list == null || to < 0 || ids(id).indexOf(record) == to) order.remove(id) else Settings.move(list, record, to) { order.remove(id) }
    }

    /** Every setting that has all the words, ready to be changed right here. */
    fun found(scope: LazyListScope, pages: List<Page>, text: String) {
        val words = text.trim().split(Regex("\\s+"))
        var any = false
        for ((number, page) in pages.withIndex()) for ((index, group) in page.groups.withIndex()) {
            val items = group.items.filter { item ->
                val about = listOfNotNull(page.title, group.title, item.title, item.note) + item.records.map { it.title }
                words.all { word -> about.any { it.contains(word, ignoreCase = true) } }
            }
            if (items.isEmpty()) continue
            any = true
            scope.item("found $number $index") {
                Column {
                    Head(listOf(page.title, group.title).filter { it.isNotEmpty() }.distinct().joinToString("  ·  "), null)
                    Spacer(Modifier.height(if (wide) MaterialTheme.nuvio.spacing.listGap else NuvioTokens.Space.s10))
                    SettingsGroup(isTablet = wide) {
                        for ((place, item) in items.withIndex()) key(item.id) {
                            if (place > 0) SettingsGroupDivider(isTablet = wide)
                            if (item.kind != "records") ItemRow(item, wide, markers)
                            else SettingsNavigationRow(title = item.title.ifEmpty { page.title }, description = item.note ?: page.note, isTablet = wide, onClick = { open(listOf(page.id)) })
                        }
                    }
                }
            }
        }
        if (!any) scope.item("nothing") {
            SettingsGroup(isTablet = wide) {
                Text("No setting has all of these words", Modifier.padding(horizontal = edge(wide), vertical = 18.dp), MaterialTheme.nuvio.colors.textPrimary, style = MaterialTheme.typography.bodyLarge)
            }
        }
    }
}

/** What can be done with the record itself. Moving it is the same as dragging it in the list at [above]. */
@Composable
private fun RecordActions(
    above: List<String>, list: Item, record: Record, wide: Boolean, left: String?, returned: () -> Unit, follow: (List<String>, String) -> Unit, leave: () -> Unit,
) {
    val at = list.records.indexOfFirst { it.id == record.id }
    val last = list.records.lastIndex
    val movable = list.movable && list.enabled && last > 0
    if (!movable && !record.removable) return
    var asking by remember { mutableStateOf(false) }
    val move = { to: Int, row: String ->
        Settings.move(list, record.id, to) {
            // Its id can be its number, and is another one then.
            val now = listAt(above, list.id)?.records?.getOrNull(to)
            if (now != null) follow(above + list.id + now.id, if (to == 0) DOWN else if (to == last) UP else row)
        }
    }
    val remove = { Settings.remove(list, record, leave) }
    Column {
        if (movable) {
            Head("Place ${at + 1} of ${last + 1}", null)
            Spacer(Modifier.height(if (wide) MaterialTheme.nuvio.spacing.listGap else NuvioTokens.Space.s10))
        }
        SettingsGroup(isTablet = wide) {
            if (movable) {
                Returning(left == UP, returned) {
                    SettingsNavigationRow("Move up", null, Icons.Rounded.ArrowUpward, enabled = at > 0, isTablet = wide, onClick = { move(at - 1, UP) })
                }
                SettingsGroupDivider(isTablet = wide)
                Returning(left == DOWN, returned) {
                    SettingsNavigationRow("Move down", null, Icons.Rounded.ArrowDownward, enabled = at < last, isTablet = wide, onClick = { move(at + 1, DOWN) })
                }
            }
            if (movable && record.removable) SettingsGroupDivider(isTablet = wide)
            if (record.removable) SettingsNavigationRow(
                title = "Remove", description = null, icon = Icons.Rounded.DeleteOutline, enabled = list.enabled, isTablet = wide,
                onClick = { if (record.confirm == null) remove() else asking = true },
            )
            Remarks(null, Settings.problems[list.id], wide)
        }
    }
    if (asking && record.confirm != null) ConfirmDialog(record.title, record.confirm, "Remove", destructive = true, close = { asking = false }, act = remove)
}

private const val UP = "\nup"
private const val DOWN = "\ndown"
