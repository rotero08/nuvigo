package com.nuvio.tv.nuvigo

import android.os.Bundle
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.LaunchedEffect
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.nuvio.tv.ui.navigation.Screen
import com.nuvio.tv.ui.screens.player.PlayerScreen
import com.nuvio.tv.ui.theme.NuvioTheme
import dagger.hilt.android.AndroidEntryPoint

/** Only in test builds: Nuvio's real player with the video of `--es url`, without an account and without addons. */
@AndroidEntryPoint
class StudyCheckActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WebView.setWebContentsDebuggingEnabled(true)
        val video = intent.getStringExtra("url").orEmpty()
        val names = Regex("""\{(\w+)\}""").findAll(Screen.Player.route).map { it.groupValues[1] }.toList()
        setContent {
            NuvioTheme {
                val pages = rememberNavController()
                NavHost(pages, startDestination = "start") {
                    composable("start") {
                        LaunchedEffect(Unit) { pages.navigate(Screen.Player.createRoute(streamUrl = video, title = "Test")) }
                    }
                    composable(Screen.Player.route, names.map { name ->
                        navArgument(name) {
                            type = NavType.StringType
                            if (name != "streamUrl") {
                                nullable = true
                                if (name != "title") defaultValue = null
                            }
                        }
                    }) { PlayerScreen(onBackPress = { _, _, _, _, _ -> finish() }) }
                }
            }
        }
    }
}
