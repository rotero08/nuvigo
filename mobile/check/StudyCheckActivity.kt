package com.nuvio.app.nuvigo

import android.os.Bundle
import android.webkit.WebView
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.lifecycle.lifecycleScope
import com.nuvio.app.App
import com.nuvio.app.MainActivity
import com.nuvio.app.core.ui.NuvioTheme
import com.nuvio.app.features.addons.AddonRepository
import com.nuvio.app.features.player.LockPlayerToLandscape
import com.nuvio.app.features.player.PlayerScreen
import kotlinx.coroutines.launch

/**
 * Only in test builds: Nuvio's real player with the video of `--es url`, without an account and without addons. Instead
 * of a video, "settings" is our rows of its settings, and "home" the whole app with only the addon of `--es addon`.
 */
class StudyCheckActivity : MainActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WebView.setWebContentsDebuggingEnabled(true)
        val video = intent.getStringExtra("url").orEmpty()
        standIn = "http://127.0.0.1:" // `adb reverse` leads from there to the services of the check
        if (video == "home") return home(intent.getStringExtra("addon").orEmpty())
        setContent {
            NuvioTheme(darkTheme = true) {
                Box(Modifier.fillMaxSize().background(Color.Black)) {
                    if (video == "settings") {
                        LazyColumn(Modifier.systemBarsPadding()) {
                            item { StudySettingsRow(isTablet = false) }
                            item { AniListCard(Modifier) }
                            studyTrackers(isTablet = false)
                        }
                    } else {
                        LockPlayerToLandscape() // as Nuvio does around its player
                        PlayerScreen(
                            profileId = 1, title = "Test", sourceUrl = video, providerName = "", streamTitle = "Test", streamSubtitle = null,
                            onBack = { finish() }, parentMetaId = "tt0000001", parentMetaType = "movie",
                        )
                    }
                    StudyWindow.Host()
                }
            }
        }
    }

    private fun home(addon: String) {
        AddonRepository.initialize()
        lifecycleScope.launch { AddonRepository.addAddon(addon) } // it stays there for the next time
        setContent { App(bypassAppGate = true) }
    }
}
