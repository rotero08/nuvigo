@file:OptIn(androidx.media3.common.util.UnstableApi::class)

package com.nuvio.app.nuvigo

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.DataReader
import androidx.media3.common.Format
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.Consumer
import androidx.media3.common.util.ParsableByteArray
import androidx.media3.extractor.Extractor
import androidx.media3.extractor.ExtractorInput
import androidx.media3.extractor.ExtractorOutput
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.extractor.PositionHolder
import androidx.media3.extractor.SeekMap
import androidx.media3.extractor.SniffFailure
import androidx.media3.extractor.TrackOutput
import androidx.media3.extractor.text.CueDecoder
import androidx.media3.extractor.text.CuesWithTiming
import androidx.media3.extractor.text.SubtitleParser
import com.nuvio.app.features.player.RewrappableExtractor
import com.nuvio.tv.libass.media.parser.AssFullSubtitleParser
import com.nuvio.tv.libass.media.parser.AssNoOpSubtitleParser
import java.io.EOFException

/**
 * Keeps the lines of all subtitle tracks for StudyLines, while the video is read for the player anyway. Everything goes
 * on to the player unchanged. It is built like Nuvio's AutoSyncExtractorsFactory, which stands next to it.
 */
internal class StudyExtractorsFactory(private val inner: ExtractorsFactory) : ExtractorsFactory {
    override fun createExtractors(): Array<Extractor> = wrap(inner.createExtractors())
    override fun createExtractors(uri: Uri, responseHeaders: Map<String, List<String>>): Array<Extractor> = wrap(inner.createExtractors(uri, responseHeaders))
    private fun wrap(all: Array<Extractor>) = Array<Extractor>(all.size) { Reader(all[it]) }
}

private class Reader(override val wrappedExtractor: Extractor) : RewrappableExtractor {
    override fun rewrap(inner: Extractor): Extractor = Reader(inner)
    override fun sniff(input: ExtractorInput) = wrappedExtractor.sniff(input)
    override fun getSniffFailureDetails(): List<SniffFailure> = wrappedExtractor.getSniffFailureDetails()
    override fun init(output: ExtractorOutput) = wrappedExtractor.init(Tracks(output))
    override fun read(input: ExtractorInput, seekPosition: PositionHolder) = wrappedExtractor.read(input, seekPosition)
    override fun seek(position: Long, timeUs: Long) = wrappedExtractor.seek(position, timeUs)
    override fun release() = wrappedExtractor.release()
    override fun getUnderlyingImplementation(): Extractor = wrappedExtractor.getUnderlyingImplementation()
}

private class Tracks(private val inner: ExtractorOutput) : ExtractorOutput {
    private val texts = HashMap<Int, TrackOutput>()

    override fun track(id: Int, type: Int): TrackOutput {
        val output = inner.track(id, type)
        return if (type == C.TRACK_TYPE_TEXT) texts.getOrPut(id) { Lines(output) } else output
    }

    override fun endTracks() = inner.endTracks()
    override fun seekMap(seekMap: SeekMap) = inner.seekMap(seekMap)
}

private class Lines(private val inner: TrackOutput) : TrackOutput {
    private val decoder = CueDecoder()
    private var format: Format? = null
    private var bytes = ByteArray(0)
    private var count = 0

    override fun durationUs(durationUs: Long) = inner.durationUs(durationUs)

    override fun format(format: Format) {
        if (this.format?.id != format.id) StudyLines.open(format.id)
        this.format = format
        inner.format(format)
    }

    override fun sampleData(input: DataReader, length: Int, allowEndOfInput: Boolean, sampleDataPart: Int): Int {
        val part = ByteArray(length)
        val read = input.read(part, 0, length)
        if (read == C.RESULT_END_OF_INPUT) return if (allowEndOfInput) read else throw EOFException()
        sampleData(ParsableByteArray(part, read), read, sampleDataPart)
        return read
    }

    override fun sampleData(data: ParsableByteArray, length: Int, sampleDataPart: Int) {
        if (sampleDataPart == TrackOutput.SAMPLE_DATA_PART_MAIN) {
            if (bytes.size < count + length) bytes = bytes.copyOf(maxOf(count + length, bytes.size * 2, 1024))
            data.data.copyInto(bytes, count, data.position, data.position + length)
            count += length
        }
        if (StyledLines.now.get() == null) inner.sampleData(data, length, sampleDataPart)
    }

    override fun sampleMetadata(timeUs: Long, flags: Int, size: Int, offset: Int, cryptoData: TrackOutput.CryptoData?) {
        val styled = StyledLines.now.get()
        val start = count - offset - size
        runCatching {
            if (styled != null) StudyLines.dialogue(format?.id, timeUs / 1000, styled)
            else if (format?.sampleMimeType == MimeTypes.APPLICATION_MEDIA3_CUES && start >= 0) cues(decoder.decode(timeUs, bytes, start, size), timeUs)
        }
        // What is left belongs to the next sample.
        if (offset > 0) bytes.copyInto(bytes, 0, count - offset, count)
        count = offset
        if (styled == null) inner.sampleMetadata(timeUs, flags, size, offset, cryptoData)
    }

    private fun cues(cues: CuesWithTiming, timeUs: Long) {
        val start = cues.startTimeUs.takeIf { it != C.TIME_UNSET } ?: timeUs
        val text = cues.cues.mapNotNull { it.text?.toString() }.joinToString("\n")
        val length = cues.durationUs.takeIf { it != C.TIME_UNSET } ?: 5_000_000
        StudyLines.text(format?.id, start / 1000, length / 1000, text)
    }
}

/**
 * The parser for styled lines of a video (ASS) says nothing, as libass has them already. This one hands the line over
 * without its time, and Lines gets the time with it: both happen in one call, on the thread that reads the video. The
 * empty sample that this needs ends there, and the player never sees it.
 */
internal class StyledLines(private val inner: SubtitleParser) : SubtitleParser {
    override fun reset() = inner.reset()
    override fun getCueReplacementBehavior() = inner.cueReplacementBehavior

    override fun parse(data: ByteArray, offset: Int, length: Int, outputOptions: SubtitleParser.OutputOptions, output: Consumer<CuesWithTiming>) {
        inner.parse(data, offset, length, outputOptions, output)
        now.set(data.decodeToString(offset, offset + length))
        try {
            output.accept(CuesWithTiming(emptyList(), C.TIME_UNSET, 1))
        } finally {
            now.remove()
        }
    }

    companion object {
        val now = ThreadLocal<String?>()
    }
}

/** A whole styled file of an addon. */
internal class StyledFile(private val inner: SubtitleParser) : SubtitleParser {
    override fun reset() = inner.reset()
    override fun getCueReplacementBehavior() = inner.cueReplacementBehavior

    override fun parse(data: ByteArray, offset: Int, length: Int, outputOptions: SubtitleParser.OutputOptions, output: Consumer<CuesWithTiming>) {
        inner.parse(data, offset, length, outputOptions, output)
        runCatching { StudyLines.put(StudyLines.STYLED, data.decodeToString(offset, offset + length)) }
    }
}

/** `raw` is the parser of libass, which `parser` may have around it already. */
internal fun studyParser(raw: SubtitleParser, parser: SubtitleParser): SubtitleParser = when (raw) {
    is AssNoOpSubtitleParser -> StyledLines(parser)
    is AssFullSubtitleParser -> StyledFile(parser)
    else -> parser
}
