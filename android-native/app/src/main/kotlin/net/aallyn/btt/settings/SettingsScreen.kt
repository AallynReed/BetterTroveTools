package net.aallyn.btt.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import net.aallyn.btt.App
import net.aallyn.btt.t
import net.aallyn.btt.ui.Glyph
import net.aallyn.btt.ui.Space
import net.aallyn.btt.ui.TabItem
import net.aallyn.btt.ui.TabRow

@Composable
fun SettingsScreen(model: SettingsModel, onShown: () -> Unit) {
    LaunchedEffect(Unit) { onShown() }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= 600.dp
        Column {
            val tabs = listOf(
                TabItem(SettingsTab.General.key, Glyph.Sliders, t("settings.general")),
                TabItem(SettingsTab.Notifications.key, Glyph.Bell, t("settings.notifications")),
            )
            Box(Modifier.padding(horizontal = if (wide) Space.Surface else Space.S2, vertical = Space.S2)) {
                TabRow(tabs, model.tab.key, { key -> model.select(SettingsTab.entries.first { it.key == key }) }, !wide, if (wide) Modifier else Modifier.fillMaxWidth())
            }
            key(model.tab) {
                Box(Modifier.fillMaxSize().imePadding().verticalScroll(rememberScrollState()), Alignment.TopCenter) {
                    Column(
                        Modifier.widthIn(max = 980.dp).fillMaxWidth().padding(horizontal = if (wide) Space.Surface else Space.S2).padding(bottom = Space.S4),
                        Arrangement.spacedBy(Space.S3),
                    ) {
                        when (model.tab) {
                            SettingsTab.General -> General(model, wide)
                            SettingsTab.Notifications -> Notifications(App.reminders)
                        }
                    }
                }
            }
        }
    }
}
