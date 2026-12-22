package net.aallyn.btt

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type

/** `ok` is null while the request runs. */
data class Request(val id: String, val label: String, val url: String, val time: String, val ok: Boolean? = null)

/** Every outside request core reports, oldest first. */
object Requests {
    private const val KEPT = 50
    private val clock = DateTimeFormatter.ofPattern("HH:mm:ss", Locale.ROOT)
    val log = mutableStateListOf<Request>()
    val busy: Boolean get() = log.any { it.ok == null }

    fun started(id: String, label: String, url: String) {
        log += Request(id, label, url, LocalTime.now().format(clock))
        if (log.count { it.ok != null } > KEPT) log.removeAt(log.indexOfFirst { it.ok != null })
    }

    fun finished(id: String, ok: Boolean) {
        val at = log.indexOfFirst { it.id == id }
        if (at >= 0) log[at] = log[at].copy(ok = ok)
    }

    fun text(): String = log.asReversed().joinToString("\n", "--- ${t("app.external_request_log")} ---\n\n") {
        val state = when (it.ok) {
            null -> "ACTIVE"
            true -> "SUCCESS"
            false -> "ERROR"
        }
        "[${it.time}] [$state] ${it.label}\n  -> URL: ${it.url}"
    }
}

@Composable
fun RequestLog(onClose: () -> Unit) {
    val context = LocalContext.current
    BttDialog(
        t("app.external_request_log"),
        Glyph.List,
        onClose,
        actions = {
            if (Requests.log.isNotEmpty()) {
                BttButton(t("app.copy_entire_log"), { context.copyText(Requests.text(), t("app.entire_request_log_copied_to_clipboard")) }, glyph = Glyph.Copy)
            }
        },
    ) {
        if (Requests.log.isEmpty()) Text(t("app.no_requests_made_yet"), color = Ink.Muted)
        LazyColumn {
            items(Requests.log.asReversed(), key = { it.id }) { Line(it) { context.copyText(it.url, t("app.url_copied_to_clipboard")) } }
        }
    }
}

@Composable
private fun Line(request: Request, onCopy: () -> Unit) {
    val (glyph, color, state) = when (request.ok) {
        null -> Triple(Glyph.RotateLeft, Ink.Muted, "common.active")
        true -> Triple(Glyph.Check, Ink.Success, "common.done")
        false -> Triple(Glyph.Close, Ink.DangerText, "app.failed")
    }
    Column(
        Modifier.fillMaxWidth().clickable(onClickLabel = t("app.click_to_copy_url"), role = Role.Button, onClick = onCopy).heightIn(min = 48.dp).padding(vertical = 6.dp),
        Arrangement.spacedBy(2.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalAlignment = Alignment.CenterVertically) {
            Text("[${request.time}]", color = Ink.Muted, style = Type.Label)
            GlyphIcon(glyph, 14.dp, color, t(state))
            Text(request.label)
        }
        Text(request.url, color = Ink.Muted, style = Type.Label)
    }
}
