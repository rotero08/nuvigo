package com.nuvio.app.nuvigo

import androidx.compose.foundation.lazy.LazyListState
import com.nuvio.app.features.streams.BingeGroupCacheRepository
import com.nuvio.app.features.streams.SharedStream
import com.nuvio.app.features.streams.StreamItem
import com.nuvio.app.features.streams.StreamsUiState
import com.nuvio.app.features.watchprogress.WatchProgressRepository
import kotlin.jvm.JvmStatic

/**
 * The stream that played last is the first one in Nuvio's list, as "Last used": the same one for a video that was begun,
 * else the one of the same kind for the next episode. So a click on a card of Continue Watching shows what there is, and
 * one more goes on. It stands where Nuvio shows the stream of a watch party, which goes first. Phones have this from a
 * patch, and computers from StreamsTransformer.java.
 */
internal object StudyLast {
    private class Wish(val video: String, val title: String, val season: Int?, val episode: Int?)

    private var wish: Wish? = null
    private var list: LazyListState? = null
    private var shown: String? = null

    /** Nuvio looks for streams of this video. */
    @JvmStatic
    fun asked(video: String, title: String?, season: Int?, episode: Int?) {
        wish = Wish(video, title ?: video, season, episode)
        shown = null
    }

    @JvmStatic
    fun list(state: LazyListState) {
        list = state
    }

    @JvmStatic
    fun shared(party: SharedStream?, state: StreamsUiState): SharedStream? {
        if (party != null) return party
        val stream = runCatching { find(state) }.getOrNull() ?: return null
        if (shown != state.requestToken) {
            shown = state.requestToken
            // A list keeps what it shows in its place, so this one would come in above the first one that is seen.
            list?.takeIf { it.firstVisibleItemIndex == 0 && it.firstVisibleItemScrollOffset == 0 }?.requestScrollToItem(0)
        }
        return SharedStream("Last used", stream)
    }

    private fun find(state: StreamsUiState): StreamItem? {
        val wish = wish ?: return null
        val all = state.groups.flatMap { it.streams }
        if (all.isEmpty()) return null
        val last = WatchProgressRepository.progressForVideo(wish.video, wish.title, wish.season, wish.episode)
        if (last?.lastStreamTitle != null) {
            val same = all.filter { it.addonId == last.providerAddonId && it.streamLabel == last.lastStreamTitle }
            (same.firstOrNull { it.streamSubtitle == last.lastStreamSubtitle } ?: same.singleOrNull())?.let { return it }
        }
        val kind = BingeGroupCacheRepository.get(wish.title)?.takeIf { it.isNotBlank() }
        if (kind != null) all.firstOrNull { it.behaviorHints.bingeGroup == kind }?.let { return it }
        // An addon that does not say what belongs together often calls the same kind by the same name.
        val before = WatchProgressRepository.uiState.value.entries.filter { it.parentMetaId == wish.title && it.lastStreamTitle != null }.maxByOrNull { it.lastUpdatedEpochMs } ?: return null
        return all.firstOrNull { it.addonId == before.providerAddonId && it.streamLabel == before.lastStreamTitle }
    }
}
