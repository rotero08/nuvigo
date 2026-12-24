@file:JvmName("Ahead")

package study.streams

import com.nuvio.app.features.details.MetaDetailsRepository
import com.nuvio.app.features.player.PlayerSettingsRepository
import com.nuvio.app.features.player.PlayerStreamsRepository
import com.nuvio.app.features.streams.PlaybackAvailability
import com.nuvio.app.features.streams.StreamLinkCacheRepository
import com.nuvio.app.features.usenet.UsenetRepository
import com.nuvio.app.features.watchprogress.ContinueWatchingItem
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import study.agent.Streams

/*
 * Looks for the streams of a video before play is pressed. Nuvio's own search does the work: it keeps what it found
 * for 15 minutes and shares it between its screens, so a video that is opened then has its streams at once.
 */

/** As many cards of "Continue watching" are prepared. Their addons are asked one after the other. */
private const val CARDS = 3

private data class Video(val type: String, val id: String, val title: String, val season: Int?, val episode: Int?)

private object Search {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private var page: Job? = null
    private var cards: Job? = null
    private var opened: Pair<Video, Long>? = null
    private var shown: Pair<List<Video>, Long>? = null

    /** Compose calls this every time it draws the page. */
    fun page(video: Video) {
        if (opened.holds(video)) return
        opened = video to System.nanoTime()
        page?.cancel()
        // The first drawing may still be without the episode that is next.
        page = start(300) { look(video) }
    }

    fun cards(videos: List<Video>) {
        if (shown.holds(videos)) return
        shown = videos to System.nanoTime()
        cards?.cancel()
        // Nuvio has enough to load in its first moments.
        cards = start(2500) {
            for (video in videos) {
                page?.join()
                look(video)
            }
        }
    }

    /** Whether this was looked for a short time ago. */
    private fun <T> Pair<T, Long>?.holds(value: T) = this != null && first == value && System.nanoTime() - second < 600_000_000_000

    private fun start(wait: Long, work: suspend () -> Unit) = scope.launch {
        try {
            delay(wait)
            // A search for Usenet counts against what an indexer allows in a day.
            if (Streams.ahead() && !(UsenetRepository.isSupported && UsenetRepository.sources().ready)) work()
        } catch (t: Throwable) {
            if (t is CancellationException) throw t
            Streams.failed(t)
        }
    }

    private suspend fun look(video: Video) {
        // As StreamDestination.kt finds the episode when it is opened. The details are then there, too.
        val id = if (video.season == null || video.episode == null) video.id else {
            val videos = try {
                MetaDetailsRepository.fetch(video.type, video.title)?.videos.orEmpty()
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                emptyList()
            }
            videos.firstOrNull { it.season == video.season && it.episode == video.episode }?.id?.takeIf { it.isNotBlank() } ?: video.id
        }
        val settings = PlayerSettingsRepository.uiState.value
        val key = StreamLinkCacheRepository.contentKey(video.type, id, video.title, video.season, video.episode)
        if (settings.streamReuseLastLinkEnabled && StreamLinkCacheRepository.getValid(key, settings.streamReuseLastLinkCacheHours * 3_600_000L) != null) return
        PlayerStreamsRepository.loadEpisodeStreams(video.type, id, video.season, video.episode, false, video.title)
        withTimeoutOrNull(20_000) { PlayerStreamsRepository.episodeStreamsState.first { !it.isAnyLoading } }
    }
}

/** Takes the place of Nuvio's question whether the button of a film or a series can play something. */
internal fun canPlay(availability: PlaybackAvailability, type: String, id: String, title: String, season: Int?, episode: Int?): Boolean {
    val can = availability.canPlay(type, id, title, season, episode)
    if (can) Search.page(Video(type, id, title, season, episode))
    return can
}

/** Gets the cards that Nuvio's home page shows. Only those of what comes out soon have a heading of their own. */
internal fun cards(items: List<ContinueWatchingItem>, heading: String?) {
    if (heading == null) Search.cards(items.take(CARDS).map { Video(it.parentMetaType, it.videoId, it.parentMetaId, it.seasonNumber, it.episodeNumber) })
}
