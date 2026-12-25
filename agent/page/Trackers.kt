package study.page

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.nuvio.app.core.ui.NuvioLoadingIndicator
import com.nuvio.app.core.ui.NuvioTokens
import com.nuvio.app.core.ui.ScreenActivityEffect
import com.nuvio.app.core.ui.nuvio
import com.nuvio.app.features.settings.SettingsSection
import kotlinx.serialization.json.JsonPrimitive

// What Nuvio's own page "Tracking" has from us: AniList as one more of its services, and the trackers of the study
// tools below them. What they show and change is in the description, like everything else.

/** The sign of AniList, from Simple Icons (CC0). */
private val SIGN: ImageVector by lazy {
    ImageVector.Builder("AniList", 24.dp, 24.dp, 24f, 24f).addPath(
        addPathNodes(
            "M24 17.53v2.421c0 .71-.391 1.101-1.1 1.101h-5l-.057-.165L11.84 3.736c.106-.502.46-.788 1.053-.788h2.422c.71 0 1.1.391 1.1 1.1v12.38H22.9c.71 0 1.1.392 1.1 " +
                "1.101zM11.034 2.947l6.337 18.104h-4.918l-1.052-3.131H6.019l-1.077 3.131H0L6.361 2.948h4.673zm-.66 10.96-1.69-5.014-1.541 5.015h3.23z",
        ),
        fill = SolidColor(Color.White),
    ).build()
}
private val BACK = Brush.linearGradient(listOf(Color(0xFF0B1622), Color(0xFF14507F), Color(0xFF0B1622)))
private val WRONG = Color(0xFFFFDAD6)

/** The account in the words of the card. */
private enum class Link { OFF, ASKING, ON, REFUSED }

/** AniList in the look of Nuvio's cards for Trakt, Simkl and MDBList, whose own function knows only those. */
@Composable
fun AniListCard(guard: suspend (suspend () -> Unit) -> Unit) {
    ScreenActivityEffect { visible -> if (visible) guard { Settings.follow() } }
    val items = Settings.described?.page("anilist")?.groups.orEmpty().flatMap { it.items }
    val account = items.find { it.kind == "info" }
    val page = items.find { it.kind == "action" }
    val token = items.find { it.kind == "text" }
    val link = when {
        account == null || token == null || Settings.value(token).text.isBlank() -> Link.OFF
        account.json["state"].text == "ok" -> Link.ON
        account.json["state"].text == "error" -> Link.REFUSED
        else -> Link.ASKING
    }
    // Between the press on "Connect" and the text from AniList's page.
    var waiting by rememberSaveable { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val clipboard = LocalClipboardManager.current
    val connect = {
        problem = null
        waiting = true
        page?.let { Settings.act(it) { said -> problem = said } }
        Unit
    }
    if (link == Link.ON) SideEffect { waiting = false }
    val shapes = MaterialTheme.nuvio.shapes
    Box(
        Modifier.fillMaxWidth().clip(shapes.card).background(BACK, shapes.card)
            .border(MaterialTheme.nuvio.borders.hairline, Color.White.copy(alpha = 0.2f), shapes.card),
    ) {
        Icon(SIGN, null, Modifier.align(Alignment.BottomEnd).padding(12.dp).size(150.dp).alpha(0.08f), Color.White)
        Column(Modifier.fillMaxWidth().padding(if (link == Link.ON) 20.dp else 18.dp), Arrangement.spacedBy(14.dp)) {
            Row(Modifier.height(32.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Icon(SIGN, null, Modifier.size(30.dp), Color(0xFF3DB4F2))
                Text("AniList", color = Color.White, fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleLarge)
            }
            when {
                link == Link.ON -> {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text("Connected as ${account?.value.text}", color = Color.White, fontWeight = FontWeight.SemiBold, style = MaterialTheme.typography.bodyLarge)
                        Quiet("Anime episodes that you finish are added to your list. Nothing is ever taken back there.")
                    }
                }
                link == Link.ASKING -> Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    NuvioLoadingIndicator(Modifier.size(18.dp), Color.White)
                    Quiet("Asking AniList")
                }
                waiting -> {
                    Text("Finish on AniList", color = Color.White, fontWeight = FontWeight.SemiBold, style = MaterialTheme.typography.titleMedium)
                    Quiet("Allow Nuvigo in your browser. AniList then shows a long text. Copy it, and come back here.")
                    Filled("Paste it") {
                        val text = runCatching { clipboard.getText()?.text }.getOrNull().orEmpty().trim()
                        when {
                            token == null -> Unit
                            text.length < 40 || text.any { it.isWhitespace() } -> problem = "Copy the text from AniList's page first."
                            else -> Settings.set(token, JsonPrimitive(text)) { problem = it }
                        }
                    }
                    OutlinedButton(
                        onClick = { waiting = false; problem = null },
                        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                        border = BorderStroke(1.dp, Color.White.copy(alpha = 0.44f)),
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = Color.White),
                    ) { Text("Cancel") }
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Small("Open the page again", connect)
                        Small("Type it in") { typing = true }
                    }
                }
                link == Link.REFUSED -> {
                    Message(account?.note ?: "AniList does not accept this connection.")
                    Filled("Connect again", onClick = connect)
                }
                else -> {
                    Quiet("Connect AniList to add the anime episodes that you finish to your list.")
                    Filled("Connect AniList", page?.enabled == true, connect)
                }
            }
            if (link == Link.ON || link == Link.REFUSED && !waiting) Small("Disconnect") { leaving = true }
            (problem ?: if (Settings.silent) "The study tools do not answer. If this stays, close Nuvio and open it again." else null)?.let { Message(it) }
        }
    }
    if (typing && token != null) TextItemDialog(token, emptyMap()) { typing = false }
    if (leaving && token != null) ConfirmDialog(
        "Disconnect AniList?", "Your list stays as it is, and nothing more is added to it.", "Disconnect", destructive = true, close = { leaving = false },
    ) { Settings.set(token, JsonPrimitive("")) { problem = it } }
}

