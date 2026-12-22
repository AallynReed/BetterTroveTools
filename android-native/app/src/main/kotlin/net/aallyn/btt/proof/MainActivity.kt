package net.aallyn.btt.proof

import android.content.Context
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Surface(Modifier.fillMaxSize()) { ServerScreen(onLoaded = ::reportFullyDrawn) }
            }
        }
    }
}

private data class Buff(val name: String, val lines: List<String>)
private data class Timer(val name: String, val text: String)
private data class ServerData(val daily: Buff, val weekly: Buff, val timers: List<Timer>)

private fun JSONArray.strings() = List(length()) { getString(it) }

private fun loadServerData(context: Context): ServerData {
    Core.start(context)
    val reply = JSONObject(Core.call("get_current_server_data", "[]"))
    if (!reply.getBoolean("success")) throw IllegalStateException(reply.toString())
    val data = reply.getJSONObject("data")
    val daily = data.getJSONObject("daily")
    val weekly = data.getJSONObject("weekly")
    val merchants = data.getJSONObject("merchants")
    fun timer(key: String, label: String) =
        merchants.getJSONObject(key).let { Timer(label, "${it.getString("action")} ${it.getString("time_str")}") }
    return ServerData(
        daily = Buff(daily.getString("name"), daily.getJSONArray("normal_buffs").strings()),
        weekly = Buff(weekly.getString("name"), weekly.getJSONArray("buffs").strings()),
        timers = listOf(timer("corruxion", "Corruxion"), timer("fluxion", "Fluxion"), timer("invasion", "Luxion's Fast Trials")),
    )
}

@Composable
private fun ServerScreen(onLoaded: () -> Unit) {
    val context = LocalContext.current.applicationContext
    var result by remember { mutableStateOf<Result<ServerData>?>(null) }
    LaunchedEffect(Unit) {
        while (true) {
            result = withContext(Dispatchers.IO) { runCatching { loadServerData(context) } }
            delay(30_000)
        }
    }

    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).safeDrawingPadding().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("Trove server", Modifier.widthIn(max = 600.dp).fillMaxWidth(), style = MaterialTheme.typography.headlineMedium)
        result?.onSuccess { data ->
            LaunchedEffect(Unit) { onLoaded() }
            Section("Daily buff", data.daily)
            Section("Weekly buff", data.weekly)
            Card(Modifier.widthIn(max = 600.dp).fillMaxWidth()) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    data.timers.forEach { timer ->
                        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                            Text(timer.name)
                            Text(timer.text, color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        }?.onFailure {
            Text("Could not load server data: ${it.message ?: it}", color = MaterialTheme.colorScheme.error)
        }
    }
}

@Composable
private fun Section(label: String, buff: Buff) {
    Card(Modifier.widthIn(max = 600.dp).fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(label, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary)
            Text(buff.name, style = MaterialTheme.typography.titleLarge)
            buff.lines.forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
        }
    }
}
