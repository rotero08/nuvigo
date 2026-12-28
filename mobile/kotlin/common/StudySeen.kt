package com.nuvio.app.nuvigo

import com.nuvio.app.features.details.MetaDetails
import com.nuvio.app.features.home.MetaPreview
import com.nuvio.app.features.watchprogress.WatchProgressRepository

/**
 * What Nuvio knows of a title before its page has loaded: whatever was on a poster, on the home, in a search or below
 * another title. Nuvio asks its addons first and shows nothing until one has answered, which takes seconds with some. So
 * the page is drawn with this in the meantime. Computers have this file, too (agent/build.py).
 *
 * It is only something to look at and never becomes what Nuvio holds for the title: without its episodes, Nuvio would
 * take a series for one with nothing watched.
 */
internal object StudySeen {
    /** Every title has two places in here, so this never grows and needs no lock. */
    private val places = arrayOfNulls<MetaPreview>(1 shl 14)

    private fun place(type: String, id: String) = (31 * type.hashCode() + id.hashCode()).let { it xor (it ushr 15) } and (places.size - 1)

    private fun MetaPreview.tells() = (if (banner.isNullOrBlank()) 0 else 4) + (if (description.isNullOrBlank()) 0 else 2) + (if (logo.isNullOrBlank()) 0 else 1)

    /** Nuvio has made a title out of what an addon said, or out of another one. */
    fun saw(item: MetaPreview) {
        val first = place(item.type, item.id)
        val second = first xor 1
        val at = if (places[first].let { it == null || (it.id == item.id && it.type == item.type) }) first else second
        val before = places[at]
        // Those in the library or below another title often have less than a row of the home.
        if (before != null && before.id == item.id && before.type == item.type && before.tells() > item.tells()) return
        places[at] = item
    }

    /** The title as its page draws it, or null if there is nothing worth to be drawn. */
    fun known(type: String, id: String): MetaDetails? {
        val first = place(type, id)
        val seen = listOf(places[first], places[first xor 1]).firstOrNull { it != null && it.id == id && it.type == type }
        val watched = if (seen?.banner.isNullOrBlank()) WatchProgressRepository.uiState.value.entries.firstOrNull { it.parentMetaId == id } else null
        val name = seen?.name?.ifBlank { null } ?: watched?.title?.ifBlank { null } ?: return null
        val background = seen?.banner?.ifBlank { null } ?: watched?.background?.ifBlank { null }
        if (background == null && seen?.description.isNullOrBlank()) return null
        return MetaDetails(
            // The poster stays out: Nuvio would take it for the large picture, and exchange it a moment later.
            id = id, type = type, name = name, background = background, logo = seen?.logo?.ifBlank { null } ?: watched?.logo?.ifBlank { null },
            description = seen?.description, releaseInfo = seen?.releaseInfo, status = seen?.status, imdbRating = seen?.imdbRating,
            ageRating = seen?.ageRating, runtime = seen?.runtime, externalRatings = seen?.externalRatings.orEmpty(), genres = seen?.genres.orEmpty(),
        )
    }
}