@Composable
private fun Quiet(text: String) = Text(text, color = Color.White.copy(alpha = 0.8f), style = MaterialTheme.typography.bodyMedium)

@Composable
private fun Message(text: String) = Text(
    text, Modifier.fillMaxWidth().background(WRONG.copy(alpha = 0.14f), MaterialTheme.nuvio.shapes.compactCard).padding(horizontal = 12.dp, vertical = 10.dp),
    WRONG, style = MaterialTheme.typography.bodySmall,
)

@Composable
private fun Filled(text: String, enabled: Boolean = true, onClick: () -> Unit) = Button(
    onClick, Modifier.fillMaxWidth().heightIn(min = 48.dp), enabled,
    colors = ButtonDefaults.buttonColors(
        containerColor = Color.White, contentColor = Color(0xFF171717),
        disabledContainerColor = Color.White.copy(alpha = 0.34f), disabledContentColor = Color.White.copy(alpha = 0.7f),
    ),
) { Text(text) }

@Composable
private fun Small(text: String, onClick: () -> Unit) = TextButton(
    onClick, contentPadding = PaddingValues(horizontal = 2.dp, vertical = 0.dp), colors = ButtonDefaults.textButtonColors(contentColor = Color.White.copy(alpha = 0.84f)),
) { Text(text, style = MaterialTheme.typography.labelMedium) }

/** The same settings as on the page "Tracking" of the study tools. */
@Composable
fun StudyTrackers(wide: Boolean, guard: suspend (suspend () -> Unit) -> Unit) {
    ScreenActivityEffect { visible -> if (visible) guard { Settings.follow() } }
    val described = Settings.described ?: return
    val groups = described.page("tracking")?.groups.orEmpty().filter { group -> group.items.none { it.kind == "records" } }
    Column(verticalArrangement = Arrangement.spacedBy(if (wide) 18.dp else MaterialTheme.nuvio.spacing.listGap)) {
        for ((index, group) in groups.withIndex()) {
            SettingsSection(title = if (index == 0) "Study tool trackers" else group.title, isTablet = wide) {
                group.note?.let {
                    Text(it, Modifier.padding(horizontal = NuvioTokens.Radius.card), MaterialTheme.nuvio.colors.textMuted, style = MaterialTheme.typography.bodySmall)
                    Spacer(Modifier.height(NuvioTokens.Space.s10))
                }
                Rows(group.items, wide, described.markers)
            }
        }
    }
}
