@file:Suppress("INVISIBLE_MEMBER", "INVISIBLE_REFERENCE")

package study.home

import com.nuvio.app.features.addons.AddonRepository
import com.nuvio.app.features.addons.enabledAddons
import com.nuvio.app.features.addons.httpGetText
import com.nuvio.app.features.addons.httpGetTextWithHeaders
import com.nuvio.app.features.catalog.CatalogTarget
import com.nuvio.app.features.home.HomeCatalogDefinition
import com.nuvio.app.features.home.HomeCatalogSection
import com.nuvio.app.features.home.HomeRepository
import com.nuvio.app.features.home.buildHomeCatalogDefinitions
import java.io.File
import java.io.FileOutputStream
import java.util.zip.GZIPInputStream
import java.util.zip.GZIPOutputStream
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.withTimeoutOrNull

/*
 * Nuvio's home is there at once, with what the addons said the last time (StudyStart.kt). Nuvio calls `get`, `renew` and
 * `slots` in place of its own functions when it asks an addon for something (HomeTransformer.java).
 */

/** The folder where the program wants the answers. It takes those away that are a month old. */
private val folder = System.getenv("STUDY_TOOLS_KEPT").orEmpty()

private val start = if (folder.isEmpty()) null else runCatching {
    File(folder).mkdirs()
    StudyStart(64, 4, { CatalogTarget.Addon(it.manifestUrl, it.type, it.catalogId, it.genre, it.supportsPagination) }, System::currentTimeMillis, ::read, ::write, Loaded::show)
}.getOrNull()

private fun read(name: String): String? = runCatching {
    File(folder, name).takeIf { it.exists() }?.let { GZIPInputStream(it.inputStream()).use { file -> file.readBytes().decodeToString() } }
}.getOrNull()

/** Nobody reads a half of it when Nuvio ends in the middle. */
private fun write(name: String, text: String) {
    runCatching {
        val new = File.createTempFile("new", null, File(folder))
        GZIPOutputStream(FileOutputStream(new)).use { it.write(text.encodeToByteArray()) }
        if (!new.renameTo(File(folder, name))) {
            File(folder, name).delete()
            if (!new.renameTo(File(folder, name))) new.delete()
        }
    }
}

suspend fun get(url: String): String = if (start == null) httpGetText(url) else start.get(url)

/** In place of `Semaphore(4)`, whose other arguments are what Kotlin adds. */
@Suppress("UNUSED_PARAMETER")
fun slots(permits: Int, taken: Int, given: Int, marker: Any?): Semaphore = Semaphore(if (start == null) permits else STUDY_ROWS_AT_ONCE)

suspend fun renew(url: String, headers: Map<String, String>): String = httpGetTextWithHeaders(url, headers).also { start?.hear(url, it) }

/**
 * What Nuvio's home has loaded. It keeps that to itself, and can only be told to load all of it anew. `works` is false
 * if a version of Nuvio has other names for it.
 */
internal object Loaded {
    private fun field(name: String) = runCatching { HomeRepository::class.java.getDeclaredField(name).apply { isAccessible = true } }.getOrNull()
    private val sections = field("cachedSections")
    private val definitions = field("currentDefinitions")
    private val loaded = field("loadedRequestKey")
    private val asked = field("currentRequestKey")
    private val publish = runCatching {
        val flag = Boolean::class.javaPrimitiveType
        HomeRepository::class.java.getDeclaredMethod("publishCurrentState", flag, String::class.java, flag, flag).apply { isAccessible = true }
    }.getOrNull()
    val works = listOf(sections, definitions, loaded).all { it != null }

    /** Rows that have to be there, while Nuvio may be loading others. */
    private val wanted = MutableStateFlow(emptyMap<String, HomeCatalogSection>())

    /** Shows these rows in place of those from before, and the names and places of all rows as they are now. */
    suspend fun show(rows: Map<String, HomeCatalogSection>) {
        if (!works) return
        wanted.update { it + rows }
        // While Nuvio loads others, it forgets these whenever one of those comes. So they come right after that, or first of all.
        if (HomeRepository.uiState.value.sections.isNotEmpty()) withTimeoutOrNull(8_000) { HomeRepository.uiState.first { !it.isLoading } }
        put()
        HomeRepository.uiState.first { state ->
            if (!isThere()) put()
            !state.isLoading
        }
        wanted.update { all -> all.filter { (key, row) -> rows[key] !== row } }
    }

    @Suppress("UNCHECKED_CAST")
    private fun now() = sections!!.get(null) as Map<String, HomeCatalogSection>
    private fun all() = buildHomeCatalogDefinitions(AddonRepository.uiState.value.addons.enabledAddons())

    /** By this Nuvio knows whether it has loaded what it wants to show. While it is loading, there is none. */
    private fun name(all: List<HomeCatalogDefinition>) = all.map { it.cacheKey }.sorted().joinToString("|")

    private fun isThere(): Boolean {
        val now = now()
        val keys = all()
        return wanted.value.all { (key, row) -> now[key] === row || keys.none { it.cacheKey == key } } && loaded!!.get(null).let { it == null || it == name(keys) }
    }

    @Synchronized
    private fun put() {
        val all = all()
        definitions!!.set(null, all)
        if (loaded!!.get(null) != null) loaded.set(null, name(all))
        val keys = all.mapTo(mutableSetOf()) { it.cacheKey }
        sections!!.set(null, (now() + wanted.value).filterKeys { it in keys })
        // The large pictures at the top stay as they are. At the very start there are none, and then nobody picks them from the few rows that are there.
        val loading = HomeRepository.uiState.value.isLoading
        if (publish == null || asked == null) HomeRepository.applyCurrentSettings() else publish.invoke(HomeRepository, loading, asked.get(null), !loading && loaded.get(null) != null, true)
    }
}
