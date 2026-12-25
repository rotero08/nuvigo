package com.nuvio.tv.nuvigo

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.LaunchedEffect
import androidx.core.content.ContextCompat
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.nuvio.tv.ui.navigation.Screen
import com.nuvio.tv.ui.screens.player.PlayerScreen
import com.nuvio.tv.ui.screens.settings.TrackingSettingsScreen
import com.nuvio.tv.ui.theme.NuvioTheme
import dagger.hilt.android.AndroidEntryPoint

/** Only in test builds: Nuvio's real player with the video of `--es url`, without an account and without addons, or its page for tracking. */
@AndroidEntryPoint
class StudyCheckActivity : ComponentActivity() {
    /** `am broadcast -a nuvigo.hold --ei ms 900` holds OK, which `input` cannot do on every Android. */
    private val holder = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val main = Handler(Looper.getMainLooper())
            val start = SystemClock.uptimeMillis()
            val end = intent.getIntExtra("ms", 900).toLong()
            fun send(action: Int, repeat: Int) {
                dispatchKeyEvent(KeyEvent(start, SystemClock.uptimeMillis(), action, KeyEvent.KEYCODE_DPAD_CENTER, repeat))
            }
            send(KeyEvent.ACTION_DOWN, 0)
            // A real remote repeats a key that stays down.
            for ((i, at) in (400L until end step 50L).withIndex()) main.postDelayed({ send(KeyEvent.ACTION_DOWN, i + 1) }, at)
            main.postDelayed({ send(KeyEvent.ACTION_UP, 0) }, end)
        }
    }

    override fun onDestroy() {
        unregisterReceiver(holder)
        super.onDestroy()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WebView.setWebContentsDebuggingEnabled(true)
        ContextCompat.registerReceiver(this, holder, IntentFilter("nuvigo.hold"), ContextCompat.RECEIVER_EXPORTED)
        val video = intent.getStringExtra("url").orEmpty()
        val names = Regex("""\{(\w+)\}""").findAll(Screen.Player.route).map { it.groupValues[1] }.toList()
        setContent {
            NuvioTheme {
                if (video == "tracking") return@NuvioTheme TrackingSettingsScreen(onBackPress = { finish() })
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
