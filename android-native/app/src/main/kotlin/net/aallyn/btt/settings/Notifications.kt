package net.aallyn.btt.settings

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS
import android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS
import android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM
import android.provider.Settings.EXTRA_APP_PACKAGE
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.compose.LifecycleResumeEffect
import kotlin.math.roundToLong
import kotlinx.coroutines.delay
import net.aallyn.btt.Notices
import net.aallyn.btt.reminders.Access
import net.aallyn.btt.reminders.Alarms
import net.aallyn.btt.reminders.MAX_LEAD
import net.aallyn.btt.reminders.MIN_LEAD
import net.aallyn.btt.reminders.Reminders
import net.aallyn.btt.reminders.Rotation
import net.aallyn.btt.reminders.Rule
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.CheckRow
import net.aallyn.btt.ui.Described
import net.aallyn.btt.ui.FieldBox
import net.aallyn.btt.ui.Flow
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.GlyphIcon
import net.aallyn.btt.ui.Heading
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.ToggleRow
import net.aallyn.btt.ui.Type

@Composable
fun Notifications(model: Reminders) {
    val context = LocalContext.current
    val config = model.config
    var after by remember { mutableStateOf<(() -> Unit)?>(null) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        model.look()
        if (granted) after?.invoke() else Notices.show(t("settings.notifications_permission_denied"), error = true)
        after = null
    }

    fun allowed(then: () -> Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && model.access?.notify == false) {
            after = then
            ask.launch(Alarms.PERMISSION)
        } else {
            then()
        }
    }

    LifecycleResumeEffect(model) {
        model.look()
        onPauseOrDispose {}
    }
    LaunchedEffect(model) { model.loadBiomes() }

    Surface {
        Heading(Glyph.Bell, t("settings.notifications"))
        Text(t("settings.notifications_help"), color = Ink.Muted)
        ToggleRow(t("settings.notifications_enable"), t("settings.notifications_enable_desc"), config.enabled, { on ->
            model.change { copy(enabled = on) }
            if (on) allowed(model::sync)
        })
        BttButton(t("settings.notifications_test"), { allowed(model::test) }, enabled = config.enabled)
    }
    if (!config.enabled) return

    model.access?.takeIf { !it.full }?.let { access ->
        Surface {
            Heading(Glyph.Warning, t("settings.notifications_bg_health"))
            Text(t("settings.notifications_bg_help"), color = Ink.Muted)
            Check(access.notify, "settings.notifications_status_post")
            Check(access.exact, "settings.notifications_status_exact")
            Check(access.battery, "settings.notifications_status_battery")
            BttButton(t("settings.notifications_grant_bg"), { context.grant(access) }, kind = ButtonKind.Primary)
        }
    }

    Surface {
        Heading(Glyph.RotateLeft, t("settings.notifications_sync_status"))
        Described(t("settings.notifications_last_synced"), ago(model.synced))
        BttButton(t("settings.notifications_refresh"), model::refresh)
        Text(t("settings.notifications_close_note"), color = Ink.Muted, style = Type.Label)
    }

    Surface {
        Heading(Glyph.List, t("settings.notifications_rotations"))
        config.rules.entries.forEachIndexed { i, (rotation, rule) ->
            if (i > 0) HorizontalDivider(color = Ink.Hairline)
            RotationRow(model, rotation, rule)
        }
    }
}

