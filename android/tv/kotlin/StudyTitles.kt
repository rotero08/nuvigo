package com.nuvio.tv.nuvigo

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.int

/** What Jiten says about a title. `known` is how much of its words somebody knows, in percent, if that is known. */
internal class About(val deck: Int, val hard: Int, val known: Int?) {
    val level get() = listOf("Beginner", "Easy", "Average", "Hard", "Expert")[(hard / 100).coerceIn(0, 4)]

    /** From 0 to 5, as at Jiten. */
    val number get() = ((hard + 5) / 10).let { "${it / 10}.${it % 10}" }
    val link get() = "https://jiten.moe/decks/media/$deck/detail"
}

/**
 * What Jiten says about every title, for Nuvio's own pages. The difficulty is there at once, because the list of all
 * titles is kept (titles/build.py), and tv/app/advice.js finds a title in it in the same way. How much somebody knows
 * is asked for with `ask`, for what they see. Computers and phones have this file, too (agent/build.py, mobile/build.py).
 *
 * Whatever is read here while Compose draws is drawn again when it changes.
 */
internal class StudyTitles(scope: CoroutineScope, private val ask: suspend (List<Int>) -> Map<Int, Int>) {
    private var shelf by mutableStateOf<Shelf?>(null)
    private var known by mutableStateOf(emptyMap<Int, Int>())

    /** Without an account nobody knows anything, and nothing is asked. */
    private var asks by mutableStateOf(false)
    private var asked = emptySet<Int>()
    private val wanted = Channel<Int>(Channel.UNLIMITED)

    init {
        scope.launch {
            for (first in wanted) {
                // The titles of a page come one after another.
                delay(200)
                val some = mutableSetOf(first)
                while (true) some += wanted.tryReceive().getOrNull() ?: break
                some -= asked
                asked = asked + some
                for (part in some.chunked(150)) {
                    val said = try {
                        ask(part)
                    } catch (e: CancellationException) {
                        throw e
                    } catch (_: Throwable) {
                        emptyMap()
                    }
                    if (said.isNotEmpty() && asks) known = known + said
                }
            }
        }
    }

    /** The list, as titles/build.py makes it. */
    fun load(list: String) {
        shelf = Shelf(Json.parseToJsonElement(list) as JsonObject)
    }

    /** Starts again for another account, with what is kept for it. Null is for none. */
    fun of(account: Map<Int, Int>?) {
        asked = emptySet()
        asks = account != null
        known = account.orEmpty()
    }

    /** `id` and `more` are Nuvio's names for a title, like tt0388629, kitsu:46474 or tmdb:209867. */
    fun about(id: String, film: Boolean, name: String, released: String?, more: List<String?> = emptyList()): About? {
        val shelf = shelf ?: return null
        val i = shelf.place(listOf(id) + more.filterNotNull(), film, name, released.orEmpty().take(4).toIntOrNull() ?: 0)
        if (i < 0) return null
        val deck = shelf.deck[i]
        // Also when it is known: it may be from last week. The script only asks Jiten when it is.
        if (asks && deck !in asked) wanted.trySend(deck)
        return About(deck, shelf.hard[i], known[deck]?.takeIf { it > 0 })
    }

    private class Shelf(all: JsonObject) {
        private val columns = all.mapValues { (_, column) -> column as? JsonArray ?: JsonArray(emptyList()) }
        private fun numbers(name: String) = columns.getValue(name).let { some -> IntArray(some.size) { (some[it] as JsonPrimitive).int } }

        val deck = numbers("deck")
        val hard = numbers("hard")
        private val film = numbers("film")
        private val year = numbers("year")
        private val later = numbers("later")
        private val ways = listOf("imdb", "tmdb", "kitsu", "mal", "anilist", "anidb").associateWith { site ->
            val to = HashMap<Int, Int>()
            numbers(site).forEachIndexed { i, number ->
                if (number == 0) return@forEachIndexed
                val key = if (site == "tmdb") number * 2 + film[i] else number // films and series have the same numbers there
                // For Nuvio all seasons are one title, and the first one says what it is like.
                val before = to[key]
                if (before == null || (later[before] == 1 && later[i] != 1)) to[key] = i
            }
            to
        }

        /** Titles that IMDb has no number for, by their names. */
        private val names = HashMap<String, MutableList<Int>>().also { to ->
            val imdb = numbers("imdb")
            columns.getValue("names").forEachIndexed { i, some ->
                if (imdb[i] != 0 || later[i] != 0) return@forEachIndexed
                for (name in (some as JsonPrimitive).content.split("\n").map(::plain).toSet()) if (name.isNotEmpty()) to.getOrPut(name) { mutableListOf() } += i
            }
        }

        private fun plain(name: String) = name.lowercase().filter { it.isLetterOrDigit() }

        /** Where a title is, or -1. */
        fun place(ids: List<String>, isFilm: Boolean, name: String, from: Int): Int {
            val kind = if (isFilm) 1 else 0
            for (id in ids) {
                val parts = id.split(":")
                val site = if (parts[0].startsWith("tt")) "imdb" else if (parts[0] == "myanimelist") "mal" else parts[0]
                val number = if (site == "imdb") parts[0].drop(2).toIntOrNull() else parts.drop(1).firstNotNullOfOrNull { it.toIntOrNull() }
                ways[site]?.get(if (site == "tmdb") (number ?: continue) * 2 + kind else number ?: continue)?.let { return it }
            }
            val same = names[plain(name)].orEmpty().filter { film[it] == kind }
            return same.firstOrNull { from != 0 && abs(year[it] - from) <= 1 } ?: same.singleOrNull()?.takeIf { from == 0 } ?: -1
        }
    }
}
