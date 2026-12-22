package net.aallyn.btt.clock

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import net.aallyn.btt.home.Dates
import net.aallyn.btt.t
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Micro
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Type
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

private val clock = DateTimeFormatter.ofPattern("HH:mm:ss", Locale.ROOT)

internal fun clockText(ts: Long, zone: ZoneId): String = clock.format(Instant.ofEpochSecond(ts).atZone(zone))

internal fun dayText(ts: Long, zone: ZoneId): String = Dates.format(ts, Dates.DAY_NAME, zone)

/** The time in seconds, moving while `running` and the app is on screen. */
@Composable
internal fun ticking(running: Boolean = true): State<Long> {
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    return produceState(System.currentTimeMillis() / 1000, running, lifecycle) {
        if (running) lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                val ms = System.currentTimeMillis()
                value = ms / 1000
                delay(1000 - ms % 1000)
            }
        }
    }
}

/** Trove's clock in the menu. It opens Global Times. */
@Composable
fun ServerClock(visible: Boolean, modifier: Modifier = Modifier, onOpen: () -> Unit) {
    val now by ticking(visible)
    val shape = RoundedCornerShape(Radius.Control)
    Column(
        modifier.fillMaxWidth().clip(shape).background(Ink.Page).border(1.dp, Ink.Hairline, shape).clickable(role = Role.Button, onClick = onOpen).padding(Space.S3),
        Arrangement.spacedBy(2.dp),
    ) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
            Micro(t("app.server_time"), modifier = Modifier.weight(1f))
            Text(dayText(now, TroveServer.id), color = Ink.Muted, style = Type.Label)
        }
        Text(clockText(now, TroveServer.id), style = Type.Title.copy(fontFeatureSettings = "tnum"))
        Text(t("app.click_for_time_zones_and_converter"), color = Ink.Muted, style = Type.Label)
    }
}
