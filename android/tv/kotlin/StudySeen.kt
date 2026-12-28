package com.nuvio.tv.nuvigo

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.LayoutDirection
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Text
import com.nuvio.tv.domain.model.Meta
import com.nuvio.tv.domain.model.MetaPreview
import com.nuvio.tv.ui.components.LoadingIndicator
import com.nuvio.tv.ui.screens.detail.HeroContentSection
import com.nuvio.tv.ui.theme.NuvioTheme

/**
 * What Nuvio knows of a title before its page has loaded: whatever was on a poster. Nuvio asks its addons first and shows
 * grey bars until one has answered, which takes seconds with some. So the page is drawn with this in the meantime.
 *
 * It is only something to look at and never becomes what Nuvio holds for the title: without its episodes, Nuvio would
 * take a series for one with nothing watched.
 */
internal object StudySeen {
    /** Every title has two places in here, so this never grows and needs no lock. */
    private val places = arrayOfNulls<MetaPreview>(1 shl 13)

    private fun place(id: String) = id.hashCode().let { it xor (it ushr 15) } and (places.size - 1)

    private fun MetaPreview.tells() = (if (background.isNullOrBlank()) 0 else 4) + (if (description.isNullOrBlank()) 0 else 2) + (if (logo.isNullOrBlank()) 0 else 1)

    private fun MetaPreview?.isOf(id: String, type: String) = this != null && this.id == id && apiType.equals(type, ignoreCase = true)

    /** Nuvio has made a title out of what an addon said, or out of another one. */
    fun saw(item: MetaPreview) {
        val first = place(item.id)
        val at = if (places[first].let { it == null || it.isOf(item.id, item.apiType) }) first else first xor 1
        val before = places[at]
        if (before != null && before.isOf(item.id, item.apiType) && before.tells() > item.tells()) return
        places[at] = item
    }

    /** The title as its page draws it, or null if there is nothing worth to be drawn. */
    fun known(id: String, type: String): Meta? {
        val first = place(id)
        val seen = listOf(places[first], places[first xor 1]).firstOrNull { it.isOf(id, type) } ?: return null
        if (seen.name.isBlank() || seen.background.isNullOrBlank() && seen.description.isNullOrBlank()) return null
        return Meta(
            id = seen.id, type = seen.type, rawType = seen.rawType, name = seen.name, poster = null, posterShape = seen.posterShape, background = seen.background, logo = seen.logo,
            description = seen.description, releaseInfo = seen.releaseInfo, status = seen.status, imdbRating = seen.imdbRating, genres = seen.genres, runtime = seen.runtime,
            director = seen.director, writer = seen.writer, cast = emptyList(), videos = emptyList(), ageRating = seen.ageRating, country = seen.country, awards = null,
            language = seen.language, links = emptyList(), imdbId = seen.imdbId, released = seen.released,
        )
    }
}

/** How dark the page is over its picture, from its start to three quarters of its width, as in MetaDetailsScreen.kt. So nothing gets brighter when the addon answers. */
private val SHADE = listOf(0f to 1f, 0.10f to 0.95f, 0.22f to 0.84f, 0.36f to 0.70f, 0.52f to 0.52f, 0.66f to 0.34f, 0.78f to 0.18f, 0.90f to 0.07f, 1f to 0f)

/** Nuvio's own header over the large picture, with what is known of the title. */
@Composable
internal fun StudyWaiting(meta: Meta) {
    Box(Modifier.fillMaxSize()) {
        val background = NuvioTheme.colors.Background
        val brush = Brush.horizontalGradient(*SHADE.map { (at, alpha) -> at * 0.78f to background.copy(alpha = alpha) }.toTypedArray())
        Box(Modifier.fillMaxSize().scale(if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1f else 1f, 1f).background(brush))
        HeroContentSection(
            meta = meta, nextEpisode = null, nextToWatch = null, onPlayClick = {}, isInLibrary = false, onToggleLibrary = {}, onLibraryLongPress = {},
            isMovieWatched = false, isMovieWatchedPending = false, onToggleMovieWatched = {}, waiting = true,
        )
    }
}

/** What turns where the buttons will be, as high as they are. */
@Composable
internal fun StudyTurning() = Box(Modifier.height(NuvioTheme.spacing.xxxl), Alignment.CenterStart) { LoadingIndicator() }

/** The length and the country have a line of their own, and most catalogs leave both out. Its place stays free, so that nothing moves when it comes. */
@Composable
internal fun StudyRoom(meta: Meta) {
    if (listOf(meta.runtime, meta.country, meta.language, meta.status, meta.ageRating).all { it.isNullOrBlank() }) Text("", Modifier.padding(top = NuvioTheme.spacing.sm), style = MaterialTheme.typography.labelMedium)
}