@Composable
private fun RotationRow(model: Reminders, rotation: Rotation, rule: Rule) = Column(verticalArrangement = Arrangement.spacedBy(Space.S2)) {
    val name = t("notifications.${rotation.id}.label")
    ToggleRow(name, t("notifications.${rotation.id}.desc"), rule.enabled, { model.change(rotation) { copy(enabled = it) } })
    if (rule.enabled) {
        Column(Modifier.padding(start = Space.S4), Arrangement.spacedBy(Space.S2)) {
            Row(horizontalArrangement = Arrangement.spacedBy(Space.S3), verticalAlignment = Alignment.CenterVertically) {
                Described(t("settings.notifications_row_lead"), t("settings.notifications_row_lead_desc"), Modifier.weight(1f))
                LeadField("$name, ${t("settings.notifications_row_lead")}", rule.lead) { model.change(rotation) { copy(lead = it) } }
            }
            ToggleRow(t("settings.notifications_row_on_time"), t("settings.notifications_row_on_time_desc"), rule.onTime, { model.change(rotation) { copy(onTime = it) } })
            fun pick(value: String, on: Boolean) = model.change(rotation) { copy(chosen = if (on) chosen + value else chosen - value) }
            rotation.choices.forEach { (value, label) -> CheckRow(t(label), value in rule.chosen, { pick(value, it) }) }
            if (rotation == Rotation.D15) {
                Text(t("settings.notifications_d15_pick"), color = Ink.Muted, style = Type.Label)
                Flow { model.biomes.forEach { biome -> BiomeChip(t(biome), biome in rule.chosen) { pick(biome, it) } } }
            }
        }
    }
}

@Composable
private fun BiomeChip(name: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val accent = LocalAccent.current
    Box(
        Modifier.minimumInteractiveComponentSize().clip(CircleShape).background(if (on) accent.copy(alpha = 0.16f) else Ink.Page).border(1.dp, if (on) accent else Ink.Hairline, CircleShape)
            .toggleable(on, role = Role.Checkbox, onValueChange = onChange).heightIn(min = 34.dp).padding(horizontal = Space.S3, vertical = 6.dp),
        Alignment.Center,
    ) { Text(name, color = if (on) accent else Ink.Text) }
}

/** Counts only once the number typed is in range, so "3" on the way to "30" changes nothing. */
@Composable
private fun LeadField(name: String, value: Int, onChange: (Int) -> Unit) {
    val source = remember { MutableInteractionSource() }
    val focused by source.collectIsFocusedAsState()
    var text by remember { mutableStateOf("$value") }
    LaunchedEffect(value, focused) { if (!focused) text = "$value" }
    FieldBox(
        text,
        { typed ->
            text = typed.filter(Char::isDigit).take(4)
            text.toIntOrNull()?.takeIf { it in MIN_LEAD..MAX_LEAD }?.let(onChange)
        },
        Modifier.width(84.dp).semantics { contentDescription = name },
        invalid = text.toIntOrNull()?.let { it in MIN_LEAD..MAX_LEAD } != true,
        source = source,
        keyboard = KeyboardType.Number,
    )
}

@Composable
private fun Check(ok: Boolean, name: String) = Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S2), Alignment.CenterVertically) {
    GlyphIcon(if (ok) Glyph.CircleCheck else Glyph.Warning, 18.dp, if (ok) Ink.Success else Ink.Warning)
    Text(t(name), Modifier.weight(1f))
}

@Composable
private fun ago(at: Long?): String {
    var now by remember(at) { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(at) {
        while (true) {
            delay(5000)
            now = System.currentTimeMillis()
        }
    }
    if (at == null) return t("settings.notifications_never_synced")
    val seconds = ((now - at) / 1000).coerceAtLeast(0)
    fun text(unit: String, size: Double) = t("settings.notifications_synced_${unit}_ago", "n" to "${(seconds / size).roundToLong()}")
    return when {
        seconds < 60 -> text("seconds", 1.0)
        seconds < 3600 -> text("minutes", 60.0)
        seconds < 86400 -> text("hours", 3600.0)
        else -> text("days", 86400.0)
    }
}

/** Opens the Android page for the first thing still missing. */
private fun Context.grant(access: Access) {
    val app = "package:$packageName".toUri()
    val page = when {
        !access.notify -> Intent(ACTION_APP_NOTIFICATION_SETTINGS).putExtra(EXTRA_APP_PACKAGE, packageName)
        !access.exact && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> Intent(ACTION_REQUEST_SCHEDULE_EXACT_ALARM, app)
        else -> Intent(ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
    }
    try {
        startActivity(page)
    } catch (e: ActivityNotFoundException) {
        Notices.show(e.message ?: e.toString(), error = true)
    }
}
