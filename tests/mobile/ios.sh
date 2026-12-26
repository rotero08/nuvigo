#!/usr/bin/env bash
# Compiles our Kotlin for iPhones (mobile/kotlin/ios) against Apple's libraries, on Linux and in ten seconds. Without it
# only GitHub's Mac finds a mistake there, after an hour. Compose, coroutines and our own common part are stand-ins here,
# so this proves nothing about them. It downloads Kotlin's compiler into .toolchain/konan, 220 MB, and needs a JDK, or
# the one in .toolchain/jdk. KOTLIN is the version that Nuvio's app for phones is built with.
set -euo pipefail
cd "$(dirname "$0")/../.."
KOTLIN=${KOTLIN:-2.4.10} own=$PWD/.toolchain/konan
if [ ! -x "$own/bin/konanc" ]; then
  mkdir -p "$own"
  curl -fsSL "https://github.com/JetBrains/kotlin/releases/download/v$KOTLIN/kotlin-native-prebuilt-linux-x86_64-$KOTLIN.tar.gz" |
    tar xz -C "$own" --strip-components=1 --wildcards --exclude='*/klib/platform/[!i]*' --exclude='*/klib/platform/ios_[!a]*'
fi
[ ! -d .toolchain/jdk ] || export JAVA_HOME=$PWD/.toolchain/jdk
export KONAN_DATA_DIR=$own/data
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cat > "$work/runtime.kt" <<'E1'
package androidx.compose.runtime
annotation class Composable
interface DisposableEffectResult
class DisposableEffectScope { fun onDispose(work: () -> Unit): DisposableEffectResult = object : DisposableEffectResult {} }
fun DisposableEffect(key: Any?, effect: DisposableEffectScope.() -> DisposableEffectResult) {}
fun <T> remember(key: Any?, make: () -> T): T = make()
E1
cat > "$work/ui.kt" <<'E1'
package androidx.compose.ui
@RequiresOptIn annotation class ExperimentalComposeUiApi
interface Modifier
E1
cat > "$work/interop.kt" <<'E1'
package androidx.compose.ui.viewinterop
enum class UIKitInteropInteractionMode { NonCooperative }
class UIKitInteropProperties(val interactionMode: UIKitInteropInteractionMode?)
fun <T : platform.UIKit.UIView> UIKitView(factory: () -> T, modifier: androidx.compose.ui.Modifier, properties: UIKitInteropProperties) {}
E1
cat > "$work/coroutines.kt" <<'E1'
package kotlinx.coroutines
import kotlin.coroutines.CoroutineContext
import kotlin.coroutines.EmptyCoroutineContext
typealias CancellationException = kotlin.coroutines.cancellation.CancellationException
interface CoroutineScope
object Dispatchers { val Main: CoroutineContext = EmptyCoroutineContext }
fun SupervisorJob(): CoroutineContext = EmptyCoroutineContext
fun CoroutineScope(context: CoroutineContext): CoroutineScope = object : CoroutineScope {}
fun CoroutineScope.cancel() {}
fun CoroutineScope.launch(work: suspend CoroutineScope.() -> Unit) {}
E1
cat > "$work/resources.kt" <<'E1'
package nuvio.composeapp.generated.resources
object Res { suspend fun readBytes(path: String): ByteArray = ByteArray(0) }
E1
cat > "$work/study.kt" <<'E1'
package com.nuvio.app.nuvigo
internal class Study(val settings: Boolean) {
    var onLink: (String) -> Unit = {}
    var page: ((String) -> Unit)? = null
    var reloadPage: (() -> Unit)? = null
    fun run(code: String) {}
    fun quoted(text: String) = text
    fun hear(name: String, json: String) {}
    fun ask(id: Long, json: String) {}
    fun gone() {}
}
E1
for file in mobile/kotlin/ios/*.kt; do sed 's/^internal actual /internal /' "$file" > "$work/$(basename "$file")"; done
"$own/bin/konanc" -J-Xmx2g -target ios_arm64 -produce library -o "$work/out" "$work"/*.kt 2>&1 | grep -v '^WARNING: ' || true
[ -f "$work/out.klib" ] && echo "It compiles."
