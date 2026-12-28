package com.nuvio.app.nuvigo

import com.nuvio.app.core.poster.CustomPosterScreen
import com.nuvio.app.core.poster.CustomPosterUrlRepository
import com.nuvio.app.core.poster.withCustomPosterUrls
import com.nuvio.app.features.addons.AddonRepository
import com.nuvio.app.features.addons.ManagedAddon
import com.nuvio.app.features.addons.httpGetText
import com.nuvio.app.features.catalog.CatalogTarget
import com.nuvio.app.features.catalog.buildCatalogUrl
import com.nuvio.app.features.catalog.mergeCatalogItems
import com.nuvio.app.features.home.HomeCatalogDefinition
import com.nuvio.app.features.home.HomeCatalogParser
import com.nuvio.app.features.home.HomeCatalogSection
import com.nuvio.app.features.home.HomeCatalogSettingsRepository
import com.nuvio.app.features.home.MetaPreview
import com.nuvio.app.features.home.buildHomeCatalogDefinitions
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull

/** How long nobody asks again, for somebody who opens Nuvio several times in a row. */
private const val YOUNG = 10 * 60_000L

/** So long a row that is there stays as it is until the next start, and does not change under somebody's eyes. */
private const val SAME = 12 * 3_600_000L

/** What came so shortly before is still the newest. */
private const val MOMENT = 5 * 60_000L

/** Rows that the home can ask for at the same time, in place of Nuvio's four. */
internal const val STUDY_ROWS_AT_ONCE = 200

/** What one addon is asked for at the same time. */
private const val AT_ONCE = 6

/** How long the home waits for an addon that has never answered. Its row comes later. */
private const val PATIENCE = 5_000L

/** The start of the names of our own rows in the home. */
private const val OURS = "server:nuvigo:"

/** Later pages of a row have their start in the address, like /skip=100.json or &skip=100.json. */
private val LATER = Regex("[/&]skip=\\d+(?=\\.json)")

/**
 * Nuvio's home, there at once. At each start Nuvio asks every addon what it has and then for each of its rows, four at a
 * time, and shows nothing until the first ones have answered. One slow addon holds back all others. Here the last answers
 * are kept, and the home starts with them. All are asked anew meanwhile, and a row that has changed is swapped in place.
 * The first time there are none, and then a slow addon holds back nobody but itself. Computers have this file, too
 * (agent/build.py).
 *
 * `read` and `write` keep a text under a short name over the next start, and `show` puts rows into Nuvio's home. A row
 * has `most` titles, which can be on several `pages` of an addon. `target` is where Nuvio finds all of them.
 */
