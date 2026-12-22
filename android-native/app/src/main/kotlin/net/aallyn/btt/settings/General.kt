package net.aallyn.btt.settings

import android.graphics.Color.HSVToColor
import android.graphics.Color.colorToHSV
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.roundToInt
import net.aallyn.btt.Settings
import net.aallyn.btt.t
import net.aallyn.btt.ui.BttButton
import net.aallyn.btt.ui.BttDialog
import net.aallyn.btt.ui.BttSlider
import net.aallyn.btt.ui.ButtonKind
import net.aallyn.btt.ui.ConfirmDialog
import net.aallyn.btt.ui.Described
import net.aallyn.btt.ui.FieldBox
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Heading
import net.aallyn.btt.ui.Ink
import net.aallyn.btt.ui.Labelled
import net.aallyn.btt.ui.LocalAccent
import net.aallyn.btt.ui.Radius
import net.aallyn.btt.ui.Select
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.Surface
import net.aallyn.btt.ui.ToggleRow
import net.aallyn.btt.ui.Type
import net.aallyn.btt.ui.parseHex

private val scales = listOf(1.5, 1.4, 1.3, 1.2, 1.1, 1.0, 0.95, 0.9, 0.85, 0.8, 0.75, 0.7)

/** The fonts the other versions of the app offer and this one does not carry. */
private val elsewhere = mapOf("noto-sans" to "Noto Sans", "inter" to "Inter", "roboto" to "Roboto", "segoe-ui" to "Segoe UI", "arial" to "Arial")

@Composable
fun General(model: SettingsModel, wide: Boolean) {
    var picking by rememberSaveable { mutableStateOf(false) }
    var resetting by rememberSaveable { mutableStateOf(false) }

    Surface {
        Heading(Glyph.Pen, t("settings.appearance"))
        Beside(wide, t("settings.app_accent_color"), t("settings.customize_the_main_accent_color_of_the_a_666684")) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.S2), verticalArrangement = Arrangement.spacedBy(Space.S1), itemVerticalAlignment = Alignment.CenterVertically) {
                val shape = RoundedCornerShape(Radius.Control)
                Box(
                    Modifier.size(48.dp).clip(shape).background(LocalAccent.current).border(1.dp, Ink.Hairline, shape)
                        .clickable(role = Role.Button) { picking = true }.semantics { contentDescription = t("native.pick_color") },
                )
                Text(Settings.accent, color = Ink.Muted)
                if (!Settings.accent.equals(Settings.DEFAULT_ACCENT, ignoreCase = true)) {
                    BttButton(t("native.reset"), { Settings.set("accent_color", Settings.DEFAULT_ACCENT) }, glyph = Glyph.RotateLeft)
                }
            }
        }
        Beside(wide, t("settings.app_font"), t("settings.select_a_font_family_that_supports_your_448276")) {
            val missing = elsewhere[Settings.font]
            Column(verticalArrangement = Arrangement.spacedBy(Space.S1)) {
                Select(
                    t("settings.app_font"),
                    listOfNotNull("system" to t("settings.system_font"), "product-sans" to "Product Sans", missing?.let { Settings.font to it }),
                    Settings.font,
                    { Settings.set("app_font", it) },
                )
                if (missing != null) Text(t("native.font_missing", "font" to missing), color = Ink.Muted, style = Type.Label)
            }
        }
        Beside(wide, t("settings.ui_size"), t("settings.ui_size_desc")) {
            val current = Settings.uiScale.toDouble()
            val listed = scales.firstOrNull { abs(it - current) < 0.001 }
            Select(
                t("settings.ui_size"),
                (if (listed == null) scales + current else scales).sortedDescending().map {
                    it.toString() to "${(it * 100).roundToInt()}%" + if (it == 1.0) " (${t("settings.default")})" else ""
                },
                (listed ?: current).toString(),
                { Settings.set("ui_scale", it.toDouble()) },
            )
        }
    }

    Surface {
        Heading(Glyph.Download, t("settings.updates"))
        Flag("beta_builds", false, "settings.beta_builds", "settings.beta_builds_desc")
    }

    Surface {
        Heading(Glyph.List, t("settings.home_page_preferences"))
        Flag("show_community_content", true, "settings.show_community_content", "settings.show_livestreams_and_videos_on_home_turn_5a3438")
        Flag("show_official_news", true, "settings.show_official_news", "settings.show_the_official_trove_news_carousel_on_f9bd20")
        Flag("show_player_activity", true, "settings.show_player_activity", "settings.show_player_activity_desc")
    }

    Surface {
        Heading(Glyph.Sliders, t("settings.ux_preferences"))
        Beside(wide, t("settings.reset_onboarding_tips"), t("settings.show_quick_tours_shortcut_reminders_and_6bfdbd")) {
            BttButton(t("settings.reset_tips"), { resetting = true }, glyph = Glyph.RotateLeft)
        }
    }

    if (picking) AccentPicker { picking = false }
    if (resetting) {
        ConfirmDialog(
            t("settings.reset_onboarding_tips"),
            t("settings.show_tutorial_hint_chips_again_for_suppo_4aebcf"),
            t("settings.reset_tips"),
            { resetting = false },
            ButtonKind.Primary,
            model::resetTips,
        )
    }
}

