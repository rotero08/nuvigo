package com.nuvio.tv.nuvigo

import android.os.SystemClock
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.LoadControl
import androidx.media3.exoplayer.analytics.PlayerId
import androidx.media3.exoplayer.upstream.DefaultAllocator

/**
 * How much of a video stays in memory, behind the place that is watched and ahead of it, so that a jump in both
 * directions goes on at once. Up to two minutes each, as far as the memory for it reaches. Both share that memory, and
 * the player loads nothing more while it is full. So what lies behind gives way when too little is left ahead, as in
 * films with a very high bitrate. Phones have this file, too. Whoever sets their own sizes in Nuvio gets those.
 */
@UnstableApi
class StudyBuffer(private val allocator: DefaultAllocator, megabytes: Int, playMs: Int, againMs: Int) : DefaultLoadControl(
    allocator, FULL_MS / 2, FULL_MS, playMs, againMs,
    /* targetBufferBytes = */ C.LENGTH_UNSET, /* prioritizeTimeOverSizeThresholds = */ false, FULL_MS, /* retainBackBufferFromKeyframe = */ true,
) {
    constructor(megabytes: Int) : this(DefaultAllocator(true, C.DEFAULT_BUFFER_SEGMENT_SIZE), megabytes, DEFAULT_BUFFER_FOR_PLAYBACK_MS, DEFAULT_BUFFER_FOR_PLAYBACK_AFTER_REBUFFER_MS)

    private val bytes = minOf(megabytes, MOST_MB) * 1024 * 1024
    private val behind = StudyShare()

    override fun calculateTargetBufferBytes(selected: Array<out androidx.media3.exoplayer.trackselection.ExoTrackSelection?>) = bytes

    // The player asks both of these again and again while it plays, on one thread.
    override fun getBackBufferDurationUs(playerId: PlayerId) = behind.ms * 1000

    override fun shouldContinueLoading(parameters: LoadControl.Parameters): Boolean {
        behind.look(SystemClock.elapsedRealtime(), allocator.totalBytesAllocated.toLong(), bytes.toLong(), parameters.bufferedDurationUs / 1000)
        return super.shouldContinueLoading(parameters)
    }

    private companion object {
        const val FULL_MS = 120_000
        const val MOST_MB = 400
    }
}

/** How many milliseconds behind the place that is watched are kept. */
internal class StudyShare(private val most: Long = 120_000, private val least: Long = 4_000) {
    var ms = most
        private set
    private var looked = 0L

    fun look(now: Long, held: Long, room: Long, ahead: Long) {
        if (now - looked < 500) return
        looked = now
        val full = held >= room * 9 / 10
        // 30 seconds ahead are enough for a slow moment. Where not even that fits, more than half of the memory is for what comes.
        if (full && ahead < 30_000 && ahead * 2 < ms * 3) ms = maxOf(least, minOf(ms, maxOf(ahead, 1_000) * 2) * 8 / 10)
        else if (held < room * 8 / 10 && ms < most) ms = minOf(most, ms * 21 / 20 + 100)
    }
}