internal class StudyStart(
    private val most: Int,
    private val pages: Int,
    private val target: (HomeCatalogDefinition) -> CatalogTarget.Addon,
    private val now: () -> Long,
    private val read: (String) -> String?,
    private val write: (String, String) -> Unit,
    private val show: suspend (Map<String, HomeCatalogSection>) -> Unit,
) {
    /** What an addon has said, and when. The text is empty if it did not answer. */
    private class Answer(val at: Long, val text: String)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val turn = Mutex()
    private val asked = mutableSetOf<String>()
    private val slots = mutableMapOf<String, Semaphore>()
    private var rows: Pair<List<ManagedAddon>, Map<String, HomeCatalogDefinition>> = Pair(emptyList(), emptyMap())
    private val changed = Channel<HomeCatalogDefinition>(Channel.UNLIMITED)

    init {
        scope.launch {
            for (first in changed) {
                delay(300) // several often come at once
                val some = mutableSetOf(first)
                while (true) some += changed.tryReceive().getOrNull() ?: break
                val new = some.mapNotNull { row -> quietly { section(row) }?.let { row.cacheKey to it } }.toMap()
                if (new.isNotEmpty()) launch { quietly { show(new) } }
            }
        }
        scope.launch {
            // The home takes over what the addons have said some moments later, and on a slow device that can take long.
            combine(AddonRepository.uiState, HomeCatalogSettingsRepository.uiState) { said, _ -> said.addons }.collectLatest {
                delay(500)
                quietly { choose(it) }
            }
        }
    }

    /** What an addon says at an address, in place of Nuvio's own request. Only the home gets an answer from before. */
    suspend fun get(url: String): String {
        val manifest = "/manifest.json" in url
        if (!manifest && ("/catalog/" !in url || "search=" in url)) return httpGetText(url)
        val row = quietly { row(url) }
        if (row == null && !(manifest && AddonRepository.uiState.value.addons.any { it.manifestUrl == url })) return httpGetText(url)
        val first = turn.withLock { asked.add(url) }
        val before = kept(url)
        val age = now() - (before?.at ?: 0)
        if (before != null && (first || age < MOMENT)) {
            if (age > YOUNG || before.text.isEmpty()) later(url, before, row)
            return before.text.ifEmpty { throw IllegalStateException("This addon did not answer the last time") }
        }
        return if (first && row != null) soon(url, row) else ask(url, row != null)
    }

    /** Remembers what an addon has said when somebody had Nuvio load everything anew. */
    suspend fun hear(url: String, text: String) {
        if ("/manifest.json" in url || ("/catalog/" in url && "search=" !in url && quietly { row(url) } != null)) quietly { keep(url, text) }
    }

    private suspend fun ask(url: String, row: Boolean): String = try {
        val slot = turn.withLock { slots.getOrPut(url.substringAfter("://").substringBefore("/")) { Semaphore(AT_ONCE) } }
        (if (row) slot.withPermit { httpGetText(url) } else httpGetText(url)).also { keep(url, it) }
    } catch (e: Throwable) {
        if (e !is CancellationException && row) silent(url)
        throw e
    }

    /** The next start does not wait for this one. An answer from before is better than none. */
    private suspend fun silent(url: String) {
        if (kept(url) == null) quietly { write(name(url), "${now()}\n") }
    }

    /** For a row that has never been there. It gets its place in the home when the addon answers. */
    private suspend fun soon(url: String, row: HomeCatalogDefinition): String {
        val asking = scope.async { runCatching { ask(url, true) } }
        withTimeoutOrNull(PATIENCE) { asking.await() }?.let { return it.getOrThrow() }
        silent(url)
        scope.launch { if (asking.await().isSuccess) changed.send(row) }
        throw IllegalStateException("This addon takes long")
    }

    private fun later(url: String, before: Answer, row: HomeCatalogDefinition?) = scope.launch {
        delay(1_500) // the pictures of the home go first
        val text = quietly { ask(url, row != null) }
        if (text == null || text == before.text) return@launch
        if (row == null) AddonRepository.refreshAddon(url) else if (before.text.isEmpty() || now() - before.at > SAME) changed.send(row)
    }

    /**
     * The large pictures at the top come from two rows, the first two unless somebody chooses others. When their addon takes
     * those away, as it does with rows for Christmas, Nuvio looks for no others, and the top of the home stays empty for good.
     * Then the first two rows that are there follow them. Only this device keeps that choice, and it is in Nuvio's settings
     * like any other.
     */
    private fun choose(addons: List<ManagedAddon>) {
        val now = HomeCatalogSettingsRepository.snapshot()
        val there = HomeCatalogSettingsRepository.uiState.value.items.filter { !it.isCollection && !it.key.startsWith(OURS) }
        val chosen = now.preferences.filter { (key, row) -> row.heroSourceEnabled && !key.startsWith(OURS) }.keys
        if (!now.heroEnabled || there.isEmpty() || chosen.isEmpty()) return
        // A row that is not there may still come, as long as its addon has not said what it has. The same goes for a server at home.
        val enabled = addons.filter { it.enabled }
        val gone = { key: String -> !key.startsWith("server:") && (enabled.all { it.manifest != null } || enabled.any { key.startsWith("${it.manifest?.id}:") }) }
        if (chosen.any { key -> there.any { it.key == key } || !gone(key) }) return
        chosen.forEach { HomeCatalogSettingsRepository.setHeroSourceEnabled(it, false) }
        there.sortedBy { !it.enabled }.take(HomeCatalogSettingsRepository.HERO_SOURCE_SELECTION_LIMIT).forEach { HomeCatalogSettingsRepository.setHeroSourceEnabled(it.key, true) }
    }

    // ---- Rows ----

    private fun address(row: HomeCatalogDefinition, from: Int) = target(row).run { buildCatalogUrl(manifestUrl, contentType, catalogId, genre, null, from.takeIf { it > 0 }) }

    /** The row of the home that an address is for. */
    private suspend fun row(url: String): HomeCatalogDefinition? = turn.withLock {
        val addons = AddonRepository.uiState.value.addons
        if (addons !== rows.first) rows = addons to buildHomeCatalogDefinitions(addons).filter { !it.key.startsWith("server:") }.associateBy { address(it, 0) }
        rows.second[LATER.replace(url, "")]
    }

    /** A row with the newest answers, as Nuvio makes one. Pages that nobody has asked for come later. */
    private suspend fun section(row: HomeCatalogDefinition): HomeCatalogSection? {
        var items = emptyList<MetaPreview>()
        var count = 0
        var more = false
        for (page in 1..pages) {
            val url = address(row, count)
            val said = kept(url)?.text?.ifEmpty { null }
            if (said == null) {
                if (count > 0 && turn.withLock { asked.add(url) }) scope.launch { if (quietly { ask(url, true) } != null) changed.send(row) }
                break
            }
            val found = HomeCatalogParser.parseCatalogResponse(said, most - items.size)
            items = mergeCatalogItems(items, found.items)
            count += found.rawItemCount
            more = row.supportsPagination && found.rawItemCount > 0
            if (!more || items.size >= most) break
        }
        if (count == 0) return null
        CustomPosterUrlRepository.ensureLoaded()
        val pattern = CustomPosterUrlRepository.patternForScreen(CustomPosterScreen.HOME)
        return HomeCatalogSection(
            key = row.key, title = row.defaultTitle, subtitle = row.addonName, addonName = row.addonName,
            target = target(row),
            items = if (pattern.isNotBlank()) items.withCustomPosterUrls(pattern) else items, availableItemCount = count, hasMore = more,
        )
    }

    // ---- Keeping ----

    private fun kept(url: String): Answer? {
        val text = read(name(url)) ?: return null
        val at = text.substringBefore("\n").toLongOrNull() ?: return null
        return Answer(at, text.substringAfter("\n"))
    }

    /** Some addons answer with a page about their trouble. */
    private fun keep(url: String, text: String) {
        if ((if ("/manifest.json" in url) "\"id\"" else "\"metas\"") in text) write(name(url), "${now()}\n$text")
    }

    /** Addresses are too long for the name of a file. */
    private fun name(url: String): String {
        var (a, b) = -3750763034362895579L to 7809847782465536322L
        for (c in url) {
            a = (a xor c.code.toLong()) * 1099511628211L
            b = (b xor c.code.toLong()) * 1099511628211L + 31
        }
        return a.toULong().toString(16) + b.toULong().toString(16)
    }

    private suspend fun <T> quietly(what: suspend () -> T): T? = try {
        what()
    } catch (e: Throwable) {
        if (e is CancellationException) throw e
        null
    }
}
