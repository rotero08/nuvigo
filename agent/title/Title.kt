@file:Suppress("INVISIBLE_MEMBER", "INVISIBLE_REFERENCE")

package study.title

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.NuvioLoadingIndicator
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.desktopPageHorizontalPaddingForWidth
import com.nuvio.app.features.details.MetaDetails
import com.nuvio.app.features.details.MetaScreenBackgroundMode
import com.nuvio.app.features.details.MetaScreenSettingsRepository
import com.nuvio.app.features.details.components.DesktopDetailBackdrop
import com.nuvio.app.features.details.components.DesktopDetailHero
import com.nuvio.app.features.details.components.DetailHero
import com.nuvio.app.features.details.components.DetailMetaInfo
import com.nuvio.app.features.home.MetaPreview
import com.nuvio.app.features.mdblist.MdbListSettingsRepository

/*
 * The page of a title while Nuvio waits for an addon. TitleTransformer.java has Nuvio call `saw` for every title that it
 * makes, and `Waiting` in place of the sign that turns in the middle of an empty page.
 */

/** The height of Nuvio's large buttons, and what is below them. */
private val BUTTONS = 56.dp
private val BELOW = NuvioTokens.Space.s40

fun saw(item: MetaPreview) = StudySeen.saw(item)

/** Nuvio's own header with what is known of the title. The sign turns where the buttons will be. */
@Composable
fun Waiting(modifier: Modifier, type: String, id: String) {
    val meta = remember(type, id) { runCatching { StudySeen.known(type, id) }.getOrNull() }
    if (meta == null) {
        NuvioLoadingIndicator(modifier)
        return
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // Where Nuvio itself changes from one to the other.
        if (maxWidth >= 1000.dp) Wide(meta, maxWidth, maxHeight) else Narrow(meta, maxWidth, maxHeight)
    }
}

@Composable
private fun Wide(meta: MetaDetails, width: Dp, height: Dp) {
    val page by remember { MetaScreenSettingsRepository.uiState }.collectAsState()
    val ratings by remember { MdbListSettingsRepository.uiState }.collectAsState()
    val list = rememberLazyListState()
    var header by remember { mutableIntStateOf(0) }
    DesktopDetailBackdrop(
        meta = meta, viewportHeight = height, heroTrailerSourceUrl = null, heroTrailerSourceAudioUrl = null, heroTrailerReady = false,
        heroTrailerPlayWhenReady = false, heroTrailerMuted = true, cinematic = page.backgroundMode == MetaScreenBackgroundMode.Cinematic && meta.background != null,
        heroHeightPx = header, listState = list, stretchPx = { 0f }, onBackdropLoaded = {}, onCinematicColor = {}, onHeroTrailerReady = {}, onHeroTrailerEnded = {}, onHeroTrailerError = {},
    )
    LazyColumn(Modifier.fillMaxSize(), list, userScrollEnabled = false) {
        item {
            Box {
                // Nuvio's header is one piece. Its buttons do nothing yet, so they are neither seen nor in reach.
                Box(Modifier.drawWithContent { clipRect(bottom = size.height - (BUTTONS + BELOW).toPx()) { this@drawWithContent.drawContent() } }) {
                    DesktopDetailHero(
                        meta = meta, showOverallRatings = page.showOverallRatings, isMdbListActive = ratings.isActive, ratingOrder = ratings.ratingOrder, playButtonLabel = "",
                        isPrimaryPlayEnabled = true, isSaved = false, isWatched = false, onHeightChanged = { header = it }, heroTrailerSourceUrl = null, heroTrailerReady = false,
                        heroTrailerMuted = true, onHeroTrailerMuteToggle = {}, onPlayClick = {}, onPlayLongClick = null, onShuffleClick = null, shuffleEnabled = false,
                        onWatchedClick = {}, onSaveClick = {}, onSaveLongClick = null,
                    )
                }
                Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(BUTTONS + BELOW).pointerInput(Unit) {}.padding(start = desktopPageHorizontalPaddingForWidth(width.value), bottom = BELOW), Alignment.CenterStart) {
                    NuvioLoadingIndicator()
                }
            }
        }
    }
}

@Composable
private fun Narrow(meta: MetaDetails, width: Dp, height: Dp) {
    val page by remember { MetaScreenSettingsRepository.uiState }.collectAsState()
    val ratings by remember { MdbListSettingsRepository.uiState }.collectAsState()
    val tablet = width >= 720.dp
    val padding = desktopPageHorizontalPaddingForWidth(width.value)
    LazyColumn(Modifier.fillMaxSize(), userScrollEnabled = false) {
        item {
            DetailHero(meta = meta, isTablet = tablet, contentMaxWidth = if (tablet) (width * 0.6f).coerceIn(520.dp, 680.dp) else width, viewportHeight = height)
        }
        item {
            Column(Modifier.fillMaxWidth().padding(horizontal = padding), Arrangement.spacedBy(20.dp)) {
                Box(Modifier.fillMaxWidth().height(BUTTONS), Alignment.Center) { NuvioLoadingIndicator() }
                DetailMetaInfo(meta = meta, showOverallRatings = page.showOverallRatings, isMdbListActive = ratings.isActive, ratingOrder = ratings.ratingOrder, horizontalScrollPadding = padding)
            }
        }
    }
}
