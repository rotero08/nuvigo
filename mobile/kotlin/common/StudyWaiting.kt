package com.nuvio.app.nuvigo

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.NuvioLoadingIndicator
import com.nuvio.app.features.details.MetaDetails
import com.nuvio.app.features.details.MetaScreenSettingsRepository
import com.nuvio.app.features.details.components.DetailHero
import com.nuvio.app.features.details.components.DetailMetaInfo
import com.nuvio.app.features.details.components.TabletDetailBackdrop
import com.nuvio.app.features.details.components.TabletDetailHero
import com.nuvio.app.features.mdblist.MdbListSettingsRepository

/**
 * The page of a title while Nuvio waits for an addon: Nuvio's own header with what is known of the title (StudySeen.kt).
 * The sign that turns stands where the buttons will be. Without anything to show it is in the middle, as Nuvio has it.
 */
@Composable
internal fun StudyWaiting(type: String, id: String, modifier: Modifier) {
    val meta = remember(type, id) { runCatching { StudySeen.known(type, id) }.getOrNull() }
    if (meta == null) {
        NuvioLoadingIndicator(modifier = modifier)
        return
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        // Where Nuvio itself changes from one to the other.
        if (minOf(maxWidth, maxHeight) >= 600.dp) Tablet(meta) else Phone(meta, maxWidth)
    }
}

@Composable
private fun Phone(meta: MetaDetails, width: Dp) {
    val page by remember { MetaScreenSettingsRepository.uiState }.collectAsState()
    val ratings by remember { MdbListSettingsRepository.uiState }.collectAsState()
    val wide = width >= 720.dp
    val padding = if (wide) 32.dp else 18.dp
    LazyColumn(Modifier.fillMaxSize(), userScrollEnabled = false) {
        item { DetailHero(meta = meta, isTablet = wide, contentMaxWidth = if (wide) (width * 0.6f).coerceIn(520.dp, 680.dp) else width) }
        item {
            Column(Modifier.fillMaxWidth().padding(horizontal = padding), Arrangement.spacedBy(20.dp)) {
                Box(Modifier.fillMaxWidth().height(if (wide) 56.dp else 52.dp), Alignment.Center) { NuvioLoadingIndicator() }
                DetailMetaInfo(meta = meta, showOverallRatings = page.showOverallRatings, isMdbListActive = ratings.isActive, horizontalScrollPadding = padding)
            }
        }
    }
}

@Composable
private fun Tablet(meta: MetaDetails) {
    val page by remember { MetaScreenSettingsRepository.uiState }.collectAsState()
    val ratings by remember { MdbListSettingsRepository.uiState }.collectAsState()
    TabletDetailBackdrop(
        meta = meta, cinematic = false, backdropImage = null, scrollOffsetPx = { 0f }, heroHeightPx = { 0 }, heroTrailerSourceUrl = null, heroTrailerSourceAudioUrl = null,
        heroTrailerReady = false, heroTrailerPlayWhenReady = { false }, heroTrailerMuted = true, heroGradientColor = null, onBackdropLoaded = { _, _ -> }, onHeroTrailerReady = {}, onHeroTrailerFinished = {},
    )
    LazyColumn(Modifier.fillMaxSize(), userScrollEnabled = false) {
        item {
            TabletDetailHero(
                meta = meta, showOverview = true, showOverallRatings = page.showOverallRatings, isMdbListActive = ratings.isActive, horizontalPadding = 32.dp, heroTrailerSourceUrl = null,
                heroTrailerReady = false, heroTrailerMuted = true, onHeroTrailerMuteToggle = {}, onHeightChanged = {}, actions = { Box(Modifier.height(56.dp), Alignment.CenterStart) { NuvioLoadingIndicator() } },
            )
        }
    }
}
