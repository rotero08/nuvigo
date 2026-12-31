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
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.focus.FocusRequester
import androidx.core.content.ContextCompat
import androidx.navigation.NavController
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import com.nuvio.tv.domain.model.HomeLayout
import com.nuvio.tv.domain.repository.AddonRepository
import com.nuvio.tv.ui.navigation.Screen
import com.nuvio.tv.ui.navigation.ServerCatalogDestination
import com.nuvio.tv.ui.screens.detail.MetaDetailsScreen
import com.nuvio.tv.ui.screens.home.HomeScreen
import com.nuvio.tv.ui.screens.player.PlayerScreen
import com.nuvio.tv.ui.screens.settings.TrackingSettingsScreen
import com.nuvio.tv.ui.theme.NuvioTheme
import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.android.AndroidEntryPoint
import dagger.hilt.android.EntryPointAccessors
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.runBlocking

@EntryPoint
@InstallIn(SingletonComponent::class)
internal interface StudyCheckParts : StudyHomeParts {
    fun addons(): AddonRepository
}

private const val ELSEWHERE = "elsewhere"

/**
 * Only in test builds: Nuvio's real player with the video of `--es url`, without an account and without addons. Instead
 * of a video, "settings" is "Study tools" in its settings, "tracking" is its page for tracking, and "home" its home with only the addon of `--es addon`, in the
 * layout of `--es layout`.
 */
@AndroidEntryPoint
class StudyCheckActivity : ComponentActivity() {
    private var home: NavController? = null

    /**
     * `am broadcast -a nuvigo.hold --ei ms 900` holds OK, which `input` cannot do on every Android. With
     * `-a nuvigo.advice --es json …`, somebody has left the home for the settings, and StudyAdvice.kt gets new ones.
     */
    private val holder = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val main = Handler(Looper.getMainLooper())
            intent.getStringExtra("json")?.let { json ->
                home?.navigate(ELSEWHERE)
                main.postDelayed({ StudyAdvice.hear(json) }, 1500)
                return
            }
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
        val heard = IntentFilter("nuvigo.hold").apply { addAction("nuvigo.advice") }
        ContextCompat.registerReceiver(this, holder, heard, ContextCompat.RECEIVER_EXPORTED)
        val video = intent.getStringExtra("url").orEmpty()
        standIn = "http://127.0.0.1:" // `adb reverse` leads from there to the services of the check
        if (video == "home") runBlocking { prepare(intent.getStringExtra("addon").orEmpty(), intent.getStringExtra("layout").orEmpty()) }
        setContent {
            NuvioTheme {
                when (video) {
                    "settings" -> Settings()
                    "tracking" -> TrackingSettingsScreen(onBackPress = { finish() })
                    "home" -> Home()
                    else -> Player(video)
                }
            }
        }
    }

    /** What "Study tools" is in Nuvio's settings. */
    @Composable
    private fun Settings() {
        val focus = remember { FocusRequester() }
        Column { StudySettingsContent(focus) }
        LaunchedEffect(Unit) { focus.requestFocus() }
    }

    @Composable
    private fun Player(video: String) {
        val pages = rememberNavController()
        NavHost(pages, startDestination = "start") {
            composable("start") {
                LaunchedEffect(Unit) { pages.navigate(Screen.Player.createRoute(streamUrl = video, title = "Test")) }
            }
            page(Screen.Player.route, needs = listOf("streamUrl", "title")) { PlayerScreen(onBackPress = { _, _, _, _, _ -> finish() }) }
        }
    }

    private suspend fun prepare(addon: String, layout: String) {
        val parts = EntryPointAccessors.fromApplication(applicationContext, StudyCheckParts::class.java)
        parts.layout().setLayout(HomeLayout.valueOf(layout))
        parts.addons().setAddonOrder(listOf(addon))
    }

    @Composable
    private fun Home() {
        val pages = rememberNavController().also { home = it }
        val open = { id: String, type: String, from: String? -> pages.navigate(Screen.Detail.createRoute(id, type, from)) }
        NavHost(pages, startDestination = Screen.Home.route) {
            composable(Screen.Home.route) {
                HomeScreen(
                    onNavigateToDetail = open,
                    onContinueWatchingDetails = {},
                    onNavigateToCatalogSeeAll = { id, addon, type -> pages.navigate(Screen.CatalogSeeAll.createRoute(id, addon, type)) }
                )
            }
            composable(ELSEWHERE) { BackHandler { pages.popBackStack() } }
            page(Screen.Detail.route, needs = listOf("itemId", "itemType")) { MetaDetailsScreen(onBackPress = { pages.popBackStack() }) }
            composable(Screen.CatalogSeeAll.route) { ServerCatalogDestination(pages, it) }
        }
    }

    /** One of Nuvio's pages. All that its address can say is a text here, and it can do without most of it. */
    private fun NavGraphBuilder.page(route: String, needs: List<String>, content: @Composable () -> Unit) {
        val names = Regex("""\{(\w+)\}""").findAll(route).map { it.groupValues[1] }.toList()
        composable(route, names.map { name ->
            navArgument(name) {
                type = NavType.StringType
                if (name !in needs) {
                    nullable = true
                    defaultValue = null
                }
            }
        }) { content() }
    }
}