@Composable
private fun Flag(key: String, default: Boolean, name: String, description: String) =
    ToggleRow(t(name), t(description), Settings.flag(key, default), { Settings.set(key, it) })

/** A setting with its control on the right, or under it when the page is narrow. */
@Composable
private fun Beside(wide: Boolean, name: String, description: String, control: @Composable () -> Unit) =
    if (wide) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(Space.S4), Alignment.CenterVertically) {
            Described(name, description, Modifier.weight(1f))
            Box(Modifier.width(260.dp), Alignment.CenterEnd) { control() }
        }
    } else {
        Column(verticalArrangement = Arrangement.spacedBy(Space.S1)) {
            Described(name, description)
            control()
        }
    }

private fun hsv(hex: String) = FloatArray(3).also { colorToHSV(0xFF000000.toInt() or hex.trim().removePrefix("#").toInt(16), it) }

@Composable
private fun AccentPicker(onClose: () -> Unit) {
    var parts by remember { mutableStateOf(hsv(if (parseHex(Settings.accent) != null) Settings.accent else Settings.DEFAULT_ACCENT)) }
    var typed by remember { mutableStateOf(Settings.accent) }
    val valid = parseHex(typed) != null

    fun choose(index: Int, value: Double) {
        parts = parts.copyOf().also { it[index] = value.toFloat() }
        typed = "#%06x".format(HSVToColor(parts) and 0xFFFFFF)
        Settings.set("accent_color", typed)
    }

    BttDialog(t("settings.app_accent_color"), Glyph.Pen, onClose, actions = { BttButton(t("common.close"), onClose, Modifier.fillMaxWidth(), kind = ButtonKind.Primary) }) {
        Column(Modifier.verticalScroll(rememberScrollState()), Arrangement.spacedBy(Space.S2)) {
            val shape = RoundedCornerShape(Radius.Control)
            Box(Modifier.fillMaxWidth().height(48.dp).clip(shape).background(LocalAccent.current))
            Labelled(t("native.hue"), value = "${parts[0].roundToInt()}\u00b0") { BttSlider(t("native.hue"), parts[0].toDouble(), 0.0, 360.0, 1.0, { choose(0, it) }) }
            Labelled(t("native.saturation"), value = "${(parts[1] * 100).roundToInt()}%") { BttSlider(t("native.saturation"), parts[1].toDouble(), 0.0, 1.0, 0.01, { choose(1, it) }) }
            Labelled(t("native.brightness"), value = "${(parts[2] * 100).roundToInt()}%") { BttSlider(t("native.brightness"), parts[2].toDouble(), 0.0, 1.0, 0.01, { choose(2, it) }) }
            FieldBox(
                typed,
                {
                    typed = it.trim()
                    if (parseHex(typed) != null) {
                        val color = "#" + typed.removePrefix("#").lowercase()
                        parts = hsv(color)
                        Settings.set("accent_color", color)
                    }
                },
                Modifier.fillMaxWidth().semantics { contentDescription = t("settings.app_accent_color") },
                placeholder = Settings.DEFAULT_ACCENT,
                invalid = !valid,
            )
            if (!valid) Text(t("native.accent_invalid"), color = Ink.DangerText, style = Type.Label)
        }
    }
}
