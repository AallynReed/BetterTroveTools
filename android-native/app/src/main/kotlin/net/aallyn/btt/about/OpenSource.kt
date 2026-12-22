package net.aallyn.btt.about

import android.content.res.AssetManager
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import org.json.JSONObject

private class Part(val name: String, val version: String, val license: String, val url: String, val texts: List<String>)

/** android-native/licenses.py writes the file. */
private suspend fun parts(assets: AssetManager): List<Part> = withContext(Dispatchers.IO) {
    val file = JSONObject(assets.open("licenses.json").use { it.readBytes().decodeToString() })
    val texts = file.getJSONArray("texts")
    val items = file.getJSONArray("items")
    List(items.length()) { i ->
        val item = items.getJSONObject(i)
        val own = item.getJSONArray("texts")
        Part(item.getString("name"), item.getString("version"), item.getString("license"), item.getString("url"), List(own.length()) { texts.getString(own.getInt(it)) })
    }
}

@Composable
internal fun OpenSource(onClose: () -> Unit) {
    val assets = LocalContext.current.assets
    var all by remember { mutableStateOf(emptyList<Part>()) }
    var open by remember { mutableStateOf<Part?>(null) }
    LaunchedEffect(Unit) { all = parts(assets) }
    BttDialog(t("native.open_source_licenses"), Glyph.Code, onClose) {
        LazyColumn {
            items(all) { part ->
                val shown = open === part
                Column(
                    Modifier.fillMaxWidth().clickable(role = Role.Button) { open = if (shown) null else part }.heightIn(min = 48.dp).padding(vertical = Space.S2),
                    Arrangement.spacedBy(2.dp),
                ) {
                    Text("${part.name} ${part.version}", color = if (shown) LocalAccent.current else Ink.Text, fontWeight = FontWeight.SemiBold)
                    Text(part.license, color = Ink.Muted, style = Type.Label)
                    if (shown) {
                        if (part.url.isNotEmpty()) Text(part.url, color = Ink.Muted, style = Type.Label)
                        part.texts.forEach { Text(it, Modifier.padding(top = Space.S2), style = Type.Label) }
                    }
                }
            }
        }
    }
}
